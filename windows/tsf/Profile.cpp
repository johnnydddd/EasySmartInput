#include "Profile.h"
#include <windows.h>
#include <shlobj.h>
#include <winrt/base.h>
#include <memory>

namespace esi {
std::filesystem::path userDirectory() {
    PWSTR local = nullptr;
    winrt::check_hresult(SHGetKnownFolderPath(FOLDERID_LocalAppData, 0, nullptr, &local));
    std::unique_ptr<wchar_t, decltype(&CoTaskMemFree)> holder(local, CoTaskMemFree);
    return std::filesystem::path(local) / L"EasySmartInput";
}
}
