#include "../tsf/Service.h"
#include <aclapi.h>
#include <msi.h>
#include <msiquery.h>
#include <sddl.h>
#include <tlhelp32.h>
#include <filesystem>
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

// 授予 AppContainer（Win11 新版記事本、UWP、Edge 沙盒）對安裝目錄下 DLL 的讀取與執行權限，
// 確保沙盒程序載入 Thin TSF DLL 不會因存取拒絕而失敗。
void grantAppContainerReadExecute(MSIHANDLE install, const std::filesystem::path& folder) noexcept {
    constexpr const wchar_t* kSids[] = {
        L"S-1-15-2-1", // ALL APPLICATION PACKAGES
        L"S-1-15-2-2", // ALL RESTRICTED APPLICATION PACKAGES
    };
    PACL existingDacl = nullptr;
    PSECURITY_DESCRIPTOR sd = nullptr;
    std::wstring pathStr = folder.wstring();
    if (GetNamedSecurityInfoW(pathStr.c_str(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION,
                              nullptr, nullptr, &existingDacl, nullptr, &sd) != ERROR_SUCCESS) {
        return;
    }
    struct SdGuard { PSECURITY_DESCRIPTOR p; ~SdGuard() { if (p) LocalFree(p); } } sdGuard{sd};

    EXPLICIT_ACCESSW entries[2]{};
    PSID sids[2]{};
    ULONG count = 0;
    for (size_t i = 0; i < 2; ++i) {
        if (!ConvertStringSidToSidW(kSids[i], &sids[i])) continue;
        entries[count].grfAccessPermissions = GENERIC_READ | GENERIC_EXECUTE;
        entries[count].grfAccessMode = GRANT_ACCESS;
        entries[count].grfInheritance = SUB_CONTAINERS_AND_OBJECTS_INHERIT;
        entries[count].Trustee.TrusteeForm = TRUSTEE_IS_SID;
        entries[count].Trustee.TrusteeType = TRUSTEE_IS_WELL_KNOWN_GROUP;
        entries[count].Trustee.ptstrName = static_cast<LPWSTR>(sids[i]);
        ++count;
    }
    PACL newDacl = nullptr;
    DWORD status = ERROR_SUCCESS;
    if (count > 0) {
        status = SetEntriesInAclW(count, entries, existingDacl, &newDacl);
        if (status == ERROR_SUCCESS && newDacl) {
            status = SetNamedSecurityInfoW(pathStr.data(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION,
                                           nullptr, nullptr, newDacl, nullptr);
        }
    }
    if (newDacl) LocalFree(newDacl);
    for (PSID sid : sids) {
        if (sid) LocalFree(sid);
    }
    logResult(install, L"Grant AppContainer read/execute ACL", HRESULT_FROM_WIN32(status));
}

// 升級或移除前結束常駐背景宿主 EasySmartInputHost.exe，避免舊版執行檔鎖定版本目錄。
void stopRunningHostProcesses(MSIHANDLE install) noexcept {
    HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snapshot == INVALID_HANDLE_VALUE) return;
    PROCESSENTRY32W entry{sizeof(entry)};
    int stopped = 0;
    if (Process32FirstW(snapshot, &entry)) {
        do {
            if (_wcsicmp(entry.szExeFile, L"EasySmartInputHost.exe") == 0) {
                HANDLE proc = OpenProcess(PROCESS_TERMINATE | SYNCHRONIZE, FALSE, entry.th32ProcessID);
                if (proc) {
                    if (TerminateProcess(proc, 0)) {
                        WaitForSingleObject(proc, 3000);
                        ++stopped;
                    }
                    CloseHandle(proc);
                }
            }
        } while (Process32NextW(snapshot, &entry));
    }
    CloseHandle(snapshot);
    logResult(install, stopped ? L"Stopped running EasySmartInputHost" : L"No running EasySmartInputHost", S_OK);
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
            if (SUCCEEDED(result)) {
                grantAppContainerReadExecute(install, std::filesystem::path(icon).parent_path());
            }
            constexpr wchar_t name[] = L"EasySmartInput";
            // 圖示索引 0 指向嵌入 DLL 的品牌多解析度 Logo，取代系統預設的「繁體」文字
            if (SUCCEEDED(result))
                result = profiles->RegisterProfile(serviceId, language, profileId, name,
                    ARRAYSIZE(name) - 1, icon, length, 0, nullptr, 0, TRUE, 0);
            if (SUCCEEDED(result))
                result = categories->RegisterCategory(serviceId, GUID_TFCAT_TIP_KEYBOARD, serviceId);
            if (SUCCEEDED(result))
                result = categories->RegisterCategory(serviceId, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER, serviceId);
        } else if (SUCCEEDED(result)) {
            const auto displayAttr = categories->UnregisterCategory(
                serviceId, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER, serviceId);
            const auto category = categories->UnregisterCategory(serviceId, GUID_TFCAT_TIP_KEYBOARD, serviceId);
            result = profiles->UnregisterProfile(serviceId, language, profileId, 0);
            if (SUCCEEDED(result) && FAILED(category)) result = category;
            if (SUCCEEDED(result) && FAILED(displayAttr)) result = displayAttr;
        }
        logResult(install, add ? L"Register TSF profile" : L"Remove TSF profile", result);
        return SUCCEEDED(result) ? ERROR_SUCCESS : ERROR_INSTALL_FAILURE;
    } catch (...) {
        return ERROR_INSTALL_FAILURE;
    }
}

} // namespace

extern "C" __declspec(dllexport) UINT __stdcall RegisterTip(MSIHANDLE install) noexcept {
    return profile(install, true);
}

extern "C" __declspec(dllexport) UINT __stdcall RemoveTip(MSIHANDLE install) noexcept {
    return profile(install, false);
}

extern "C" __declspec(dllexport) UINT __stdcall StopHost(MSIHANDLE install) noexcept {
    stopRunningHostProcesses(install);
    return ERROR_SUCCESS;
}
