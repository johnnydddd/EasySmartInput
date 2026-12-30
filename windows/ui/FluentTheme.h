#pragma once
#include "../tsf/Service.h"
#include <d2d1_1.h>
#include <dwrite.h>
#include <dwmapi.h>
#include <cstdint>
#include <string>

namespace esi::ui {

// Windows 11 Fluent 2 深／淺色色票
struct FluentPalette {
    bool dark = false;
    D2D1_COLOR_F surface{};
    D2D1_COLOR_F border{};
    D2D1_COLOR_F textPrimary{};
    D2D1_COLOR_F textSecondary{};
    D2D1_COLOR_F hoverBg{};
    D2D1_COLOR_F selectedBg{};
    D2D1_COLOR_F accent{};
    D2D1_COLOR_F badgeBg{};
    D2D1_COLOR_F badgeText{};
    D2D1_COLOR_F divider{};
    D2D1_COLOR_F starActive{};
    D2D1_COLOR_F starInactive{};
    D2D1_COLOR_F statusGreen{};
    D2D1_COLOR_F statusOrange{};
    D2D1_COLOR_F errorText{};
};

// 全域共享的 Direct2D / DirectWrite 工廠（隨 DLL 生命週期建立一次）
class RenderResources {
    ComPtr<ID2D1Factory1> d2d_;
    ComPtr<IDWriteFactory> dwrite_;

    RenderResources() noexcept;

public:
    static RenderResources& instance() noexcept;
    ID2D1Factory1* d2d() const noexcept { return d2d_.Get(); }
    IDWriteFactory* dwrite() const noexcept { return dwrite_.Get(); }
    bool ready() const noexcept { return d2d_ && dwrite_; }

    ComPtr<IDWriteTextFormat> createTextFormat(
        float fontSizeDip,
        DWRITE_FONT_WEIGHT weight = DWRITE_FONT_WEIGHT_NORMAL,
        bool monospace = false,
        DWRITE_TEXT_ALIGNMENT hAlign = DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_PARAGRAPH_ALIGNMENT vAlign = DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        bool wrap = false) const noexcept;

    float measureTextWidth(const std::wstring& text, IDWriteTextFormat* format, float maxWidth = 1000.0f) const noexcept;

    // 統一以 IDWriteTextLayout + DrawTextLayout 繪製文字，徹底避開 Win32 DrawText 巨集衝突
    void drawText(ID2D1RenderTarget* target, const std::wstring& text,
                  IDWriteTextFormat* format, const D2D1_RECT_F& rect,
                  ID2D1Brush* brush,
                  D2D1_DRAW_TEXT_OPTIONS options = D2D1_DRAW_TEXT_OPTIONS_CLIP) const noexcept;
};

// 讀取系統是否啟用深色模式與系統強調色，回傳對應 Fluent 2 色票
bool isSystemDarkMode() noexcept;
FluentPalette currentPalette() noexcept;

// 套用 Windows 11 圓角、陰影、深淺色標題屬性與 Acrylic 壓克力毛玻璃背景
void applyFluentWindowChrome(HWND window, bool dark, bool smallCorner = false) noexcept;

// 取得目標螢幕精確 DPI（支援多螢幕混縮放 100% / 125% / 150% / 200%）
UINT dpiForMonitorRect(const RECT& rect, HWND fallbackHost = nullptr) noexcept;

// 智慧游標定位：依序嘗試 TSF GetTextExt → GetGUIThreadInfo rcCaret → 上次合法座標 → 宿主底部安全區
bool resolveAnchorRect(ITfContext* context, ITfRange* caret, TfEditCookie cookie,
                       RECT& outAnchor, HWND& outHost, RECT& lastKnownAnchor) noexcept;

// 計算浮動視窗最佳位置（自動避開螢幕邊界，下方不足時翻轉至游標上方）
RECT placePopupNearAnchor(const RECT& anchor, int widthPx, int heightPx,
                          int gapPx, bool preferAbove = false) noexcept;

} // namespace esi::ui
