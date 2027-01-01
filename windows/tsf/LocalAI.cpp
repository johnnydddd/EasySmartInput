#include "LocalAI.h"
#include "Service.h"
#include <array>
#include <utility>

namespace esi {
namespace {
struct Handle {
    HANDLE value = nullptr;
    ~Handle() { if (value && value != INVALID_HANDLE_VALUE) CloseHandle(value); }
    HANDLE release() { return std::exchange(value, nullptr); }
};

bool installedFile(const std::filesystem::path& path) {
    std::error_code error;
    return std::filesystem::is_regular_file(path, error);
}
}

void LocalAI::configure(const std::wstring& tier, const std::wstring& provider) noexcept {
    if (tier_ == tier && provider_ == provider) return;
    tier_ = tier.empty() ? L"standard" : tier;
    provider_ = provider.empty() ? L"auto" : provider;
    // 模型分級或運算裝置變更時卸載舊 Worker，於下次組字自動載入新設定
    stop();
    evaluatedText_.clear();
    retry_ = 0;
}

void LocalAI::schedule(const std::wstring& composedText) noexcept {
    if (!composedText.empty() && composedText == evaluatedText_) {
        return;
    }
    cancel();
    scheduledText_ = composedText;
    pending_ = true;
    phase_ = 0;
    // 220ms 去抖動：連續高速打字期間完全不發起 IPC 或 ONNX 推論，停頓時才執行一次
    due_ = GetTickCount64() + 220;
    if (timer_) {
        SetTimer(timer_, 1, 60, nullptr);
        return;
    }
    timer_ = CreateWindowExW(0, L"STATIC", nullptr, 0, 0, 0, 0, 0, HWND_MESSAGE,
                             nullptr, nullptr, nullptr);
    if (timer_) {
        SetWindowLongPtrW(timer_, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(this));
        original_ = reinterpret_cast<WNDPROC>(SetWindowLongPtrW(timer_, GWLP_WNDPROC,
            reinterpret_cast<LONG_PTR>(procedure)));
        if (!original_ || !SetTimer(timer_, 1, 60, nullptr)) close();
    }
}

void LocalAI::cancel() noexcept {
    pending_ = false;
    current_ = false;
    scheduledText_.clear();
}

void LocalAI::close() noexcept {
    cancel();
    evaluatedText_.clear();
    if (timer_) DestroyWindow(std::exchange(timer_, nullptr));
    stop();
}

void LocalAI::stop() noexcept {
    if (input_) CloseHandle(std::exchange(input_, nullptr));
    if (output_) CloseHandle(std::exchange(output_, nullptr));
    if (process_) {
        if (WaitForSingleObject(process_, 0) == WAIT_TIMEOUT) TerminateProcess(process_, 1);
        CloseHandle(std::exchange(process_, nullptr));
    }
    ready_ = waiting_ = current_ = false;
    bytes_.clear();
}

bool LocalAI::launch() {
    const auto worker = installRootDirectory() / L"resources" / L"ai" / L"EasySmartInputAI.exe";
    const auto folderName = (tier_ == L"advanced") ? L"macbert-large-tw-onnx-v1" : L"macbert-base-tw-onnx-v1";
    const auto model = userDirectory() / L"Models" / folderName;
    if (!installedFile(model / L"model.onnx") || !installedFile(model / L"vocab.txt") || !installedFile(worker))
        return false;
    SECURITY_ATTRIBUTES security{sizeof(security), nullptr, TRUE};
    Handle reader, writer, input, output;
    if (!CreatePipe(&reader.value, &input.value, &security, 8192) ||
        !CreatePipe(&output.value, &writer.value, &security, 8192)) return false;
    if (!SetHandleInformation(input.value, HANDLE_FLAG_INHERIT, 0) ||
        !SetHandleInformation(output.value, HANDLE_FLAG_INHERIT, 0)) return false;
    Handle errors{CreateFileW(L"NUL", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                              &security, OPEN_EXISTING, 0, nullptr)};
    if (errors.value == INVALID_HANDLE_VALUE) return false;
    SIZE_T size = 0;
    InitializeProcThreadAttributeList(nullptr, 1, 0, &size);
    if (!size) return false;
    std::vector<unsigned char> storage(size);
    auto attributes = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(storage.data());
    if (!InitializeProcThreadAttributeList(attributes, 1, 0, &size)) return false;
    struct Attributes {
        LPPROC_THREAD_ATTRIBUTE_LIST value;
        ~Attributes() { DeleteProcThreadAttributeList(value); }
    } cleanup{attributes};
    std::array<HANDLE, 3> inherited{reader.value, writer.value, errors.value};
    if (!UpdateProcThreadAttribute(attributes, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                                   inherited.data(), sizeof(inherited), nullptr, nullptr)) return false;
    STARTUPINFOEXW startup{};
    startup.StartupInfo.cb = sizeof(startup);
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = reader.value;
    startup.StartupInfo.hStdOutput = writer.value;
    startup.StartupInfo.hStdError = errors.value;
    startup.lpAttributeList = attributes;
    std::wstring command = L"\"" + worker.wstring() + L"\" \"" + model.wstring() + L"\"";
    // 動態 INT8 量化（DynamicQuantizeLinear / MatMulInteger）在 DirectML 會產生大量 GPU↔CPU 同步搬運並卡頓 DWM；
    // 「自動」預設使用高效能低優先權純 CPU INT8 推論，僅於使用者明確指定 DirectML 時才啟用 GPU。
    const bool wantDirectMl = (provider_ == L"directml");
    if (wantDirectMl) command += L" --directml";
    PROCESS_INFORMATION child{};
    if (!CreateProcessW(worker.c_str(), command.data(), nullptr, nullptr, TRUE,
                        CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT | BELOW_NORMAL_PRIORITY_CLASS,
                        nullptr, worker.parent_path().c_str(), &startup.StartupInfo, &child)) return false;
    CloseHandle(child.hThread);
    process_ = child.hProcess;
    input_ = input.release();
    output_ = output.release();
    return true;
}

void LocalAI::poll() {
    const auto now = GetTickCount64();
    if (process_) {
        DWORD available = 0;
        if (!PeekNamedPipe(output_, nullptr, 0, nullptr, &available, nullptr) ||
            ((waiting_ || !ready_) && now > deadline_)) {
            stop();
            retry_ = now + 10000;
        } else if (available) {
            char block[8192];
            DWORD read = 0;
            if (!ReadFile(output_, block, std::min<DWORD>(available, sizeof(block)), &read, nullptr)) {
                stop();
                retry_ = now + 10000;
                return;
            }
            bytes_.append(block, read);
            const auto end = bytes_.find('\n');
            if (end != std::string::npos) {
                const auto response = json::JsonObject::Parse(winrt::to_hstring(bytes_.substr(0, end)));
                bytes_.erase(0, end + 1);
                const auto type = response.GetNamedString(L"type");
                if (!ready_) {
                    if (type != L"ready") throw std::runtime_error("Invalid AI handshake");
                    ready_ = true;
                } else {
                    const bool accepted = waiting_ && current_;
                    waiting_ = current_ = false;
                    if (accepted && (type == L"apply_ai_ranking" || type == L"apply_ai_punctuation") && deliver)
                        deliver(response);
                }
            } else if (bytes_.size() > sizeof(block)) {
                throw std::runtime_error("AI response too large");
            }
        }
        if (process_ && !pending_ && !waiting_ && now > lastUse_ + 60000) stop();
    }

    if (!pending_ || waiting_ || now < due_ || now < retry_ || !request) return;
    if (process_ && !ready_) return;
    while (phase_ < 3) {
        const auto phase = phase_++;
        auto operation = request(phase);
        if (!pending_) return;
        if (!operation) continue;
        if (!process_) {
            if (!launch()) {
                retry_ = now + 10000;
                pending_ = false;
                return;
            }
            --phase_;
            lastUse_ = now;
            deadline_ = now + 15000;
            return;
        }
        auto payload = winrt::to_string(operation->Stringify()) + "\n";
        if (payload.size() > 4096) { pending_ = false; return; }
        DWORD written = 0;
        if (!WriteFile(input_, payload.data(), static_cast<DWORD>(payload.size()), &written, nullptr) ||
            written != payload.size()) throw std::runtime_error("AI pipe disconnected");
        waiting_ = current_ = true;
        lastUse_ = now;
        deadline_ = now + 3000;
        return;
    }
    evaluatedText_ = scheduledText_;
    pending_ = false;
}

LRESULT CALLBACK LocalAI::procedure(HWND window, UINT message, WPARAM w, LPARAM l) noexcept {
    auto self = reinterpret_cast<LocalAI*>(GetWindowLongPtrW(window, GWLP_USERDATA));
    if (!self) return DefWindowProcW(window, message, w, l);
    if (message == WM_TIMER) {
        try { self->poll(); }
        catch (...) {
            self->stop();
            self->cancel();
            self->retry_ = GetTickCount64() + 10000;
        }
        if (!self->pending_ && !self->process_ && self->timer_) {
            DestroyWindow(std::exchange(self->timer_, nullptr));
        } else if (!self->waiting_ && !self->pending_ && self->timer_) {
            SetTimer(self->timer_, 1, 1000, nullptr);
        }
        return 0;
    }
    return self->original_ ? CallWindowProcW(self->original_, window, message, w, l) :
                             DefWindowProcW(window, message, w, l);
}
}
