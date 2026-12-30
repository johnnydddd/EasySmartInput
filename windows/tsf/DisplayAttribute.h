#pragma once
#include "Service.h"

namespace esi {

// 建立對應組字顯示屬性的 ITfDisplayAttributeInfo 實例。
HRESULT createDisplayAttributeInfo(REFGUID guid, ITfDisplayAttributeInfo** info) noexcept;

// 建立列舉本服務全部 3 組顯示屬性的列舉器。
HRESULT createDisplayAttributeEnum(IEnumTfDisplayAttributeInfo** enumerator) noexcept;

} // namespace esi
