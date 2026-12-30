#pragma once

#include "InputGate.h"
#include <windows.h>
#include <msctf.h>
#include <inputscope.h>
#include <wrl/client.h>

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
            case IS_NUMBER_HALFWIDTH:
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

// 須在 TSF 讀取鎖內呼叫。同時核對唯讀旗標、傳統 Win32 ES_PASSWORD 視窗樣式與 InputScope。
inline Field inspectField(ITfContext* context, ITfRange* range, TfEditCookie cookie) noexcept {
    if (!context || !range) return Field::Unknown;
    TF_STATUS status{};
    if (FAILED(context->GetStatus(&status))) return Field::Unknown;
    if (status.dwDynamicFlags & TS_SD_READONLY) return Field::ReadOnly;

    // 雙重保護：針對未設定 TSF InputScope 的傳統 Win32 密碼框檢查 ES_PASSWORD 樣式
    Microsoft::WRL::ComPtr<ITfContextView> view;
    HWND hostWindow = nullptr;
    if (SUCCEEDED(context->GetActiveView(&view)) && view && SUCCEEDED(view->GetWnd(&hostWindow)) && hostWindow) {
        if ((GetWindowLongW(hostWindow, GWL_STYLE) & ES_PASSWORD) != 0) {
            return Field::Password;
        }
    }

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
