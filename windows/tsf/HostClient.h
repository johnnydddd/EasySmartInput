#pragma once
#include "Service.h"
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Data.Json.h>
#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace esi {
namespace json = winrt::Windows::Data::Json;

inline json::JsonObject makeJsonEvent(const wchar_t* type) {
    json::JsonObject value;
    value.SetNamedValue(L"type", json::JsonValue::CreateStringValue(type));
    return value;
}

inline bool isJsonValue(const json::JsonObject& object, const wchar_t* key, json::JsonValueType type) {
    return object.HasKey(key) && object.GetNamedValue(key).ValueType() == type;
}

struct Candidate {
    std::wstring text;
    std::wstring label;
    bool chinese = false;
    bool pinned = false;
};

struct Output {
    std::wstring text;
    bool handled = false;
    bool composing = false;
    bool englishMode = false;
    UINT caret = 0;
    UINT selectionStart = 0;
    UINT candidateColumns = 1;
    std::wstring reading;
    std::wstring error;
    std::wstring snippetTrigger;
    std::wstring snippetExpansion;
    std::wstring aiNoticeKind;
    std::wstring aiNoticeText;
    std::vector<Candidate> candidates;
    UINT selected = 0;
};

struct HostPreferences {
    UINT candidatePageSize = 8;
    UINT candidateFontSize = 15;
    bool horizontalCandidates = false;
    bool aiEnabled = false;
    bool showAiHint = true;
    bool showModeHint = true;
    UINT modeHintDurationMs = 1200;
    std::wstring punctuationWidth = L"half";
    std::wstring aiModelTier = L"standard";
    std::wstring aiExecutionProvider = L"auto";
    std::wstring windowsModeToggleKey = L"shift_tap";
};

// 連線至 Per-User EasySmartInputHost.exe 的輕量 Named Pipe 用戶端。
// 所有詞庫、SQLite 個人資料、中英間距與候選導覽均由常駐宿主集中處理，
// Thin TSF DLL 不再於每個應用程式內重複載入引擎。
class HostClient {
    HANDLE pipe_ = INVALID_HANDLE_VALUE;
    uint64_t sessionId_ = 0;
    ULONGLONG lastLaunchAttempt_ = 0;
    ULONGLONG lastLaunchSuccess_ = 0;
    ULONGLONG unavailableUntil_ = 0;
    HANDLE event_ = nullptr;
    bool englishMode_ = false;
    HostPreferences preferences_{};

    bool ensureConnected();
    bool connectOnce();
    void disconnect() noexcept;
    void markUnavailable() noexcept;
    bool transfer(bool write, void* data, DWORD size, ULONGLONG deadline) noexcept;
    bool launchHostIfNeeded() noexcept;
    std::optional<json::JsonObject> roundTrip(const json::JsonObject& request);
    static std::wstring currentUserPipeName();
    Output parseState(const json::JsonObject& reply);
    void parsePreferences(const json::JsonObject& prefs);

public:
    ~HostClient() {
        close();
        if (event_) CloseHandle(event_);
    }

    bool openSession(const std::wstring& appId);
    void prewarmHost() noexcept;
    void focusApp(const std::wstring& appId);
    void close() noexcept;
    bool hasSession() const noexcept { return sessionId_ != 0; }
    bool englishMode() const noexcept { return englishMode_; }
    const HostPreferences& preferences() const noexcept { return preferences_; }

    std::optional<Output> handleEvent(const json::JsonObject& operation, bool compact = true);
    std::optional<json::JsonObject> sendRawEvent(const json::JsonObject& operation, bool compact = true);
    std::optional<Output> candidateCommand(const json::JsonObject& command);

    static json::JsonObject keyEvent(const wchar_t* kind, wchar_t character = 0, bool shift = false);
};

std::wstring currentProcessFileName();

} // namespace esi
