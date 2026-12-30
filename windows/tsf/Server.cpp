#include "Service.h"
#include "../resources/Resource.h"
#include <atomic>
#include <string>

namespace esi {
static HMODULE module = nullptr;
static std::atomic<long> locks{0};

HMODULE moduleHandle() noexcept {
    return module;
}

std::filesystem::path modulePath() {
    std::wstring path(32768, L'\0');
    const auto length = GetModuleFileNameW(module, path.data(), static_cast<DWORD>(path.size()));
    if (!length || length == path.size()) throw std::runtime_error("Invalid module path");
    path.resize(length);
    return path;
}

std::filesystem::path installRootDirectory() {
    const auto dir = modulePath().parent_path();
    std::error_code ec;
    if (std::filesystem::is_regular_file(dir / L"EasySmartInputHost.exe", ec) ||
        std::filesystem::is_directory(dir / L"resources", ec)) {
        return dir;
    }
    const auto parent = dir.parent_path();
    if (!parent.empty() &&
        (std::filesystem::is_regular_file(parent / L"EasySmartInputHost.exe", ec) ||
         std::filesystem::is_directory(parent / L"resources", ec))) {
        return parent;
    }
    return dir;
}

class Factory final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>, IClassFactory> {
public:
    HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown* outer, REFIID iid, void** result) noexcept override {
        if (!result) return E_POINTER;
        *result = nullptr;
        return outer ? CLASS_E_NOAGGREGATION : createService(iid, result);
    }
    HRESULT STDMETHODCALLTYPE LockServer(BOOL lock) noexcept override {
        locks += lock ? 1 : -1;
        return S_OK;
    }
};

static HRESULT registerService(bool install) {
    ComPtr<ITfInputProcessorProfiles> profiles;
    ComPtr<ITfCategoryMgr> categories;
    HRESULT hr = CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr, CLSCTX_INPROC_SERVER,
                                  IID_PPV_ARGS(&profiles));
    if (FAILED(hr)) return hr;
    hr = CoCreateInstance(CLSID_TF_CategoryMgr, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&categories));
    if (FAILED(hr)) return hr;
    const GUID supportCategories[] = {
        GUID_TFCAT_TIP_KEYBOARD,
        GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
        GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
        GUID_TFCAT_TIPCAP_SECUREMODE,
        GUID_TFCAT_TIPCAP_COMLESS,
        GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
        GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
        GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    };
    wchar_t guid[39]{};
    StringFromGUID2(serviceId, guid, 39);
    const std::wstring key = std::wstring(L"Software\\Classes\\CLSID\\") + guid;
    if (!install) {
        HRESULT categoryFailure = S_OK;
        for (size_t i = ARRAYSIZE(supportCategories); i-- > 0;) {
            const HRESULT catHr = categories->UnregisterCategory(serviceId, supportCategories[i], serviceId);
            if (SUCCEEDED(categoryFailure) && FAILED(catHr)) categoryFailure = catHr;
        }
        const HRESULT profile = profiles->Unregister(serviceId);
        const auto removed = RegDeleteTreeW(HKEY_LOCAL_MACHINE, key.c_str());
        if (removed != ERROR_SUCCESS && removed != ERROR_FILE_NOT_FOUND) return HRESULT_FROM_WIN32(removed);
        return FAILED(profile) ? profile : categoryFailure;
    }
    const auto file = modulePath().wstring();
    const auto server = key + L"\\InprocServer32";
    constexpr wchar_t apartment[] = L"Apartment";
    constexpr wchar_t name[] = L"EasySmartInput";
    auto status = RegSetKeyValueW(HKEY_LOCAL_MACHINE, server.c_str(), nullptr, REG_SZ,
        file.c_str(), static_cast<DWORD>((file.size() + 1) * sizeof(wchar_t)));
    if (status != ERROR_SUCCESS) return HRESULT_FROM_WIN32(status);
    status = RegSetKeyValueW(HKEY_LOCAL_MACHINE, server.c_str(), L"ThreadingModel", REG_SZ,
                             apartment, sizeof(apartment));
    hr = HRESULT_FROM_WIN32(status);
    if (SUCCEEDED(hr)) hr = profiles->Register(serviceId);
    // 依微軟 SampleIME 規範傳入負數資源 ID（-IDI_PROFILE_ICON），明確指向品牌多解析度 Logo
    const ULONG iconIndex = static_cast<ULONG>(static_cast<INT>(-IDI_PROFILE_ICON));
    if (SUCCEEDED(hr)) hr = profiles->AddLanguageProfile(serviceId, language, profileId,
        name, ARRAYSIZE(name) - 1, file.c_str(), static_cast<ULONG>(file.size()), iconIndex);
    for (const GUID& category : supportCategories) {
        if (FAILED(hr)) break;
        hr = categories->RegisterCategory(serviceId, category, serviceId);
    }
    if (SUCCEEDED(hr)) hr = profiles->EnableLanguageProfile(serviceId, language, profileId, TRUE);
    if (FAILED(hr)) registerService(false);
    return hr;
}
}

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) esi::module = instance;
    return TRUE;
}

STDAPI DllGetClassObject(REFCLSID clsid, REFIID iid, void** result) {
    if (!result) return E_POINTER;
    *result = nullptr;
    if (clsid != esi::serviceId) return CLASS_E_CLASSNOTAVAILABLE;
    Microsoft::WRL::Module<Microsoft::WRL::InProc>::GetModule();
    auto factory = Microsoft::WRL::Make<esi::Factory>();
    return factory ? factory->QueryInterface(iid, result) : E_OUTOFMEMORY;
}

STDAPI DllCanUnloadNow() {
    return !esi::locks && Microsoft::WRL::Module<Microsoft::WRL::InProc>::GetModule().GetObjectCount() == 0
        ? S_OK : S_FALSE;
}

STDAPI DllRegisterServer() {
    try { return esi::registerService(true); } catch (...) { return E_FAIL; }
}

STDAPI DllUnregisterServer() {
    try { return esi::registerService(false); } catch (...) { return E_FAIL; }
}
