#pragma once

#include "InputGate.h"
#include <windows.h>
#include <msctf.h>
#include <inputscope.h>
#include <wrl/client.h>

namespace esi {

inline Field classifyScopes(const InputScope* scopes, UINT count) noexcept {
    if (!scopes || !count) return Field::Unknown;
    bool supported = true;
    for (UINT i = 0; i < count; ++i) {
        switch (scopes[i]) {
            case IS_PASSWORD:
            case IS_PRIVATE:
                return Field::Password;
            case IS_DEFAULT:
            case IS_SEARCH:
            case IS_CHAT:
            case IS_EMAIL_SMTPEMAILADDRESS:
            case IS_URL:
                break;
            default:
                supported = false;
        }
    }
    return supported ? Field::Editable : Field::Unknown;
}

// Call inside a TSF read session for the current selection. Missing scope
// information must not be interpreted as permission to collect input.
inline Field inspectField(ITfContext* context, ITfRange* range, TfEditCookie cookie) noexcept {
    if (!context || !range) return Field::Unknown;
    TF_STATUS status{};
    if (FAILED(context->GetStatus(&status))) return Field::Unknown;
    if (status.dwDynamicFlags & TS_SD_READONLY) return Field::ReadOnly;

    Microsoft::WRL::ComPtr<ITfReadOnlyProperty> property;
    if (FAILED(context->GetAppProperty(GUID_PROP_INPUTSCOPE, &property)) || !property)
        return Field::Unknown;
    VARIANT value{};
    Microsoft::WRL::ComPtr<ITfInputScope> scope;
    if (property->GetValue(cookie, range, &value) == S_OK &&
        value.vt == VT_UNKNOWN && value.punkVal) {
        value.punkVal->QueryInterface(IID_PPV_ARGS(&scope));
    }
    VariantClear(&value);
    if (!scope) return Field::Unknown;
    InputScope* scopes = nullptr;
    UINT count = 0;
    const HRESULT result = scope->GetInputScopes(&scopes, &count);
    const Field field = SUCCEEDED(result) ? classifyScopes(scopes, count) : Field::Unknown;
    CoTaskMemFree(scopes);
    return field;
}

} // namespace esi
