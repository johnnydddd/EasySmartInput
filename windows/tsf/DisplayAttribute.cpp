#include "DisplayAttribute.h"
#include <algorithm>
#include <array>

namespace esi {
namespace {

struct AttributeSpec {
    GUID guid;
    const wchar_t* description;
    TF_DISPLAYATTRIBUTE defaultAttr;
};

constexpr TF_DA_COLOR colorNone() {
    TF_DA_COLOR c{};
    c.type = TF_CT_NONE;
    return c;
}

constexpr TF_DA_COLOR colorSys(int index) {
    TF_DA_COLOR c{};
    c.type = TF_CT_SYSCOLOR;
    c.nIndex = index;
    return c;
}

const std::array<AttributeSpec, 3>& specs() {
    static const std::array<AttributeSpec, 3> table = {{
        // 1. 一般未確認組字：細虛線底線
        {
            attrInputGuid,
            L"EasySmartInput 未確認組字",
            {
                colorNone(),
                colorNone(),
                TF_LS_DOT,
                FALSE,
                colorNone(),
                TF_ATTR_INPUT,
            },
        },
        // 2. 句中選取改字焦點：粗實線強調色底線
        {
            attrTargetGuid,
            L"EasySmartInput 句中選字焦點",
            {
                colorNone(),
                colorNone(),
                TF_LS_SOLID,
                TRUE,
                colorSys(COLOR_HOTLIGHT),
                TF_ATTR_TARGET_CONVERTED,
            },
        },
        // 3. 已轉換未送出組字：細實線底線
        {
            attrConvertedGuid,
            L"EasySmartInput 已轉換組字",
            {
                colorNone(),
                colorNone(),
                TF_LS_SOLID,
                FALSE,
                colorNone(),
                TF_ATTR_CONVERTED,
            },
        },
    }};
    return table;
}

class DisplayAttributeInfo final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>,
    ITfDisplayAttributeInfo> {
    AttributeSpec spec_;
    TF_DISPLAYATTRIBUTE current_;

public:
    explicit DisplayAttributeInfo(const AttributeSpec& spec)
        : spec_(spec), current_(spec.defaultAttr) {}

    HRESULT STDMETHODCALLTYPE GetGUID(GUID* guid) noexcept override {
        if (!guid) return E_POINTER;
        *guid = spec_.guid;
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE GetDescription(BSTR* description) noexcept override {
        if (!description) return E_POINTER;
        *description = SysAllocString(spec_.description);
        return *description ? S_OK : E_OUTOFMEMORY;
    }

    HRESULT STDMETHODCALLTYPE GetAttributeInfo(TF_DISPLAYATTRIBUTE* attr) noexcept override {
        if (!attr) return E_POINTER;
        *attr = current_;
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE SetAttributeInfo(const TF_DISPLAYATTRIBUTE* attr) noexcept override {
        if (!attr) return E_POINTER;
        current_ = *attr;
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE Reset() noexcept override {
        current_ = spec_.defaultAttr;
        return S_OK;
    }
};

class DisplayAttributeEnum final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>,
    IEnumTfDisplayAttributeInfo> {
    size_t index_ = 0;

public:
    explicit DisplayAttributeEnum(size_t start = 0) : index_(start) {}

    HRESULT STDMETHODCALLTYPE Clone(IEnumTfDisplayAttributeInfo** result) noexcept override {
        if (!result) return E_POINTER;
        auto copy = Microsoft::WRL::Make<DisplayAttributeEnum>(index_);
        return copy ? copy.CopyTo(result) : E_OUTOFMEMORY;
    }

    HRESULT STDMETHODCALLTYPE Next(ULONG count, ITfDisplayAttributeInfo** out, ULONG* fetched) noexcept override {
        if (count > 0 && !out) return E_POINTER;
        const auto& all = specs();
        ULONG written = 0;
        while (written < count && index_ < all.size()) {
            auto item = Microsoft::WRL::Make<DisplayAttributeInfo>(all[index_]);
            if (!item) {
                for (ULONG i = 0; i < written; ++i) out[i]->Release();
                if (fetched) *fetched = 0;
                return E_OUTOFMEMORY;
            }
            out[written++] = item.Detach();
            ++index_;
        }
        if (fetched) *fetched = written;
        return written == count ? S_OK : S_FALSE;
    }

    HRESULT STDMETHODCALLTYPE Reset() noexcept override {
        index_ = 0;
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE Skip(ULONG count) noexcept override {
        const auto total = specs().size();
        const auto remaining = total > index_ ? total - index_ : 0;
        const auto step = std::min<size_t>(count, remaining);
        index_ += step;
        return step == count ? S_OK : S_FALSE;
    }
};

} // namespace

HRESULT createDisplayAttributeInfo(REFGUID guid, ITfDisplayAttributeInfo** info) noexcept {
    if (!info) return E_POINTER;
    *info = nullptr;
    for (const auto& spec : specs()) {
        if (IsEqualGUID(spec.guid, guid)) {
            auto instance = Microsoft::WRL::Make<DisplayAttributeInfo>(spec);
            return instance ? instance.CopyTo(info) : E_OUTOFMEMORY;
        }
    }
    return E_INVALIDARG;
}

HRESULT createDisplayAttributeEnum(IEnumTfDisplayAttributeInfo** enumerator) noexcept {
    if (!enumerator) return E_POINTER;
    *enumerator = nullptr;
    auto instance = Microsoft::WRL::Make<DisplayAttributeEnum>();
    return instance ? instance.CopyTo(enumerator) : E_OUTOFMEMORY;
}

} // namespace esi
