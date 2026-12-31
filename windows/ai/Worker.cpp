#include "../tsf/Engine.h"
#include <onnxruntime_cxx_api.h>
#include <dml_provider_factory.h>
#include <array>
#include <cmath>
#include <fstream>
#include <iostream>
#include <map>
#include <set>

using namespace esi;
namespace {
constexpr int masks = 4;
constexpr size_t maxSequence = 128;

bool han(wchar_t c) {
    return (c >= 0x3400 && c <= 0x9fff) || (c >= 0xf900 && c <= 0xfaff);
}

class Ranker {
    Ort::Env environment_{ORT_LOGGING_LEVEL_WARNING, "EasySmartInput"};
    Ort::Session session_{nullptr};
    std::map<std::wstring, int64_t, std::less<>> vocabulary_;
    int64_t cls_, sep_, mask_, unknown_;
    bool usesSimplifiedPretraining_ = false;

    static std::wstring toSimplified(std::wstring_view text) {
        if (text.empty()) return {};
        const int needed = LCMapStringEx(LOCALE_NAME_INVARIANT, LCMAP_SIMPLIFIED_CHINESE,
            text.data(), static_cast<int>(text.size()), nullptr, 0, nullptr, nullptr, 0);
        if (needed <= 0) return std::wstring(text);
        std::wstring result(static_cast<size_t>(needed), L'\0');
        const int written = LCMapStringEx(LOCALE_NAME_INVARIANT, LCMAP_SIMPLIFIED_CHINESE,
            text.data(), static_cast<int>(text.size()), result.data(), needed, nullptr, nullptr, 0);
        return written > 0 ? result : std::wstring(text);
    }
public:
    const wchar_t* provider = L"CPU";

    Ranker(const std::filesystem::path& folder, bool tryGpu) {
        auto folderLower = folder.filename().wstring();
        for (auto& ch : folderLower) if (ch >= L'A' && ch <= L'Z') ch += L'a' - L'A';
        // 僅對未繁體化之簡體 MacBERT 啟用簡體對齊；自訓繁體版（含 tw / zh-tw）走原生繁體打分
        usesSimplifiedPretraining_ = folderLower.find(L"macbert") != std::wstring::npos &&
            folderLower.find(L"tw") == std::wstring::npos;
        std::ifstream file(folder / L"vocab.txt", std::ios::binary);
        std::string line;
        int64_t index = 0;
        while (std::getline(file, line)) {
            if (!line.empty() && line.back() == '\r') line.pop_back();
            vocabulary_.try_emplace(std::wstring(winrt::to_hstring(line)), index++);
            if (index > 65536) throw std::runtime_error("Vocabulary too large");
        }
        if (!index || static_cast<size_t>(index) != vocabulary_.size() || id(L"[PAD]") != 0)
            throw std::runtime_error("Invalid vocabulary");
        cls_ = vocabulary_.at(L"[CLS]");
        sep_ = vocabulary_.at(L"[SEP]");
        mask_ = vocabulary_.at(L"[MASK]");
        unknown_ = vocabulary_.at(L"[UNK]");
        const auto model = folder / L"model.onnx";
        if (tryGpu) {
            try {
                Ort::SessionOptions options;
                options.DisableMemPattern();
                options.SetExecutionMode(ORT_SEQUENTIAL);
                const OrtDmlApi* api = nullptr;
                Ort::ThrowOnError(Ort::GetApi().GetExecutionProviderApi("DML", ORT_API_VERSION,
                    reinterpret_cast<const void**>(&api)));
                if (api) {
                    Ort::ThrowOnError(api->SessionOptionsAppendExecutionProvider_DML(options, 0));
                    session_ = Ort::Session(environment_, model.c_str(), options);
                    provider = L"DirectML";
                }
            } catch (const Ort::Exception&) {
                session_ = Ort::Session(nullptr);
            }
        }
        if (!session_) createCpuSession(model);
        try {
            predict({cls_, mask_, sep_}, {1, 1, 1, 1});
        } catch (const Ort::Exception&) {
            if (std::wstring_view(provider) != L"DirectML") throw;
            createCpuSession(model);
            predict({cls_, mask_, sep_}, {1, 1, 1, 1});
        }
    }

    void createCpuSession(const std::filesystem::path& model) {
        Ort::SessionOptions options;
        options.SetGraphOptimizationLevel(ORT_ENABLE_ALL);
        options.SetIntraOpNumThreads(2);
        options.SetInterOpNumThreads(1);
        options.SetExecutionMode(ORT_SEQUENTIAL);
        session_ = Ort::Session(environment_, model.c_str(), options);
        provider = L"CPU";
    }

    int64_t id(std::wstring_view text) const {
        const auto found = vocabulary_.find(text);
        return found == vocabulary_.end() ? -1 : found->second;
    }

    void tokenize(std::wstring_view input, std::vector<int64_t>& ids) const {
        for (size_t i = 0; i < input.size();) {
            wchar_t c = input[i++];
            if (c == L' ' || c == L'\t' || c == L'\n' || c == L'\r') continue;
            auto letter = [](wchar_t a) { return (a >= L'A' && a <= L'Z') || (a >= L'a' && a <= L'z') ||
                                                    (a >= L'0' && a <= L'9'); };
            if (!letter(c)) {
                const auto token = id(std::wstring_view(&c, 1));
                ids.push_back(token < 0 ? unknown_ : token);
                continue;
            }
            std::wstring word(1, c);
            while (i < input.size() && letter(input[i])) word.push_back(input[i++]);
            for (auto& ch : word) if (ch >= L'A' && ch <= L'Z') ch += L'a' - L'A';
            std::vector<int64_t> parts;
            for (size_t start = 0; start < word.size();) {
                size_t end = word.size();
                int64_t token = -1;
                for (; end > start; --end) {
                    const auto piece = (start ? L"##" : L"") + word.substr(start, end - start);
                    if ((token = id(piece)) >= 0) break;
                }
                if (token < 0) { parts = {unknown_}; break; }
                parts.push_back(token);
                start = end;
            }
            ids.insert(ids.end(), parts.begin(), parts.end());
        }
    }

    Ort::Value predict(std::vector<int64_t> ids, std::array<int64_t, masks> positions,
                       bool punctuation = false) {
        const auto length = ids.size();
        if (length > maxSequence) throw std::runtime_error("Input too long");
        for (size_t bucket : {16u, 32u, 64u, 128u})
            if (length <= bucket) { ids.resize(bucket); break; }
        const std::array<int64_t, 2> dimensions{1, static_cast<int64_t>(ids.size())};
        const int64_t positionShape[] = {masks};
        const auto memory = Ort::MemoryInfo::CreateCpu(OrtArenaAllocator, OrtMemTypeDefault);
        std::array<Ort::Value, 2> inputs{
            Ort::Value::CreateTensor<int64_t>(memory, ids.data(), ids.size(), dimensions.data(), dimensions.size()),
            Ort::Value::CreateTensor<int64_t>(memory, positions.data(), positions.size(), positionShape, 1),
        };
        const char* names[] = {"input_ids", "mask_positions"};
        const char* output[] = {punctuation ? "punctuation_logits" : "logits"};
        auto result = session_.Run(Ort::RunOptions(nullptr), names, inputs.data(), inputs.size(), output, 1);
        const auto shape = result[0].GetTensorTypeAndShapeInfo().GetShape();
        const auto expected = punctuation ? std::vector<int64_t>{1, dimensions[1], 6} :
            std::vector<int64_t>{1, masks, static_cast<int64_t>(vocabulary_.size())};
        if (shape != expected) throw std::runtime_error("Invalid logits shape");
        return std::move(result[0]);
    }

    json::JsonObject rank(const json::JsonObject& request) {
        const auto options = request.GetNamedArray(L"options");
        if (options.Size() < 2 || options.Size() > 6) throw std::runtime_error("Invalid candidate count");
        const std::wstring rawLeft(request.GetNamedString(L"left"));
        const std::wstring rawRight(request.GetNamedString(L"right"));
        if (rawLeft.size() > 96 || rawRight.size() > 96) throw std::runtime_error("Context too long");
        const auto length = options.GetStringAt(0).size();
        if (!length || length > masks) throw std::runtime_error("Invalid candidate");

        std::wstring evalLeft = rawLeft;
        std::wstring evalRight = rawRight;
        std::vector<std::wstring> evalOptions;
        evalOptions.reserve(options.Size());
        for (const auto& option : options) evalOptions.emplace_back(option.GetString());
        if (usesSimplifiedPretraining_) {
            std::set<std::wstring> seen;
            bool distinct = true;
            for (auto& word : evalOptions) {
                word = toSimplified(word);
                if (word.size() != length || !seen.insert(word).second) distinct = false;
            }
            if (!distinct) {
                auto reply = event(L"apply_ai_ranking");
                reply.SetNamedValue(L"choice", json::JsonValue::CreateNumberValue(0));
                reply.SetNamedValue(L"probability", json::JsonValue::CreateNumberValue(0.5));
                reply.SetNamedValue(L"margin", json::JsonValue::CreateNumberValue(0.0));
                return reply;
            }
            evalLeft = toSimplified(rawLeft);
            evalRight = toSimplified(rawRight);
        }

        std::vector<int64_t> ids{cls_};
        tokenize(evalLeft, ids);
        const auto first = static_cast<int64_t>(ids.size());
        ids.insert(ids.end(), length, mask_);
        tokenize(evalRight, ids);
        ids.push_back(sep_);
        std::array<int64_t, masks> positions{};
        positions.fill(first);
        for (size_t i = 0; i < length; ++i) positions[i] += static_cast<int64_t>(i);
        const auto result = predict(std::move(ids), positions);
        const auto logits = result.GetTensorData<float>();
        std::vector<double> scores;
        for (const auto& word : evalOptions) {
            if (word.size() != length) throw std::runtime_error("Unequal candidate length");
            double score = 0;
            for (size_t i = 0; i < length; ++i) {
                const auto token = id(std::wstring_view(word).substr(i, 1));
                if (token < 0 || token == unknown_) {
                    score = -INFINITY;
                    break;
                }
                score += logits[i * vocabulary_.size() + token];
            }
            scores.push_back(score);
        }
        if (!std::isfinite(scores.front())) throw std::runtime_error("Unknown original candidate");
        const auto best = std::max_element(scores.begin(), scores.end());
        double total = 0;
        for (double score : scores) total += std::exp(score - *best);
        if (!std::isfinite(total) || total <= 0) throw std::runtime_error("Invalid scores");
        auto reply = event(L"apply_ai_ranking");
        reply.SetNamedValue(L"choice", json::JsonValue::CreateNumberValue(
            static_cast<double>(best - scores.begin())));
        reply.SetNamedValue(L"probability", json::JsonValue::CreateNumberValue(1 / total));
        reply.SetNamedValue(L"margin", json::JsonValue::CreateNumberValue((1 - std::exp(scores.front() - *best)) / total));
        return reply;
    }

    json::JsonObject punctuate(const json::JsonObject& request) {
        const std::wstring text(request.GetNamedString(L"text"));
        if (text.size() < 4 || text.size() > 48 || !std::all_of(text.begin(), text.end(), han))
            throw std::runtime_error("Unsupported punctuation context");
        std::vector<int64_t> ids{cls_};
        tokenize(text, ids);
        ids.push_back(sep_);
        const auto result = predict(std::move(ids), {1, 1, 1, 1}, true);
        const auto logits = result.GetTensorData<float>();
        const auto scores = [logits](size_t character) {
            const float* row = logits + (character + 1) * 6;
            const double peak = *std::max_element(row, row + 6);
            std::array<double, 6> p{};
            double total = 0;
            for (size_t i = 0; i < p.size(); ++i) total += p[i] = std::exp(row[i] - peak);
            if (!std::isfinite(total) || total <= 0) throw std::runtime_error("Invalid punctuation scores");
            for (double& value : p) value /= total;
            return p;
        };
        struct Break { size_t after; wchar_t mark; double probability; };
        std::vector<Break> suggestions;
        for (size_t i = 1; i + 2 < text.size(); ++i) {
            const auto p = scores(i);
            if (p[1] + p[5] >= 0.60 && 1 - p[0] >= 0.65)
                suggestions.push_back({i + 1, p[1] >= p[5] ? L'，' : L'、', p[1] + p[5]});
        }
        std::sort(suggestions.begin(), suggestions.end(), [](auto a, auto b) { return a.probability > b.probability; });
        std::vector<Break> selected;
        for (const auto item : suggestions) {
            if (selected.size() == 2) break;
            if (selected.empty() || std::abs(static_cast<int>(item.after) - static_cast<int>(selected.front().after)) >= 2)
                selected.push_back(item);
        }
        const auto last = scores(text.size()-1);
        const bool strongBreak = !selected.empty() && selected.front().probability >= 0.70;
        wchar_t mark = 0;
        if (last[3] >= 0.25 && last[3] >= last[2]) mark = L'？';
        else if ((1 - last[0] >= 0.55 && last[2] + last[3] + last[4] >= 0.18) || strongBreak)
            mark = last[3] > last[2] && last[3] >= 0.14 ? L'？' :
                last[4] > last[2] && last[4] >= 0.24 ? L'！' : L'。';
        auto punctuated = text;
        if (mark) {
            std::sort(selected.begin(), selected.end(), [](auto a, auto b) { return a.after > b.after; });
            for (const auto item : selected) punctuated.insert(item.after, 1, item.mark);
            punctuated += mark;
        }
        auto reply = event(L"apply_ai_punctuation");
        reply.SetNamedValue(L"punctuated", json::JsonValue::CreateStringValue(punctuated));
        return reply;
    }

};

void send(const json::JsonObject& reply) {
    std::cout << winrt::to_string(reply.Stringify()) << '\n' << std::flush;
}
}

int wmain(int argc, wchar_t** argv) try {
    if (argc < 2 || argc > 3) return 2;
    SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    winrt::init_apartment();
    Ranker ranker(argv[1], argc == 3 && std::wstring_view(argv[2]) == L"--directml");
    auto ready = event(L"ready");
    ready.SetNamedValue(L"provider", json::JsonValue::CreateStringValue(ranker.provider));
    send(ready);
    std::string line;
    while (std::getline(std::cin, line)) {
        if (line.size() > 8192) return 3;
        try {
            const auto request = json::JsonObject::Parse(winrt::to_hstring(line));
            const auto task = request.GetNamedString(L"task");
            json::JsonObject reply{nullptr};
            if (task == L"punctuate") reply = ranker.punctuate(request);
            else if (task == L"rank") reply = ranker.rank(request);
            else throw std::runtime_error("Unknown task");
            reply.SetNamedValue(L"revision", request.GetNamedValue(L"revision"));
            send(reply);
        } catch (...) {
            send(event(L"unavailable"));
        }
    }
    return 0;
} catch (...) { return 1; }
