#include "LangBar.h"
#include "../resources/Resource.h"
#include <olectl.h>
#include <utility>

namespace esi {
namespace {
constexpr DWORD kLangBarSinkCookie = 1;
constexpr UINT kMenuToggleMode = 1;
constexpr UINT kMenuOpenSettings = 2;
} // namespace

LangBarButton::LangBarButton(std::function<void()> onToggleMode, std::function<void()> onOpenSettings)
    : onToggleMode_(std::move(onToggleMode)), onOpenSettings_(std::move(onOpenSettings)) {}

void LangBarButton::setEnglishMode(bool english) noexcept {
    if (englishMode_ == english) return;
    englishMode_ = english;
    if (sink_) {
        sink_->OnUpdate(TF_LBI_ICON | TF_LBI_TEXT | TF_LBI_TOOLTIP);
    }
}

HRESULT STDMETHODCALLTYPE LangBarButton::GetInfo(TF_LANGBARITEMINFO* info) noexcept {
    if (!info) return E_POINTER;
    info->clsidService = serviceId;
    info->guidItem = langBarInputModeGuid;
    info->dwStyle = TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY;
    info->ulSort = 0;
    wcscpy_s(info->szDescription, L"EasySmartInput 中英模式");
    return S_OK;
}

HRESULT STDMETHODCALLTYPE LangBarButton::GetStatus(DWORD* status) noexcept {
    if (!status) return E_POINTER;
    *status = status_;
    return S_OK;
}

HRESULT STDMETHODCALLTYPE LangBarButton::Show(BOOL show) noexcept {
    const DWORD updated = show ? (status_ & ~TF_LBI_STATUS_HIDDEN) : (status_ | TF_LBI_STATUS_HIDDEN);
    if (updated != status_) {
        status_ = updated;
        if (sink_) sink_->OnUpdate(TF_LBI_STATUS | TF_LBI_ICON);
    }
    return S_OK;
}

HRESULT STDMETHODCALLTYPE LangBarButton::GetTooltipString(BSTR* tooltip) noexcept {
    if (!tooltip) return E_POINTER;
    *tooltip = SysAllocString(englishMode_
        ? L"EasySmartInput：全英文模式（按 Shift 切換中英混打）"
        : L"EasySmartInput：中英混打模式（按 Shift 切換全英文）");
    return *tooltip ? S_OK : E_OUTOFMEMORY;
}

HRESULT STDMETHODCALLTYPE LangBarButton::OnClick(TfLBIClick click, POINT pt, const RECT*) noexcept {
    try {
        if (click == TF_LBI_CLK_LEFT) {
            if (onToggleMode_) onToggleMode_();
            return S_OK;
        }
        if (click == TF_LBI_CLK_RIGHT) {
            HMENU popup = CreatePopupMenu();
            if (!popup) return E_OUTOFMEMORY;
            AppendMenuW(popup, MF_STRING, kMenuToggleMode,
                englishMode_ ? L"切換至中英混打模式" : L"切換至全英文模式");
            AppendMenuW(popup, MF_SEPARATOR, 0, nullptr);
            AppendMenuW(popup, MF_STRING, kMenuOpenSettings, L"開啟 EasySmartInput 設定…");
            const UINT choice = static_cast<UINT>(TrackPopupMenuEx(
                popup, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y,
                GetForegroundWindow(), nullptr));
            DestroyMenu(popup);
            if (choice == kMenuToggleMode && onToggleMode_) onToggleMode_();
            else if (choice == kMenuOpenSettings && onOpenSettings_) onOpenSettings_();
        }
        return S_OK;
    } catch (...) {
        return E_FAIL;
    }
}

HRESULT STDMETHODCALLTYPE LangBarButton::InitMenu(ITfMenu* menu) noexcept {
    if (!menu) return E_POINTER;
    constexpr wchar_t toggleText[] = L"切換中英模式";
    constexpr wchar_t settingsText[] = L"開啟 EasySmartInput 設定…";
    menu->AddMenuItem(kMenuToggleMode, 0, nullptr, nullptr, toggleText, ARRAYSIZE(toggleText) - 1, nullptr);
    menu->AddMenuItem(0, TF_LBMENUF_SEPARATOR, nullptr, nullptr, nullptr, 0, nullptr);
    menu->AddMenuItem(kMenuOpenSettings, 0, nullptr, nullptr, settingsText, ARRAYSIZE(settingsText) - 1, nullptr);
    return S_OK;
}

HRESULT STDMETHODCALLTYPE LangBarButton::OnMenuSelect(UINT id) noexcept {
    try {
        if (id == kMenuToggleMode && onToggleMode_) onToggleMode_();
        else if (id == kMenuOpenSettings && onOpenSettings_) onOpenSettings_();
        return S_OK;
    } catch (...) {
        return E_FAIL;
    }
}

HRESULT STDMETHODCALLTYPE LangBarButton::GetIcon(HICON* icon) noexcept {
    if (!icon) return E_POINTER;
    const WORD resourceId = englishMode_ ? IDI_MODE_EN : IDI_MODE_ZH;
    *icon = static_cast<HICON>(LoadImageW(
        moduleHandle(), MAKEINTRESOURCEW(resourceId), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE));
    return *icon ? S_OK : HRESULT_FROM_WIN32(GetLastError());
}

HRESULT STDMETHODCALLTYPE LangBarButton::GetText(BSTR* text) noexcept {
    if (!text) return E_POINTER;
    *text = SysAllocString(englishMode_ ? L"英" : L"中");
    return *text ? S_OK : E_OUTOFMEMORY;
}

HRESULT STDMETHODCALLTYPE LangBarButton::AdviseSink(REFIID iid, IUnknown* unknown, DWORD* cookie) noexcept {
    if (!unknown || !cookie) return E_POINTER;
    if (!IsEqualIID(iid, IID_ITfLangBarItemSink)) return CONNECT_E_CANNOTCONNECT;
    if (sink_) return CONNECT_E_ADVISELIMIT;
    if (FAILED(unknown->QueryInterface(IID_PPV_ARGS(&sink_)))) return E_NOINTERFACE;
    *cookie = kLangBarSinkCookie;
    return S_OK;
}

HRESULT STDMETHODCALLTYPE LangBarButton::UnadviseSink(DWORD cookie) noexcept {
    if (cookie != kLangBarSinkCookie || !sink_) return CONNECT_E_NOCONNECTION;
    sink_.Reset();
    return S_OK;
}

} // namespace esi
