#include "HostClient.h"
#include "Diag.h"
#include <sddl.h>
#include <algorithm>
#include <vector>

namespace esi {
namespace {
constexpr DWORD kMaxFrameBytes = 1024 * 1024;
constexpr ULONGLONG kLaunchCooldownMs = 3000;
// 單次管線 I/O 的等待上限。宿主停滯時絕不凍結應用程式 UI 執行緒（Edge、LINE 等）。
constexpr DWORD kIoTimeoutMs = 600;
// 開啟會話時宿主可能正在冷啟動載入 37 MB 詞庫，給予充裕上限（涵蓋首次防毒掃描）。
constexpr DWORD kOpenSessionTimeoutMs = 5000;
// 宿主無回應或連線失敗後，在此期間內直接放行按鍵，不再重試阻塞。
constexpr ULONGLONG kUnavailableBackoffMs = 2000;
// 啟動宿主後等待管線出現的上限（60 * 25ms = 1500ms，涵蓋防毒首次掃描）。
constexpr int kLaunchWaitSteps = 60;
} // namespace

std::wstring currentProcessFileName() {
    std::wstring path(32768, L'\0');
    const DWORD len = GetModuleFileNameW(nullptr, path.data(), static_cast<DWORD>(path.size()));
    if (!len || len == path.size()) return {};
    path.resize(len);
    return std::filesystem::path(path).filename().wstring();
}

std::wstring HostClient::currentUserPipeName() {
    HANDLE token = nullptr;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return {};
    struct Guard {
        HANDLE handle;
        ~Guard() { if (handle) CloseHandle(handle); }
    } tokenGuard{token};

    DWORD needed = 0;
    GetTokenInformation(token, TokenUser, nullptr, 0, &needed);
    if (!needed) return {};
    std::vector<unsigned char> buffer(needed);
    if (!GetTokenInformation(token, TokenUser, buffer.data(), needed, &needed)) return {};
    auto* user = reinterpret_cast<TOKEN_USER*>(buffer.data());
    LPWSTR sidText = nullptr;
    if (!ConvertSidToStringSidW(user->User.Sid, &sidText) || !sidText) return {};
    std::wstring pipe = L"\\\\.\\pipe\\EasySmartInput.v1." + std::wstring(sidText);
    LocalFree(sidText);
    return pipe;
}

void HostClient::disconnect() noexcept {
    if (pipe_ != INVALID_HANDLE_VALUE) {
        CloseHandle(pipe_);
        pipe_ = INVALID_HANDLE_VALUE;
    }
    sessionId_ = 0;
}

void HostClient::markUnavailable() noexcept {
    diag::log(L"HostClient: I/O failed or timed out, backing off");
    disconnect();
    unavailableUntil_ = GetTickCount64() + kUnavailableBackoffMs;
}

void HostClient::close() noexcept {
    if (pipe_ != INVALID_HANDLE_VALUE && sessionId_ != 0) {
        try {
            json::JsonObject req;
            req.SetNamedValue(L"op", json::JsonValue::CreateStringValue(L"close_session"));
            req.SetNamedValue(L"session_id", json::JsonValue::CreateNumberValue(static_cast<double>(sessionId_)));
            (void)roundTrip(req);
        } catch (...) {}
    }
    disconnect();
}

bool HostClient::connectOnce() {
    const auto name = currentUserPipeName();
    if (name.empty()) return false;
    for (int attempt = 0; attempt < 2; ++attempt) {
        HANDLE handle = CreateFileW(
            name.c_str(), GENERIC_READ | GENERIC_WRITE, 0, nullptr, OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED, nullptr);
        if (handle != INVALID_HANDLE_VALUE) {
            pipe_ = handle;
            return true;
        }
        const DWORD err = GetLastError();
        if (err == ERROR_PIPE_BUSY) {
            WaitNamedPipeW(name.c_str(), 150);
            continue;
        }
        diag::log(L"HostClient::connectOnce failed err=%lu pipe=%s", err, name.c_str());
        return false;
    }
    return false;
}

bool HostClient::launchHostIfNeeded() noexcept {
    const ULONGLONG now = GetTickCount64();
    if (lastLaunchAttempt_ && now - lastLaunchAttempt_ < kLaunchCooldownMs) return false;
    lastLaunchAttempt_ = now;
    try {
        const auto hostExe = installRootDirectory() / L"EasySmartInputHost.exe";
        std::error_code ec;
        if (!std::filesystem::is_regular_file(hostExe, ec)) return false;
        std::wstring command = L"\"" + hostExe.wstring() + L"\"";
        STARTUPINFOW startup{};
        startup.cb = sizeof(startup);
        PROCESS_INFORMATION child{};
        if (CreateProcessW(hostExe.c_str(), command.data(), nullptr, nullptr, FALSE,
                           CREATE_NO_WINDOW | DETACHED_PROCESS, nullptr,
                           hostExe.parent_path().c_str(), &startup, &child)) {
            CloseHandle(child.hThread);
            CloseHandle(child.hProcess);
            return true;
        }
    } catch (...) {}
    return false;
}

bool HostClient::ensureConnected() {
    if (pipe_ != INVALID_HANDLE_VALUE) return true;
    diag::log(L"HostClient: connecting (unavailableForMs=%lld)",
        static_cast<long long>(unavailableUntil_) - static_cast<long long>(GetTickCount64()));
    if (GetTickCount64() < unavailableUntil_) return false;
    if (connectOnce()) return true;
    if (!launchHostIfNeeded()) {
        unavailableUntil_ = GetTickCount64() + kUnavailableBackoffMs;
        return false;
    }
    // 常駐宿主啟動後會立即預先綁定管線，一旦連上即刻返回；逾時則退避，避免每個按鍵都阻塞
    for (int wait = 0; wait < kLaunchWaitSteps; ++wait) {
        Sleep(25);
        if (connectOnce()) return true;
    }
    unavailableUntil_ = GetTickCount64() + kUnavailableBackoffMs;
    return false;
}

// 以重疊 I/O 讀寫整個緩衝區，總時間受 deadline 限制；逾時即取消 I/O 並回報失敗。
bool HostClient::transfer(bool write, void* data, DWORD size, ULONGLONG deadline) noexcept {
    if (!event_) {
        event_ = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        if (!event_) return false;
    }
    auto* bytes = static_cast<unsigned char*>(data);
    DWORD total = 0;
    while (total < size) {
        OVERLAPPED overlapped{};
        overlapped.hEvent = event_;
        ResetEvent(event_);
        const BOOL started = write
            ? WriteFile(pipe_, bytes + total, size - total, nullptr, &overlapped)
            : ReadFile(pipe_, bytes + total, size - total, nullptr, &overlapped);
        if (!started) {
            const DWORD err = GetLastError();
            if (err != ERROR_IO_PENDING) {
                diag::log(L"HostClient::transfer %s failed err=%lu", write ? L"write" : L"read", err);
                return false;
            }
            const ULONGLONG now = GetTickCount64();
            const DWORD remaining = now >= deadline ? 0 : static_cast<DWORD>(deadline - now);
            if (WaitForSingleObject(event_, remaining) != WAIT_OBJECT_0) {
                diag::log(L"HostClient::transfer %s timed out", write ? L"write" : L"read");
                CancelIoEx(pipe_, &overlapped);
                DWORD ignored = 0;
                GetOverlappedResult(pipe_, &overlapped, &ignored, TRUE);
                return false;
            }
        }
        DWORD done = 0;
        if (!GetOverlappedResult(pipe_, &overlapped, &done, TRUE) || done == 0) {
            diag::log(L"HostClient::transfer %s result failed err=%lu done=%lu",
                write ? L"write" : L"read", GetLastError(), done);
            return false;
        }
        total += done;
    }
    return true;
}

std::optional<json::JsonObject> HostClient::roundTrip(const json::JsonObject& request) {
    diag::Stopwatch trip;
    if (!ensureConnected()) {
        diag::log(L"roundTrip: not connected %.2fms", trip.ms());
        return std::nullopt;
    }
    std::string payload = winrt::to_string(request.Stringify());
    if (payload.empty() || payload.size() > kMaxFrameBytes) return std::nullopt;
    uint32_t length = static_cast<uint32_t>(payload.size());
    const bool opening = request.HasKey(L"op") && request.GetNamedString(L"op") == L"open_session";
    const ULONGLONG deadline = GetTickCount64() + (opening ? kOpenSessionTimeoutMs : kIoTimeoutMs);
    if (!transfer(true, &length, sizeof(length), deadline) ||
        !transfer(true, payload.data(), static_cast<DWORD>(payload.size()), deadline)) {
        markUnavailable();
        return std::nullopt;
    }
    uint32_t replyLength = 0;
    if (!transfer(false, &replyLength, sizeof(replyLength), deadline) ||
        replyLength == 0 || replyLength > kMaxFrameBytes) {
        markUnavailable();
        return std::nullopt;
    }
    std::string replyBytes(replyLength, '\0');
    if (!transfer(false, replyBytes.data(), replyLength, deadline)) {
        markUnavailable();
        return std::nullopt;
    }
    diag::log(L"roundTrip: ok req=%uB reply=%uB %.2fms", length, replyLength, trip.ms());
    return json::JsonObject::Parse(winrt::to_hstring(replyBytes));
}

void HostClient::parsePreferences(const json::JsonObject& prefs) {
    if (isJsonValue(prefs, L"candidate_page_size", json::JsonValueType::Number)) {
        preferences_.candidatePageSize = std::clamp(
            static_cast<UINT>(prefs.GetNamedNumber(L"candidate_page_size")), 3u, 12u);
    }
    if (isJsonValue(prefs, L"candidate_font_size", json::JsonValueType::Number)) {
        preferences_.candidateFontSize = std::clamp(
            static_cast<UINT>(prefs.GetNamedNumber(L"candidate_font_size")), 12u, 32u);
    }
    if (isJsonValue(prefs, L"candidate_orientation", json::JsonValueType::String)) {
        preferences_.horizontalCandidates = prefs.GetNamedString(L"candidate_orientation") == L"horizontal";
    }
    if (isJsonValue(prefs, L"ai_candidate_ranking_enabled", json::JsonValueType::Boolean)) {
        preferences_.aiEnabled = prefs.GetNamedBoolean(L"ai_candidate_ranking_enabled");
    }
    if (isJsonValue(prefs, L"show_ai_hint", json::JsonValueType::Boolean)) {
        preferences_.showAiHint = prefs.GetNamedBoolean(L"show_ai_hint");
    }
    if (isJsonValue(prefs, L"show_mode_hint", json::JsonValueType::Boolean)) {
        preferences_.showModeHint = prefs.GetNamedBoolean(L"show_mode_hint");
    }
    if (isJsonValue(prefs, L"mode_hint_duration_ms", json::JsonValueType::Number)) {
        preferences_.modeHintDurationMs = std::clamp(
            static_cast<UINT>(prefs.GetNamedNumber(L"mode_hint_duration_ms")), 500u, 3000u);
    }
    if (isJsonValue(prefs, L"punctuation_width", json::JsonValueType::String)) {
        preferences_.punctuationWidth = std::wstring(prefs.GetNamedString(L"punctuation_width"));
    }
    if (isJsonValue(prefs, L"ai_model_tier", json::JsonValueType::String)) {
        preferences_.aiModelTier = std::wstring(prefs.GetNamedString(L"ai_model_tier"));
    }
    if (isJsonValue(prefs, L"ai_execution_provider", json::JsonValueType::String)) {
        preferences_.aiExecutionProvider = std::wstring(prefs.GetNamedString(L"ai_execution_provider"));
    }
    if (isJsonValue(prefs, L"windows_mode_toggle_key", json::JsonValueType::String)) {
        preferences_.windowsModeToggleKey = std::wstring(prefs.GetNamedString(L"windows_mode_toggle_key"));
    }
}

bool HostClient::openSession(const std::wstring& appId) {
    if (sessionId_ != 0) return true;
    json::JsonObject req;
    req.SetNamedValue(L"op", json::JsonValue::CreateStringValue(L"open_session"));
    if (!appId.empty()) {
        req.SetNamedValue(L"app_id", json::JsonValue::CreateStringValue(appId));
    }
    auto reply = roundTrip(req);
    if (!reply || !isJsonValue(*reply, L"kind", json::JsonValueType::String) ||
        reply->GetNamedString(L"kind") != L"session_opened") {
        return false;
    }
    sessionId_ = static_cast<uint64_t>(reply->GetNamedNumber(L"session_id"));
    englishMode_ = reply->GetNamedString(L"input_mode") == L"english";
    if (isJsonValue(*reply, L"preferences", json::JsonValueType::Object)) {
        parsePreferences(reply->GetNamedObject(L"preferences"));
    }
    return sessionId_ != 0;
}

void HostClient::focusApp(const std::wstring& appId) {
    if (!sessionId_) {
        openSession(appId);
        return;
    }
    json::JsonObject req;
    req.SetNamedValue(L"op", json::JsonValue::CreateStringValue(L"focus_app"));
    req.SetNamedValue(L"session_id", json::JsonValue::CreateNumberValue(static_cast<double>(sessionId_)));
    if (!appId.empty()) {
        req.SetNamedValue(L"app_id", json::JsonValue::CreateStringValue(appId));
    }
    auto reply = roundTrip(req);
    if (reply && isJsonValue(*reply, L"kind", json::JsonValueType::String) &&
        reply->GetNamedString(L"kind") == L"state") {
        (void)parseState(*reply);
    }
}

Output HostClient::parseState(const json::JsonObject& reply) {
    Output output;
    const auto response = reply.GetNamedObject(L"response");
    const auto display = reply.GetNamedObject(L"display");
    if (isJsonValue(response, L"preferences", json::JsonValueType::Object)) {
        parsePreferences(response.GetNamedObject(L"preferences"));
    }
    output.handled = response.GetNamedBoolean(L"handled");
    output.englishMode = response.GetNamedString(L"input_mode") == L"english";
    englishMode_ = output.englishMode;
    output.candidateColumns = std::max(1u, static_cast<UINT>(reply.GetNamedNumber(L"candidate_columns")));

    const auto preedit = display.GetNamedString(L"preedit");
    output.composing = !preedit.empty();
    if (output.composing) {
        output.text.assign(preedit.c_str(), preedit.size());
        const auto selection = display.GetNamedObject(L"selection_utf16");
        const size_t start = std::min<size_t>(
            output.text.size(), static_cast<size_t>(selection.GetNamedNumber(L"location")));
        const size_t len = static_cast<size_t>(selection.GetNamedNumber(L"length"));
        output.selectionStart = static_cast<UINT>(start);
        output.caret = static_cast<UINT>(std::min<size_t>(output.text.size(), start + len));
    } else if (isJsonValue(display, L"commit_text", json::JsonValueType::String)) {
        const auto committed = display.GetNamedString(L"commit_text");
        output.text.assign(committed.c_str(), committed.size());
        output.selectionStart = output.caret = static_cast<UINT>(output.text.size());
    }

    if (isJsonValue(response, L"error", json::JsonValueType::String)) {
        output.error = response.GetNamedString(L"error");
    }
    if (isJsonValue(response, L"snippet_suggestion", json::JsonValueType::Object)) {
        const auto snippet = response.GetNamedObject(L"snippet_suggestion");
        if (isJsonValue(snippet, L"trigger", json::JsonValueType::String) &&
            isJsonValue(snippet, L"expansion", json::JsonValueType::String)) {
            output.snippetTrigger = std::wstring(snippet.GetNamedString(L"trigger"));
            output.snippetExpansion = std::wstring(snippet.GetNamedString(L"expansion"));
        }
    }
    if (isJsonValue(display, L"ai_selection_notice", json::JsonValueType::Object)) {
        const auto notice = display.GetNamedObject(L"ai_selection_notice");
        if (isJsonValue(notice, L"kind", json::JsonValueType::String) &&
            isJsonValue(notice, L"text", json::JsonValueType::String)) {
            output.aiNoticeKind = std::wstring(notice.GetNamedString(L"kind"));
            output.aiNoticeText = std::wstring(notice.GetNamedString(L"text"));
        }
    }
    if (response.GetNamedBoolean(L"candidates_visible")) {
        for (const auto& item : response.GetNamedArray(L"candidates")) {
            const auto row = item.GetObject();
            const auto text = row.GetNamedString(L"text");
            const auto label = isJsonValue(row, L"display_text", json::JsonValueType::String)
                ? row.GetNamedString(L"display_text") : text;
            output.candidates.push_back({
                std::wstring(text),
                std::wstring(label),
                row.GetNamedString(L"kind") == L"chinese",
                row.GetNamedBoolean(L"is_pinned"),
            });
        }
        if (isJsonValue(response, L"selected_index", json::JsonValueType::Number)) {
            output.selected = static_cast<UINT>(response.GetNamedNumber(L"selected_index"));
        }
        if (isJsonValue(response, L"candidate_reading", json::JsonValueType::String)) {
            output.reading = response.GetNamedString(L"candidate_reading");
        }
    }
    return output;
}

std::optional<Output> HostClient::handleEvent(const json::JsonObject& operation, bool compact) {
    if (!sessionId_ && !openSession(currentProcessFileName())) return std::nullopt;
    json::JsonObject req;
    req.SetNamedValue(L"op", json::JsonValue::CreateStringValue(L"handle_event"));
    req.SetNamedValue(L"session_id", json::JsonValue::CreateNumberValue(static_cast<double>(sessionId_)));
    req.SetNamedValue(L"compact", json::JsonValue::CreateBooleanValue(compact));
    req.SetNamedValue(L"event", operation);
    auto reply = roundTrip(req);
    if (!reply || !isJsonValue(*reply, L"kind", json::JsonValueType::String) ||
        reply->GetNamedString(L"kind") != L"state") {
        return std::nullopt;
    }
    return parseState(*reply);
}

std::optional<json::JsonObject> HostClient::sendRawEvent(const json::JsonObject& operation, bool compact) {
    if (!sessionId_ && !openSession(currentProcessFileName())) return std::nullopt;
    json::JsonObject req;
    req.SetNamedValue(L"op", json::JsonValue::CreateStringValue(L"handle_event"));
    req.SetNamedValue(L"session_id", json::JsonValue::CreateNumberValue(static_cast<double>(sessionId_)));
    req.SetNamedValue(L"compact", json::JsonValue::CreateBooleanValue(compact));
    req.SetNamedValue(L"event", operation);
    auto reply = roundTrip(req);
    if (!reply || !isJsonValue(*reply, L"kind", json::JsonValueType::String) ||
        reply->GetNamedString(L"kind") != L"state") {
        return std::nullopt;
    }
    return reply->GetNamedObject(L"response");
}

std::optional<Output> HostClient::candidateCommand(const json::JsonObject& command) {
    if (!sessionId_ && !openSession(currentProcessFileName())) return std::nullopt;
    json::JsonObject req;
    req.SetNamedValue(L"op", json::JsonValue::CreateStringValue(L"candidate"));
    req.SetNamedValue(L"session_id", json::JsonValue::CreateNumberValue(static_cast<double>(sessionId_)));
    req.SetNamedValue(L"command", command);
    auto reply = roundTrip(req);
    if (!reply || !isJsonValue(*reply, L"kind", json::JsonValueType::String) ||
        reply->GetNamedString(L"kind") != L"state") {
        return std::nullopt;
    }
    return parseState(*reply);
}

json::JsonObject HostClient::keyEvent(const wchar_t* kind, wchar_t character, bool shift) {
    auto operation = makeJsonEvent(L"key");
    operation.SetNamedValue(L"key", json::JsonValue::CreateStringValue(kind));
    if (character) {
        operation.SetNamedValue(L"text", json::JsonValue::CreateStringValue(std::wstring(1, character)));
    }
    json::JsonObject modifiers;
    modifiers.SetNamedValue(L"shift", json::JsonValue::CreateBooleanValue(shift));
    operation.SetNamedValue(L"modifiers", modifiers);
    return operation;
}

} // namespace esi
