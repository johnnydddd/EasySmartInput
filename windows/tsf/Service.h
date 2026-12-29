#pragma once
#include <windows.h>
#include <msctf.h>
#include <wrl.h>
#include <filesystem>

namespace esi {
using Microsoft::WRL::ComPtr;
inline constexpr CLSID serviceId = {0x27591aca,0x8ff0,0x45f5,{0x96,0x33,0x26,0xe9,0x91,0x0b,0xaf,0x83}};
inline constexpr GUID profileId = {0xaeb6ad0c,0x65d3,0x4313,{0xb8,0xa4,0x4b,0x8f,0xc7,0x64,0x28,0x0e}};
inline constexpr LANGID language = 0x0404;
std::filesystem::path modulePath();
HRESULT createService(REFIID iid, void** result) noexcept;
}
