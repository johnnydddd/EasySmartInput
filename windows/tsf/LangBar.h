#pragma once
#include "Service.h"
#include <ctfutb.h>
#include <functional>

namespace esi {

// Windows 工作列語言列中／英狀態按鈕。
// 單擊左鍵切換中英混打與全英文模式，右鍵開啟快速設定與標點選單。
class LangBarButton final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>,
    Microsoft::WRL::ChainInterfaces<ITfLangBarItemButton, ITfLangBarItem>,
    ITfSource> {
    ComPtr<ITfLangBarItemSink> sink_;
    DWORD status_ = 0;
    bool englishMode_ = false;
    std::function<void()> onToggleMode_;
    std::function<void()> onOpenSettings_;

public:
    LangBarButton(std::function<void()> onToggleMode, std::function<void()> onOpenSettings);

    void setEnglishMode(bool english) noexcept;

    // ITfLangBarItem
    HRESULT STDMETHODCALLTYPE GetInfo(TF_LANGBARITEMINFO* info) noexcept override;
    HRESULT STDMETHODCALLTYPE GetStatus(DWORD* status) noexcept override;
    HRESULT STDMETHODCALLTYPE Show(BOOL show) noexcept override;
    HRESULT STDMETHODCALLTYPE GetTooltipString(BSTR* tooltip) noexcept override;

    // ITfLangBarItemButton
    HRESULT STDMETHODCALLTYPE OnClick(TfLBIClick click, POINT pt, const RECT* area) noexcept override;
    HRESULT STDMETHODCALLTYPE InitMenu(ITfMenu* menu) noexcept override;
    HRESULT STDMETHODCALLTYPE OnMenuSelect(UINT id) noexcept override;
    HRESULT STDMETHODCALLTYPE GetIcon(HICON* icon) noexcept override;
    HRESULT STDMETHODCALLTYPE GetText(BSTR* text) noexcept override;

    // ITfSource
    HRESULT STDMETHODCALLTYPE AdviseSink(REFIID iid, IUnknown* unknown, DWORD* cookie) noexcept override;
    HRESULT STDMETHODCALLTYPE UnadviseSink(DWORD cookie) noexcept override;
};

} // namespace esi
