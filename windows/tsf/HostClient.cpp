#include "HostClient.h"
#include <sddl.h>
#include <algorithm>
#include <vector>

namespace esi {
namespace {
constexpr DWORD kMaxFrameBytes = 1024 * 1024;
constexpr ULONGLONG kLaunchCooldownMs = 3000;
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
            name.c_str(), GENERIC_READ | GENERIC_WRITE, 0, nullptr, OPEN_EXISTING, 0, nullptr);
        if (handle != INVALID_HANDLE_VALUE) {
            pipe_ = handle;
            return true;
        }
        if (GetLastError() == ERROR_PIPE_BUSY) {
            WaitNamedPipeW(name.c_str(), 150);
            continue;
        }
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
    if (connectOnce()) return true;
    if (!launchHostIfNeeded()) return false;
    // 常駐宿主啟動後會立即預先綁定管線；給予充裕上限涵蓋首次防毒掃描，一旦連上即刻返回
    for (int wait = 0; wait < 60; ++wait) {
        Sleep(25);
        if (connectOnce()) return true;
    }
    return false;
}

bool HostClient::writeAll(HANDLE handle, const void* data, DWORD size) noexcept {
    const auto* bytes = static_cast<const unsigned char*>(data);
    DWORD writtenTotal = 0;
    while (writtenTotal < size) {
        DWORD written = 0;
        if (!WriteFile(handle, bytes + writtenTotal, size - writtenTotal, &written, nullptr) || written == 0)
            return false;
        writtenTotal += written;
    }
    return true;
}

bool HostClient::readAll(HANDLE handle, void* data, DWORD size) noexcept {
    auto* bytes = static_cast<unsigned char*>(data);
    DWORD readTotal = 0;
    while (readTotal < size) {
        DWORD read = 0;
        if (!ReadFile(handle, bytes + readTotal, size - readTotal, &read, nullptr) || read == 0)
            return false;
        readTotal += read;
    }
    return true;
}

std::optional<json::JsonObject> HostClient::roundTrip(const json::JsonObject& request) {
    if (!ensureConnected()) return std::nullopt;
    const std::string payload = winrt::to_string(request.Stringify());
    if (payload.empty() || payload.size() > kMaxFrameBytes) return std::nullopt;
    const uint32_t length = static_cast<uint32_t>(payload.size());
    if (!writeAll(pipe_, &length, sizeof(length)) ||
        !writeAll(pipe_, payload.data(), static_cast<DWORD>(payload.size()))) {
        disconnect();
        return std::nullopt;
    }
    uint32_t replyLength = 0;
    if (!readAll(pipe_, &replyLength, sizeof(replyLength)) ||
        replyLength == 0 || replyLength > kMaxFrameBytes) {
        disconnect();
        return std::nullopt;
    }
    std::string replyBytes(replyLength, '\0');
    if (!readAll(pipe_, replyBytes.data(), replyLength)) {
        disconnect();
        return std::nullopt;
    }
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
