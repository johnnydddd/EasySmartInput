#include "Engine.h"
#include <shlobj.h>

namespace esi {
std::filesystem::path userDirectory() {
    PWSTR local = nullptr;
    winrt::check_hresult(SHGetKnownFolderPath(FOLDERID_LocalAppData, 0, nullptr, &local));
    std::unique_ptr<wchar_t, decltype(&CoTaskMemFree)> holder(local, CoTaskMemFree);
    return std::filesystem::path(local) / L"EasySmartInput";
}
}
