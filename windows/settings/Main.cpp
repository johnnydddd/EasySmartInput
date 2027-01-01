#include "../resources/Resource.h"
#include "../tsf/Engine.h"
#include "ModelAndUpdate.h"
#include <windows.h>
#include <commdlg.h>
#include <dwmapi.h>
#include <shellapi.h>
#include <wrl.h>
#include <WebView2.h>
#include <filesystem>
#include <fstream>
#include <memory>
#include <string>
#include <vector>

namespace {
using namespace esi;
using Microsoft::WRL::Callback;
using Microsoft::WRL::ComPtr;

constexpr UINT kMsgPushTheme = WM_APP + 1;
constexpr UINT kMsgPushAi = WM_APP + 2;

bool isSystemDarkMode() noexcept {
    DWORD light = 1;
    DWORD size = sizeof(light);
    if (RegGetValueW(HKEY_CURRENT_USER,
                     L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                     L"AppsUseLightTheme", RRF_RT_REG_DWORD, nullptr, &light, &size) == ERROR_SUCCESS) {
        return light == 0;
    }
    return false;
}

std::wstring formatAccentCssHex(bool dark) {
    DWORD abgr = 0;
    DWORD size = sizeof(abgr);
    if (RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\DWM",
                     L"AccentColor", RRF_RT_REG_DWORD, nullptr, &abgr, &size) == ERROR_SUCCESS) {
        wchar_t hex[16]{};
        swprintf_s(hex, L"#%02x%02x%02x",
                   static_cast<unsigned>(abgr & 0xFF),
                   static_cast<unsigned>((abgr >> 8) & 0xFF),
                   static_cast<unsigned>((abgr >> 16) & 0xFF));
        return hex;
    }
    return dark ? L"#60cdff" : L"#0067c0";
}

bool applyMicaBackdrop(HWND window, bool dark) noexcept {
    const BOOL darkValue = dark ? TRUE : FALSE;
    (void)DwmSetWindowAttribute(window, 20, &darkValue, sizeof(darkValue));
    // DWMWA_SYSTEMBACKDROP_TYPE (38): DWMSBT_MAINWINDOW (2 = Mica)
    const DWORD mica = 2u;
    return SUCCEEDED(DwmSetWindowAttribute(window, 38, &mica, sizeof(mica)));
}

std::wstring loadEmbeddedHtml() {
    HRSRC res = FindResourceW(nullptr, MAKEINTRESOURCEW(IDR_SETTINGS_HTML), RT_RCDATA);
    if (!res) return {};
    HGLOBAL loaded = LoadResource(nullptr, res);
    if (!loaded) return {};
    const DWORD bytes = SizeofResource(nullptr, res);
    const auto* ptr = static_cast<const char*>(LockResource(loaded));
    if (!ptr || !bytes) return {};
    return std::wstring(winrt::to_hstring(std::string_view(ptr, bytes)));
}

std::wstring timestampBackupName() {
    SYSTEMTIME st{};
    GetLocalTime(&st);
    wchar_t buf[64]{};
    swprintf_s(buf, L"EasySmartInput-%04u-%02u-%02u-%02u%02u%02u.json",
               st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond);
    return buf;
}

class SettingsApp {
    std::filesystem::path resources_;
    std::filesystem::path userDir_;
    Engine engine_;
    settings::ModelAndUpdateManager aiAndUpdates_;
    json::JsonArray domainsCatalog_;
    HWND window_ = nullptr;
    ComPtr<ICoreWebView2Controller> controller_;
    ComPtr<ICoreWebView2> webview_;
    bool micaEnabled_ = false;
    std::wstring version_ = L"0.5.36";
    int build_ = 96;

    void loadCatalogAndVersion() {
        std::ifstream file(resources_ / L"dictionaries" / L"domains.json", std::ios::binary);
        if (!file) throw std::runtime_error("Missing domain catalog");
        const std::string bytes((std::istreambuf_iterator<char>(file)), {});
        domainsCatalog_ = json::JsonArray::Parse(winrt::to_hstring(bytes));

        // 嘗試從 PE 版本資源讀取版本與組建號
        std::wstring exePath(32768, L'\0');
        const DWORD len = GetModuleFileNameW(nullptr, exePath.data(), static_cast<DWORD>(exePath.size()));
        if (len && len < exePath.size()) {
            exePath.resize(len);
            DWORD handle = 0;
            const DWORD size = GetFileVersionInfoSizeW(exePath.c_str(), &handle);
            if (size) {
                std::vector<unsigned char> ver(size);
                if (GetFileVersionInfoW(exePath.c_str(), 0, size, ver.data())) {
                    VS_FIXEDFILEINFO* fixed = nullptr;
                    UINT fixedLen = 0;
                    if (VerQueryValueW(ver.data(), L"\\", reinterpret_cast<void**>(&fixed), &fixedLen) && fixed) {
                        version_ = std::to_wstring(HIWORD(fixed->dwProductVersionMS)) + L"." +
                                   std::to_wstring(LOWORD(fixed->dwProductVersionMS)) + L"." +
                                   std::to_wstring(HIWORD(fixed->dwProductVersionLS));
                        build_ = LOWORD(fixed->dwProductVersionLS);
                    }
                }
            }
        }
    }

    json::JsonObject buildFullState() {
        const auto settings = engine_.checked(event(L"get_settings"));
        json::JsonObject state;
        state.SetNamedValue(L"version", json::JsonValue::CreateStringValue(version_));
        state.SetNamedValue(L"build", json::JsonValue::CreateNumberValue(build_));
        state.SetNamedValue(L"preferences", settings.GetNamedObject(L"preferences"));
        state.SetNamedValue(L"active_domains", settings.GetNamedArray(L"active_domains"));
        state.SetNamedValue(L"domains_catalog", domainsCatalog_);
        state.SetNamedValue(L"snippets", settings.GetNamedArray(L"snippets"));
        state.SetNamedValue(L"user_phrases", settings.GetNamedArray(L"user_phrases"));
        state.SetNamedValue(L"english_terms", settings.GetNamedArray(L"english_terms"));
        state.SetNamedValue(L"pinned_candidates", settings.GetNamedArray(L"pinned_candidates"));
        state.SetNamedValue(L"ai", aiAndUpdates_.statusJson());
        if (isValue(settings, L"error", json::JsonValueType::String)) {
            state.SetNamedValue(L"error", settings.GetNamedValue(L"error"));
        }
        return state;
    }

    void persist(const json::JsonObject& op) {
        engine_.checked(op);
        engine_.checked(event(L"flush_user_data"));
    }

    void pushEvent(const wchar_t* name, const json::JsonObject& payload) {
        if (!webview_) return;
        json::JsonObject msg;
        msg.SetNamedValue(L"event", json::JsonValue::CreateStringValue(name));
        msg.SetNamedValue(L"payload", payload);
        webview_->PostWebMessageAsJson(msg.Stringify().c_str());
    }

    void pushTheme() {
        const bool dark = isSystemDarkMode();
        micaEnabled_ = applyMicaBackdrop(window_, dark);
        json::JsonObject payload;
        payload.SetNamedValue(L"dark", json::JsonValue::CreateBooleanValue(dark));
        payload.SetNamedValue(L"mica", json::JsonValue::CreateBooleanValue(micaEnabled_));
        payload.SetNamedValue(L"accent", json::JsonValue::CreateStringValue(formatAccentCssHex(dark)));
        pushEvent(L"theme", payload);
    }

    std::wstring pickFileDialog(bool save, const wchar_t* filter, const wchar_t* defExt, const std::wstring& defaultName = {}) {
        wchar_t file[4096]{};
        if (!defaultName.empty()) wcscpy_s(file, defaultName.c_str());
        OPENFILENAMEW dialog{};
        dialog.lStructSize = sizeof(dialog);
        dialog.hwndOwner = window_;
        dialog.lpstrFilter = filter;
        dialog.lpstrFile = file;
        dialog.nMaxFile = ARRAYSIZE(file);
        dialog.lpstrDefExt = defExt;
        dialog.Flags = OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_NODEREFERENCELINKS |
            (save ? OFN_OVERWRITEPROMPT : OFN_FILEMUSTEXIST);
        const BOOL ok = save ? GetSaveFileNameW(&dialog) : GetOpenFileNameW(&dialog);
        if (!ok) return {};
        return file;
    }

    json::IJsonValue dispatchRpc(const std::wstring& method, const json::JsonObject& params) {
        if (method == L"get_state") return buildFullState();

        if (method == L"update_preferences") {
            const auto prefs = params.GetNamedObject(L"preferences");
            auto op = event(L"update_preferences");
            op.SetNamedValue(L"preferences", prefs);
            persist(op);
            if (isValue(prefs, L"ai_execution_provider", json::JsonValueType::String)) {
                aiAndUpdates_.syncProviderPreference(std::wstring(prefs.GetNamedString(L"ai_execution_provider")));
            }
            return buildFullState();
        }
        if (method == L"upsert_snippet") {
            auto op = event(L"upsert_snippet");
            op.SetNamedValue(L"trigger", params.GetNamedValue(L"trigger"));
            op.SetNamedValue(L"expansion", params.GetNamedValue(L"expansion"));
            persist(op);
            return buildFullState();
        }
        if (method == L"remove_snippet") {
            auto op = event(L"remove_snippet");
            op.SetNamedValue(L"trigger", params.GetNamedValue(L"trigger"));
            persist(op);
            return buildFullState();
        }
        if (method == L"validate_user_phrase") {
            auto op = event(L"validate_user_phrase");
            op.SetNamedValue(L"reading", params.GetNamedValue(L"reading"));
            op.SetNamedValue(L"text", params.GetNamedValue(L"text"));
            const auto reply = engine_.send(op);
            json::JsonObject out;
            out.SetNamedValue(L"error", isValue(reply, L"error", json::JsonValueType::String)
                ? reply.GetNamedValue(L"error") : json::JsonValue::CreateNullValue());
            return out;
        }
        if (method == L"suggest_user_phrase_reading") {
            auto op = event(L"suggest_user_phrase_reading");
            op.SetNamedValue(L"text", params.GetNamedValue(L"text"));
            const auto reply = engine_.send(op);
            json::JsonObject out;
            out.SetNamedValue(L"suggested_reading", isValue(reply, L"suggested_reading", json::JsonValueType::String)
                ? reply.GetNamedValue(L"suggested_reading") : json::JsonValue::CreateNullValue());
            return out;
        }
        if (method == L"upsert_user_phrase" || method == L"replace_user_phrase") {
            auto op = event(method.c_str());
            op.SetNamedValue(L"reading", params.GetNamedValue(L"reading"));
            op.SetNamedValue(L"text", params.GetNamedValue(L"text"));
            if (method == L"replace_user_phrase" && params.HasKey(L"previous")) {
                op.SetNamedValue(L"previous", params.GetNamedValue(L"previous"));
            }
            persist(op);
            return buildFullState();
        }
        if (method == L"remove_user_phrase") {
            auto op = event(L"remove_user_phrase");
            op.SetNamedValue(L"reading", params.GetNamedValue(L"reading"));
            op.SetNamedValue(L"text", params.GetNamedValue(L"text"));
            persist(op);
            return buildFullState();
        }
        if (method == L"add_english_term" || method == L"remove_english_term") {
            auto op = event(method.c_str());
            op.SetNamedValue(L"term", params.GetNamedValue(L"term"));
            persist(op);
            return buildFullState();
        }
        if (method == L"unpin_candidate") {
            auto op = event(L"set_pinned_candidate");
            op.SetNamedValue(L"reading", params.GetNamedValue(L"reading"));
            op.SetNamedValue(L"text", params.GetNamedValue(L"text"));
            op.SetNamedValue(L"pinned", json::JsonValue::CreateBooleanValue(false));
            persist(op);
            return buildFullState();
        }
        if (method == L"export_backup") {
            const auto path = pickFileDialog(true, L"JSON 備份\0*.json\0", L"json", timestampBackupName());
            json::JsonObject out;
            if (path.empty()) {
                out.SetNamedValue(L"cancelled", json::JsonValue::CreateBooleanValue(true));
                return out;
            }
            std::error_code ec;
            std::filesystem::remove(path, ec);
            auto op = event(L"export_backup");
            op.SetNamedValue(L"path", json::JsonValue::CreateStringValue(path));
            persist(op);
            out.SetNamedValue(L"path", json::JsonValue::CreateStringValue(path));
            return out;
        }
        if (method == L"pick_and_preview_backup") {
            const auto path = pickFileDialog(false, L"JSON 備份\0*.json\0", L"json");
            if (path.empty()) return json::JsonValue::CreateNullValue();
            std::ifstream f(path, std::ios::binary);
            if (!f) throw winrt::hresult_error(E_FAIL, L"無法讀取備份檔案");
            const std::string raw((std::istreambuf_iterator<char>(f)), {});
            const auto doc = json::JsonObject::Parse(winrt::to_hstring(raw));
            if (doc.GetNamedString(L"format") != L"EasySmartInputBackup") {
                throw winrt::hresult_error(E_FAIL, L"不是有效的 EasySmartInput 備份檔案");
            }
            auto countArr = [&](const wchar_t* k) -> double {
                return isValue(doc, k, json::JsonValueType::Array) ? static_cast<double>(doc.GetNamedArray(k).Size()) : 0.0;
            };
            json::JsonObject preview;
            preview.SetNamedValue(L"path", json::JsonValue::CreateStringValue(path));
            preview.SetNamedValue(L"user_phrases", json::JsonValue::CreateNumberValue(countArr(L"user_phrases")));
            preview.SetNamedValue(L"english_terms", json::JsonValue::CreateNumberValue(countArr(L"english_terms")));
            preview.SetNamedValue(L"snippets", json::JsonValue::CreateNumberValue(countArr(L"snippets")));
            preview.SetNamedValue(L"pinned_candidates", json::JsonValue::CreateNumberValue(countArr(L"pinned_candidates")));
            return preview;
        }
        if (method == L"confirm_import_backup") {
            auto op = event(L"import_backup");
            op.SetNamedValue(L"path", params.GetNamedValue(L"path"));
            persist(op);
            return buildFullState();
        }
        if (method == L"download_ai_model") {
            aiAndUpdates_.startDownload(params.GetNamedString(L"tier") == L"advanced");
            return buildFullState();
        }
        if (method == L"import_ai_model") {
            const auto path = pickFileDialog(false, L"ONNX 模型壓縮檔\0*.zip\0", L"zip");
            if (!path.empty()) {
                std::wstring err;
                if (!aiAndUpdates_.importLocalArchive(params.GetNamedString(L"tier") == L"advanced", path, err)) {
                    throw winrt::hresult_error(E_FAIL, err);
                }
            }
            return buildFullState();
        }
        if (method == L"cancel_ai_download") {
            aiAndUpdates_.cancelDownload(params.GetNamedString(L"tier") == L"advanced");
            return buildFullState();
        }
        if (method == L"remove_ai_model") {
            std::wstring err;
            if (!aiAndUpdates_.removeModel(params.GetNamedString(L"tier") == L"advanced", err)) {
                throw winrt::hresult_error(E_FAIL, err);
            }
            return buildFullState();
        }
        if (method == L"check_update") {
            return settings::ModelAndUpdateManager::checkLatestRelease(version_);
        }
        if (method == L"open_external_url") {
            const std::wstring url(params.GetNamedString(L"url"));
            // 僅允許安全開啟 GitHub HTTPS 連結，防止任意命令執行
            if (url.rfind(L"https://github.com/", 0) == 0) {
                ShellExecuteW(window_, L"open", url.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
            }
            return json::JsonValue::CreateNullValue();
        }
        throw winrt::hresult_error(E_INVALIDARG, L"未知的設定指令");
    }

    void handleWebMessage(const wchar_t* jsonText) {
        if (!webview_ || !jsonText) return;
        json::JsonObject reply;
        double id = 0;
        try {
            const auto req = json::JsonObject::Parse(jsonText);
            id = req.GetNamedNumber(L"id");
            const std::wstring method(req.GetNamedString(L"method"));
            const auto params = isValue(req, L"params", json::JsonValueType::Object)
                ? req.GetNamedObject(L"params") : json::JsonObject();
            reply.SetNamedValue(L"id", json::JsonValue::CreateNumberValue(id));
            reply.SetNamedValue(L"ok", json::JsonValue::CreateBooleanValue(true));
            reply.SetNamedValue(L"result", dispatchRpc(method, params));
        } catch (const winrt::hresult_error& error) {
            reply.SetNamedValue(L"id", json::JsonValue::CreateNumberValue(id));
            reply.SetNamedValue(L"ok", json::JsonValue::CreateBooleanValue(false));
            reply.SetNamedValue(L"error", json::JsonValue::CreateStringValue(error.message()));
        } catch (...) {
            reply.SetNamedValue(L"id", json::JsonValue::CreateNumberValue(id));
            reply.SetNamedValue(L"ok", json::JsonValue::CreateBooleanValue(false));
            reply.SetNamedValue(L"error", json::JsonValue::CreateStringValue(L"操作失敗，請稍後再試。"));
        }
        webview_->PostWebMessageAsJson(reply.Stringify().c_str());
    }

    void initWebView() {
        const auto dataDir = userDir_ / L"WebView2";
        CreateCoreWebView2EnvironmentWithOptions(
            nullptr, dataDir.c_str(), nullptr,
            Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>(
                [this](HRESULT result, ICoreWebView2Environment* env) -> HRESULT {
                    if (FAILED(result) || !env) {
                        MessageBoxW(window_, L"無法初始化 Microsoft Edge WebView2 執行階段。",
                                    L"EasySmartInput 設定", MB_ICONERROR);
                        DestroyWindow(window_);
                        return result;
                    }
                    return env->CreateCoreWebView2Controller(
                        window_,
                        Callback<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>(
                            [this](HRESULT hr, ICoreWebView2Controller* controller) -> HRESULT {
                                if (FAILED(hr) || !controller) return hr;
                                controller_ = controller;
                                controller_->get_CoreWebView2(&webview_);
                                ComPtr<ICoreWebView2Controller2> ctrl2;
                                if (SUCCEEDED(controller_.As(&ctrl2)) && ctrl2) {
                                    // 設為透明底以透出 Windows 11 Mica 雲母材質
                                    COREWEBVIEW2_COLOR transparent{0, 0, 0, 0};
                                    ctrl2->put_DefaultBackgroundColor(transparent);
                                }
                                ComPtr<ICoreWebView2Settings> settings;
                                if (webview_ && SUCCEEDED(webview_->get_Settings(&settings)) && settings) {
                                    settings->put_AreDefaultContextMenusEnabled(FALSE);
                                    settings->put_IsStatusBarEnabled(FALSE);
                                    settings->put_IsZoomControlEnabled(FALSE);
                                    settings->put_AreDevToolsEnabled(FALSE);
                                }
                                resizeWebView();
                                EventRegistrationToken token{};
                                webview_->add_WebMessageReceived(
                                    Callback<ICoreWebView2WebMessageReceivedEventHandler>(
                                        [this](ICoreWebView2*, ICoreWebView2WebMessageReceivedEventArgs* args) -> HRESULT {
                                            LPWSTR msg = nullptr;
                                            if (SUCCEEDED(args->get_WebMessageAsJson(&msg)) && msg) {
                                                // WebMessageAsJson 包了一層字串時先解開
                                                try {
                                                    const auto val = json::JsonValue::Parse(msg);
                                                    const std::wstring text = val.ValueType() == json::JsonValueType::String
                                                        ? std::wstring(val.GetString()) : std::wstring(msg);
                                                    handleWebMessage(text.c_str());
                                                } catch (...) {
                                                    handleWebMessage(msg);
                                                }
                                                CoTaskMemFree(msg);
                                            }
                                            return S_OK;
                                        }).Get(), &token);
                                webview_->add_NavigationCompleted(
                                    Callback<ICoreWebView2NavigationCompletedEventHandler>(
                                        [this](ICoreWebView2*, ICoreWebView2NavigationCompletedEventArgs*) -> HRESULT {
                                            pushTheme();
                                            return S_OK;
                                        }).Get(), &token);
                                const auto html = loadEmbeddedHtml();
                                if (!html.empty()) webview_->NavigateToString(html.c_str());
                                return S_OK;
                            }).Get());
                }).Get());
    }

    void resizeWebView() noexcept {
        if (!controller_ || !window_) return;
        RECT bounds{};
        GetClientRect(window_, &bounds);
        controller_->put_Bounds(bounds);
    }

    static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM w, LPARAM l) noexcept {
        auto* self = reinterpret_cast<SettingsApp*>(GetWindowLongPtrW(window, GWLP_USERDATA));
        if (message == WM_NCCREATE) {
            self = static_cast<SettingsApp*>(reinterpret_cast<CREATESTRUCTW*>(l)->lpCreateParams);
            self->window_ = window;
            SetWindowLongPtrW(window, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(self));
        }
        if (!self) return DefWindowProcW(window, message, w, l);
        switch (message) {
            case WM_CREATE:
                self->micaEnabled_ = applyMicaBackdrop(window, isSystemDarkMode());
                self->initWebView();
                return 0;
            case WM_SIZE:
                self->resizeWebView();
                return 0;
            case WM_GETMINMAXINFO: {
                const UINT dpi = GetDpiForWindow(window);
                auto* info = reinterpret_cast<MINMAXINFO*>(l);
                info->ptMinTrackSize.x = MulDiv(840, static_cast<int>(dpi ? dpi : 96), 96);
                info->ptMinTrackSize.y = MulDiv(560, static_cast<int>(dpi ? dpi : 96), 96);
                return 0;
            }
            case WM_SETTINGCHANGE:
                PostMessageW(window, kMsgPushTheme, 0, 0);
                return 0;
            case kMsgPushTheme:
                self->pushTheme();
                return 0;
            case kMsgPushAi:
                self->pushEvent(L"ai_progress", json::JsonObject());
                return 0;
            case WM_DESTROY:
                self->controller_.Reset();
                self->webview_.Reset();
                PostQuitMessage(0);
                return 0;
        }
        return DefWindowProcW(window, message, w, l);
    }

public:
    explicit SettingsApp(std::filesystem::path folder)
        : resources_(std::move(folder)),
          userDir_(userDirectory()),
          engine_(resources_, userDir_),
          aiAndUpdates_(resources_, userDir_, [this]() {
              if (window_) PostMessageW(window_, kMsgPushAi, 0, 0);
          }) {
        loadCatalogAndVersion();
    }

    int run(HINSTANCE instance, int show, bool checkControls) {
        if (checkControls) {
            // CI 驗收模式：驗證 21 套詞庫、完整 10 頁設定狀態與內嵌前端單檔資源皆完整就緒
            const auto state = buildFullState();
            const auto html = loadEmbeddedHtml();
            const bool ok = state.GetNamedArray(L"domains_catalog").Size() == 21 &&
                            state.HasKey(L"preferences") &&
                            state.HasKey(L"english_terms") &&
                            state.HasKey(L"ai") &&
                            html.size() > 10000;
            return ok ? 0 : 2;
        }

        const wchar_t className[] = L"EasySmartInputSettingsWindow";
        WNDCLASSEXW wc{sizeof(wc)};
        wc.hInstance = instance;
        wc.lpfnWndProc = procedure;
        wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        wc.hIcon = static_cast<HICON>(LoadImageW(instance, MAKEINTRESOURCEW(IDI_PROFILE_ICON),
                                                 IMAGE_ICON, 0, 0, LR_DEFAULTSIZE));
        wc.hIconSm = static_cast<HICON>(LoadImageW(instance, MAKEINTRESOURCEW(IDI_PROFILE_ICON),
                                                   IMAGE_ICON, 16, 16, 0));
        wc.hbrBackground = reinterpret_cast<HBRUSH>(GetStockObject(BLACK_BRUSH));
        wc.lpszClassName = className;
        if (!RegisterClassExW(&wc)) return 1;

        const UINT dpi = GetDpiForSystem();
        RECT rect{0, 0, MulDiv(1020, static_cast<int>(dpi ? dpi : 96), 96),
                  MulDiv(700, static_cast<int>(dpi ? dpi : 96), 96)};
        const DWORD style = WS_OVERLAPPEDWINDOW;
        AdjustWindowRectExForDpi(&rect, style, FALSE, 0, dpi ? dpi : 96);

        HWND window = CreateWindowExW(
            0, className, L"EasySmartInput 設定", style,
            CW_USEDEFAULT, CW_USEDEFAULT, rect.right - rect.left, rect.bottom - rect.top,
            nullptr, nullptr, instance, this);
        if (!window) return 1;
        ShowWindow(window, show);
        UpdateWindow(window);

        MSG msg{};
        while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        return static_cast<int>(msg.wParam);
    }
};

} // namespace

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, PWSTR arguments, int show) try {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    winrt::init_apartment(winrt::apartment_type::single_threaded);
    std::wstring path(32768, L'\0');
    const auto length = GetModuleFileNameW(nullptr, path.data(), static_cast<DWORD>(path.size()));
    if (!length || length == path.size()) return 1;
    path.resize(length);
    SettingsApp app(std::filesystem::path(path).parent_path() / L"resources");
    return app.run(instance, show, std::wstring_view(arguments) == L"--check-controls");
} catch (...) {
    MessageBoxW(nullptr, L"無法載入 EasySmartInput 詞庫或個人資料。", L"EasySmartInput 設定", MB_ICONERROR);
    return 1;
}
