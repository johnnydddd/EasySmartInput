#pragma once
#include "../../crates/easysmartinput-ffi/include/easysmartinput.h"
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Data.Json.h>
#include <filesystem>
#include <memory>
#include <string>

namespace esi {
struct Output {
    std::wstring text;
    bool handled;
    bool composing;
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

    Output key(const wchar_t* kind, wchar_t character, bool shift) {
        using namespace winrt::Windows::Data::Json;
        JsonObject event;
        event.SetNamedValue(L"type", JsonValue::CreateStringValue(L"key"));
        event.SetNamedValue(L"key", JsonValue::CreateStringValue(kind));
        if (character) event.SetNamedValue(L"text", JsonValue::CreateStringValue(std::wstring(1, character)));
        JsonObject modifiers;
        modifiers.SetNamedValue(L"shift", JsonValue::CreateBooleanValue(shift));
        event.SetNamedValue(L"modifiers", modifiers);
        JsonObject request;
        request.SetNamedValue(L"version", JsonValue::CreateNumberValue(1));
        request.SetNamedValue(L"compact", JsonValue::CreateBooleanValue(true));
        request.SetNamedValue(L"event", event);
        const auto json = winrt::to_string(request.Stringify());
        struct Reply {
            EsiBuffer bytes;
            ~Reply() { esi_buffer_free(bytes); }
        } response{esi_engine_handle_event(engine_.get(),
            reinterpret_cast<const unsigned char*>(json.data()), json.size())};
        if (!response.bytes.data) throw std::runtime_error("Empty engine response");
        auto reply = JsonObject::Parse(winrt::to_hstring(std::string_view(
            reinterpret_cast<const char*>(response.bytes.data), response.bytes.len)));
        const auto preedit = reply.GetNamedString(L"preedit");
        auto value = preedit;
        // Escape returns JSON null, which is distinct from an absent string.
        if (preedit.empty() && reply.HasKey(L"commit_text")) {
            const auto commit = reply.GetNamedValue(L"commit_text");
            if (commit.ValueType() == JsonValueType::String) value = commit.GetString();
        }
        std::wstring text;
        bool han = false;
        for (wchar_t c : value) {
            if (han && ((c >= L'A' && c <= L'Z') || (c >= L'a' && c <= L'z'))) text += L' ';
            text += c;
            han = (c >= 0x3400 && c <= 0x9fff) || (c >= 0xf900 && c <= 0xfaff);
        }
        return {std::move(text), reply.GetNamedBoolean(L"handled"), !preedit.empty()};
    }
};
}
