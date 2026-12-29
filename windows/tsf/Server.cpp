#include "Service.h"
#include <atomic>
#include <string>

namespace esi {
static HMODULE module;
static std::atomic<long> locks{0};

std::filesystem::path modulePath() {
    std::wstring path(32768, L'\0');
    const auto length = GetModuleFileNameW(module, path.data(), static_cast<DWORD>(path.size()));
    if (!length || length == path.size()) throw std::runtime_error("Invalid module path");
    path.resize(length);
    return path;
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
    wchar_t guid[39]{};
    StringFromGUID2(serviceId, guid, 39);
    const std::wstring key = std::wstring(L"Software\\Classes\\CLSID\\") + guid;
    if (!install) {
        const HRESULT category = categories->UnregisterCategory(serviceId, GUID_TFCAT_TIP_KEYBOARD, serviceId);
        const HRESULT profile = profiles->Unregister(serviceId);
        const auto removed = RegDeleteTreeW(HKEY_LOCAL_MACHINE, key.c_str());
        if (removed != ERROR_SUCCESS && removed != ERROR_FILE_NOT_FOUND) return HRESULT_FROM_WIN32(removed);
        return FAILED(profile) ? profile : category;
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
    if (SUCCEEDED(hr)) hr = profiles->AddLanguageProfile(serviceId, language, profileId,
        name, ARRAYSIZE(name) - 1, file.c_str(), static_cast<ULONG>(file.size()), 0);
    if (SUCCEEDED(hr)) hr = categories->RegisterCategory(serviceId, GUID_TFCAT_TIP_KEYBOARD, serviceId);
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
