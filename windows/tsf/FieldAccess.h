#pragma once

#include "InputGate.h"
#include <windows.h>
#include <msctf.h>
#include <inputscope.h>
#include <wrl/client.h>
#include <cwchar>

namespace esi {

// 依輸入範圍清單分類欄位性質：
// 採「預設可編輯 + 嚴格敏感／純數黑名單」策略。真實 Windows 桌面多數編輯框
// （記事本、Electron、傳統 Edit/RichEdit）不會主動設定 GUID_PROP_INPUTSCOPE，
// 因此無 scope 資訊時視為一般可編輯欄位；明確為密碼、隱私或純數字欄位則安全放行。
inline Field classifyScopes(const InputScope* scopes, UINT count) noexcept {
    if (!scopes || !count) return Field::Editable;
    for (UINT i = 0; i < count; ++i) {
        switch (scopes[i]) {
            case IS_PASSWORD:
            case IS_PRIVATE:
            case IS_NUMERIC_PASSWORD:
                return Field::Password;
            case IS_DIGITS:
            case IS_NUMBER:
            case IS_NUMBER_FULLWIDTH:
            case IS_ONECHAR:
            case IS_TELEPHONE_FULLTELEPHONENUMBER:
            case IS_TELEPHONE_COUNTRYCODE:
            case IS_TELEPHONE_AREACODE:
            case IS_TELEPHONE_LOCALNUMBER:
            case IS_CURRENCY_AMOUNT:
            case IS_DATE_FULLDATE:
            case IS_TIME_FULLTIME:
                return Field::ReadOnly;
            default:
                break;
        }
    }
    return Field::Editable;
}

// 僅傳統 Win32 Edit／RichEdit 類別的樣式低 16 位元 0x0020 才代表 ES_PASSWORD。
// 其他類別（例如 Qt 自繪視窗、Dialog 的 DS_LOCALEDIT、Button 的 BS_LEFTTEXT）
// 皆重用相同位元，不得將非編輯框視窗誤判為密碼欄位。
inline bool isEditControlClassName(const wchar_t* className) noexcept {
    if (!className || !className[0]) return false;
    return _wcsicmp(className, L"Edit") == 0 ||
           _wcsnicmp(className, L"RichEdit", 8) == 0;
}

inline bool isTransitoryContext(ITfContext* context) noexcept {
    if (!context) return false;
    TF_STATUS status{};
    return SUCCEEDED(context->GetStatus(&status)) &&
           ((status.dwStaticFlags & TS_SS_TRANSITORY) != 0);
}

// 須在 TSF 讀取鎖內呼叫。同時核對唯讀旗標、傳統 Win32 Edit/RichEdit 的 ES_PASSWORD 樣式與 InputScope。
// 允許 range 為 nullptr（CUAS 暫時性上下文於組字前可能尚未提供選取範圍）。
inline Field inspectField(ITfContext* context, ITfRange* range, TfEditCookie cookie) noexcept {
    if (!context) return Field::Unknown;
    TF_STATUS status{};
    if (FAILED(context->GetStatus(&status))) return Field::Unknown;
    if (status.dwDynamicFlags & TS_SD_READONLY) return Field::ReadOnly;

    // 雙重保護：針對未設定 TSF InputScope 的傳統 Win32 Edit／RichEdit 密碼框檢查 ES_PASSWORD 樣式
    Microsoft::WRL::ComPtr<ITfContextView> view;
    HWND hostWindow = nullptr;
    if (SUCCEEDED(context->GetActiveView(&view)) && view && SUCCEEDED(view->GetWnd(&hostWindow)) && hostWindow) {
        wchar_t className[64]{};
        if (GetClassNameW(hostWindow, className, ARRAYSIZE(className)) > 0 &&
            isEditControlClassName(className) &&
            (GetWindowLongW(hostWindow, GWL_STYLE) & ES_PASSWORD) != 0) {
            return Field::Password;
        }
    }

    if (!range) return Field::Editable;

    Microsoft::WRL::ComPtr<ITfReadOnlyProperty> property;
    if (FAILED(context->GetAppProperty(GUID_PROP_INPUTSCOPE, &property)) || !property)
        return Field::Editable;

    VARIANT value{};
    Microsoft::WRL::ComPtr<ITfInputScope> scope;
    if (property->GetValue(cookie, range, &value) == S_OK &&
        value.vt == VT_UNKNOWN && value.punkVal) {
        value.punkVal->QueryInterface(IID_PPV_ARGS(&scope));
    }
    VariantClear(&value);
    if (!scope) return Field::Editable;

    InputScope* scopes = nullptr;
    UINT count = 0;
    const HRESULT result = scope->GetInputScopes(&scopes, &count);
    const Field field = SUCCEEDED(result) ? classifyScopes(scopes, count) : Field::Editable;
    CoTaskMemFree(scopes);
    return field;
}

} // namespace esi
