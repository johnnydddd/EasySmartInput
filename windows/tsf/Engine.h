#pragma once
#include "../../crates/easysmartinput-ffi/include/easysmartinput.h"
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Data.Json.h>
#include <algorithm>
#include <filesystem>
#include <memory>
#include <string>
#include <vector>

namespace esi {
namespace json = winrt::Windows::Data::Json;

inline json::JsonObject event(const wchar_t* type) {
    json::JsonObject value;
    value.SetNamedValue(L"type", json::JsonValue::CreateStringValue(type));
    return value;
}

inline bool isValue(const json::JsonObject& object, const wchar_t* key, json::JsonValueType type) {
    return object.HasKey(key) && object.GetNamedValue(key).ValueType() == type;
}

struct Candidate {
    std::wstring text;
    std::wstring label;
    bool chinese;
    bool pinned;
};

struct Output {
    std::wstring text;
    bool handled = false;
    bool composing = false;
    UINT caret = 0;
    std::wstring reading;
    std::wstring error;
    std::vector<Candidate> candidates;
    UINT selected = 0;
};

class Engine {
    std::unique_ptr<EsiEngine, decltype(&esi_engine_destroy)> engine_{nullptr, esi_engine_destroy};
public:
    Engine(const std::filesystem::path& resources, const std::filesystem::path& profile) {
        EsiBuffer error{};
        engine_.reset(esi_engine_create(resources.u8string().c_str(), profile.u8string().c_str(), &error));
        esi_buffer_free(error);
        if (!engine_) throw std::runtime_error("Cannot start input engine");
    }

    json::JsonObject send(const json::JsonObject& operation, bool compact = false) {
        json::JsonObject request;
        request.SetNamedValue(L"version", json::JsonValue::CreateNumberValue(1));
        request.SetNamedValue(L"compact", json::JsonValue::CreateBooleanValue(compact));
        request.SetNamedValue(L"event", operation);
        const auto payload = winrt::to_string(request.Stringify());
        struct Reply {
            EsiBuffer bytes;
            ~Reply() { esi_buffer_free(bytes); }
        } response{esi_engine_handle_event(engine_.get(),
            reinterpret_cast<const unsigned char*>(payload.data()), payload.size())};
        if (!response.bytes.data) throw std::runtime_error("Empty engine response");
        return json::JsonObject::Parse(winrt::to_hstring(std::string_view(
            reinterpret_cast<const char*>(response.bytes.data), response.bytes.len)));
    }

    json::JsonObject checked(const json::JsonObject& operation) {
        auto reply = send(operation);
        if (isValue(reply, L"error", json::JsonValueType::String))
            throw winrt::hresult_error(E_FAIL, reply.GetNamedString(L"error"));
        return reply;
    }

    Output apply(const json::JsonObject& operation) {
        auto reply = send(operation, true);
        Output output;
        output.handled = reply.GetNamedBoolean(L"handled");
        auto value = reply.GetNamedString(L"preedit");
        output.composing = !value.empty();
        size_t caret = value.size();
        if (output.composing) {
            auto selection = reply.GetNamedObject(L"selection_utf16");
            caret = std::min(value.size(), static_cast<size_t>(
                selection.GetNamedNumber(L"location") + selection.GetNamedNumber(L"length")));
        } else if (isValue(reply, L"commit_text", json::JsonValueType::String)) {
            value = reply.GetNamedString(L"commit_text");
            caret = value.size();
        }
        for (size_t i = 0; i < value.size();) {
            auto scalar = static_cast<unsigned>(value[i]);
            const auto start = i;
            if (scalar >= 0xd800 && scalar <= 0xdbff && i + 1 < value.size()) {
                const auto trail = static_cast<unsigned>(value[i + 1]);
                if (trail >= 0xdc00 && trail <= 0xdfff) {
                    scalar = 0x10000 + ((scalar - 0xd800) << 10) + trail - 0xdc00;
                    ++i;
                }
            }
            const bool followsHan = start > 0 && ((value[start-1] >= 0x3400 && value[start-1] <= 0x9fff) ||
                (value[start-1] >= 0xf900 && value[start-1] <= 0xfaff) ||
                (start >= 2 && value[start-2] >= 0xd840 && value[start-2] <= 0xd888 &&
                               value[start-1] >= 0xdc00 && value[start-1] <= 0xdfff));
            if (followsHan && ((scalar >= 'A' && scalar <= 'Z') || (scalar >= 'a' && scalar <= 'z')))
                output.text += L' ';
            output.text.append(value.c_str() + start, ++i - start);
            if (i <= caret) output.caret = static_cast<UINT>(output.text.size());
        }
        if (isValue(reply, L"error", json::JsonValueType::String))
            output.error = reply.GetNamedString(L"error");
        if (reply.GetNamedBoolean(L"candidates_visible")) {
            for (const auto& item : reply.GetNamedArray(L"candidates")) {
                const auto row = item.GetObject();
                const auto text = row.GetNamedString(L"text");
                auto label = isValue(row, L"display_text", json::JsonValueType::String)
                    ? row.GetNamedString(L"display_text") : text;
                output.candidates.push_back({std::wstring(text), std::wstring(label),
                    row.GetNamedString(L"kind") == L"chinese", row.GetNamedBoolean(L"is_pinned")});
            }
            if (isValue(reply, L"selected_index", json::JsonValueType::Number))
                output.selected = static_cast<UINT>(reply.GetNamedNumber(L"selected_index"));
            if (isValue(reply, L"candidate_reading", json::JsonValueType::String))
                output.reading = reply.GetNamedString(L"candidate_reading");
        }
        return output;
    }

    static json::JsonObject key(const wchar_t* kind, wchar_t character = 0, bool shift = false) {
        auto operation = event(L"key");
        operation.SetNamedValue(L"key", json::JsonValue::CreateStringValue(kind));
        if (character) operation.SetNamedValue(L"text", json::JsonValue::CreateStringValue(std::wstring(1, character)));
        json::JsonObject modifiers;
        modifiers.SetNamedValue(L"shift", json::JsonValue::CreateBooleanValue(shift));
        operation.SetNamedValue(L"modifiers", modifiers);
        return operation;
    }
};

std::filesystem::path userDirectory();
}
