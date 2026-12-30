#include "../tsf/Service.h"
#include <msi.h>
#include <msiquery.h>
#include <string>

namespace {
void logResult(MSIHANDLE install, const wchar_t* action, HRESULT result) noexcept {
    const auto message = MsiCreateRecord(2);
    if (!message) return;
    MsiRecordSetStringW(message, 0, L"EasySmartInput: [1] (HRESULT [2]).");
    MsiRecordSetStringW(message, 1, action);
    wchar_t code[11]{};
    swprintf_s(code, L"0x%08lX", static_cast<unsigned long>(result));
    MsiRecordSetStringW(message, 2, code);
    MsiProcessMessage(install, INSTALLMESSAGE_INFO, message);
    MsiCloseHandle(message);
}

UINT profile(MSIHANDLE install, bool add) noexcept {
    using namespace esi;
    const auto initialized = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    if (FAILED(initialized) && initialized != RPC_E_CHANGED_MODE) return ERROR_INSTALL_FAILURE;
    struct Apartment {
        bool acquired;
        ~Apartment() { if (acquired) CoUninitialize(); }
    } apartment{SUCCEEDED(initialized)};

    try {
        ComPtr<ITfInputProcessorProfileMgr> profiles;
        ComPtr<ITfCategoryMgr> categories;
        auto result = CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr, CLSCTX_INPROC_SERVER,
                                        IID_PPV_ARGS(&profiles));
        if (SUCCEEDED(result))
            result = CoCreateInstance(CLSID_TF_CategoryMgr, nullptr, CLSCTX_INPROC_SERVER,
                                      IID_PPV_ARGS(&categories));
        if (SUCCEEDED(result) && add) {
            wchar_t icon[32768]{};
            DWORD length = ARRAYSIZE(icon);
            const auto property = MsiGetPropertyW(install, L"CustomActionData", icon, &length);
            if (property != ERROR_SUCCESS || !length) result = E_INVALIDARG;
            constexpr wchar_t name[] = L"EasySmartInput";
            if (SUCCEEDED(result))
                result = profiles->RegisterProfile(serviceId, language, profileId, name,
                    ARRAYSIZE(name) - 1, icon, length, 0, nullptr, 0, TRUE, 0);
            if (SUCCEEDED(result))
                result = categories->RegisterCategory(serviceId, GUID_TFCAT_TIP_KEYBOARD, serviceId);
        } else if (SUCCEEDED(result)) {
            // Always attempt both operations. A partially completed install can
            // leave only one registration for the rollback action to remove.
            const auto category = categories->UnregisterCategory(serviceId, GUID_TFCAT_TIP_KEYBOARD, serviceId);
            result = profiles->UnregisterProfile(serviceId, language, profileId, 0);
            if (SUCCEEDED(result) && FAILED(category)) result = category;
        }
        logResult(install, add ? L"Register TSF profile" : L"Remove TSF profile", result);
        return SUCCEEDED(result) ? ERROR_SUCCESS : ERROR_INSTALL_FAILURE;
    } catch (...) {
        return ERROR_INSTALL_FAILURE;
    }
}
}

extern "C" __declspec(dllexport) UINT __stdcall RegisterTip(MSIHANDLE install) noexcept {
    return profile(install, true);
}

extern "C" __declspec(dllexport) UINT __stdcall RemoveTip(MSIHANDLE install) noexcept {
    return profile(install, false);
}
