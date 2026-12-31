#include "FluentTheme.h"
#include <algorithm>
#include <cmath>

namespace esi::ui {
namespace {

constexpr D2D1_COLOR_F rgba(uint8_t r, uint8_t g, uint8_t b, float a = 1.0f) noexcept {
    return {r / 255.0f, g / 255.0f, b / 255.0f, a};
}

D2D1_COLOR_F readSystemAccentColor(bool dark) noexcept {
    DWORD abgr = 0;
    DWORD size = sizeof(abgr);
    if (RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\DWM",
                     L"AccentColor", RRF_RT_REG_DWORD, nullptr, &abgr, &size) == ERROR_SUCCESS) {
        const uint8_t r = static_cast<uint8_t>(abgr & 0xFF);
        const uint8_t g = static_cast<uint8_t>((abgr >> 8) & 0xFF);
        const uint8_t b = static_cast<uint8_t>((abgr >> 16) & 0xFF);
        return rgba(r, g, b, 1.0f);
    }
    return dark ? rgba(96, 205, 255) : rgba(0, 103, 192);
}

// 動態載入 shcore.dll 的 GetDpiForMonitor 以避免額外靜態連結依賴
UINT queryMonitorDpi(HMONITOR monitor) noexcept {
    using GetDpiForMonitorFn = HRESULT(WINAPI*)(HMONITOR, int, UINT*, UINT*);
    static const auto fn = []() -> GetDpiForMonitorFn {
        if (HMODULE shcore = LoadLibraryW(L"shcore.dll")) {
            return reinterpret_cast<GetDpiForMonitorFn>(GetProcAddress(shcore, "GetDpiForMonitor"));
        }
        return nullptr;
    }();
    if (fn && monitor) {
        UINT dpiX = 96, dpiY = 96;
        // MDT_EFFECTIVE_DPI = 0
        if (SUCCEEDED(fn(monitor, 0, &dpiX, &dpiY)) && dpiX >= 96) {
            return dpiX;
        }
    }
    return 96;
}

} // namespace

RenderResources::RenderResources() noexcept {
    D2D1_FACTORY_OPTIONS options{};
    (void)D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, __uuidof(ID2D1Factory1),
                            &options, reinterpret_cast<void**>(d2d_.GetAddressOf()));
    (void)DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory),
                              reinterpret_cast<IUnknown**>(dwrite_.GetAddressOf()));
}

RenderResources& RenderResources::instance() noexcept {
    static RenderResources singleton;
    return singleton;
}

ComPtr<IDWriteTextFormat> RenderResources::createTextFormat(
    float fontSizeDip,
    DWRITE_FONT_WEIGHT weight,
    bool monospace,
    DWRITE_TEXT_ALIGNMENT hAlign,
    DWRITE_PARAGRAPH_ALIGNMENT vAlign,
    bool wrap) const noexcept {
    ComPtr<IDWriteTextFormat> format;
    if (!dwrite_) return format;
    const wchar_t* family = monospace ? L"Cascadia Mono" : L"Microsoft JhengHei UI";
    if (FAILED(dwrite_->CreateTextFormat(
            family, nullptr, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL,
            fontSizeDip, L"zh-TW", &format))) {
        return {};
    }
    format->SetTextAlignment(hAlign);
    format->SetParagraphAlignment(vAlign);
    format->SetWordWrapping(wrap ? DWRITE_WORD_WRAPPING_WRAP : DWRITE_WORD_WRAPPING_NO_WRAP);
    DWRITE_TRIMMING trimming{DWRITE_TRIMMING_GRANULARITY_CHARACTER, 0, 0};
    ComPtr<IDWriteInlineObject> ellipsis;
    if (SUCCEEDED(dwrite_->CreateEllipsisTrimmingSign(format.Get(), &ellipsis))) {
        format->SetTrimming(&trimming, ellipsis.Get());
    }
    return format;
}

float RenderResources::measureTextWidth(
    const std::wstring& text, IDWriteTextFormat* format, float maxWidth) const noexcept {
    if (!dwrite_ || !format || text.empty()) return 0.0f;
    ComPtr<IDWriteTextLayout> layout;
    if (FAILED(dwrite_->CreateTextLayout(
            text.c_str(), static_cast<UINT32>(text.size()), format, maxWidth, 200.0f, &layout))) {
        return 0.0f;
    }
    DWRITE_TEXT_METRICS metrics{};
    if (FAILED(layout->GetMetrics(&metrics))) return 0.0f;
    return std::ceil(metrics.widthIncludingTrailingWhitespace);
}

void RenderResources::drawText(
    ID2D1RenderTarget* target, const std::wstring& text,
    IDWriteTextFormat* format, const D2D1_RECT_F& rect,
    ID2D1Brush* brush, D2D1_DRAW_TEXT_OPTIONS options) const noexcept {
    if (!dwrite_ || !target || !format || !brush || text.empty()) return;
    const float w = std::max(0.0f, rect.right - rect.left);
    const float h = std::max(0.0f, rect.bottom - rect.top);
    if (w <= 0.0f || h <= 0.0f) return;
    ComPtr<IDWriteTextLayout> layout;
    if (FAILED(dwrite_->CreateTextLayout(
            text.c_str(), static_cast<UINT32>(text.size()), format, w, h, &layout))) {
        return;
    }
    target->DrawTextLayout(D2D1::Point2F(rect.left, rect.top), layout.Get(), brush, options);
}

bool isSystemDarkMode() noexcept {
    DWORD light = 1;
    DWORD size = sizeof(light);
    if (RegGetValueW(HKEY_CURRENT_USER,
                     L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                     L"AppsUseLightTheme", RRF_RT_REG_DWORD, nullptr, &light, &size) == ERROR_SUCCESS) {
        return light == 0;
    }
    return false;
}

static FluentPalette readPalette() noexcept;

FluentPalette currentPalette() noexcept {
    // 每次按鍵都會重繪候選窗；登錄檔讀取結果快取 1 秒，避免每鍵重複查詢
    thread_local FluentPalette cached{};
    thread_local ULONGLONG cachedAt = 0;
    const ULONGLONG now = GetTickCount64();
    if (cachedAt && now - cachedAt < 1000) return cached;
    cached = readPalette();
    cachedAt = now;
    return cached;
}

static FluentPalette readPalette() noexcept {
    const bool dark = isSystemDarkMode();
    const D2D1_COLOR_F accent = readSystemAccentColor(dark);
    FluentPalette p{};
    p.dark = dark;
    p.accent = accent;
    if (dark) {
        p.surface       = rgba(36, 36, 36, 0.96f);
        p.border        = rgba(255, 255, 255, 0.14f);
        p.textPrimary   = rgba(245, 245, 245, 1.0f);
        p.textSecondary = rgba(176, 176, 176, 1.0f);
        p.hoverBg       = rgba(255, 255, 255, 0.08f);
        p.selectedBg    = D2D1::ColorF(accent.r, accent.g, accent.b, 0.24f);
        p.badgeBg       = rgba(255, 255, 255, 0.10f);
        p.badgeText     = rgba(210, 210, 210, 1.0f);
        p.divider       = rgba(255, 255, 255, 0.09f);
        p.starActive    = rgba(245, 158, 11, 1.0f);
        p.starInactive  = rgba(160, 160, 160, 0.72f);
        p.statusGreen   = rgba(108, 203, 95, 1.0f);
        p.statusOrange  = rgba(252, 225, 0, 1.0f);
        p.errorText     = rgba(255, 153, 164, 1.0f);
    } else {
        p.surface       = rgba(250, 249, 247, 0.97f);
        p.border        = rgba(0, 0, 0, 0.11f);
        p.textPrimary   = rgba(26, 26, 26, 1.0f);
        p.textSecondary = rgba(96, 96, 96, 1.0f);
        p.hoverBg       = rgba(0, 0, 0, 0.05f);
        p.selectedBg    = D2D1::ColorF(accent.r, accent.g, accent.b, 0.14f);
        p.badgeBg       = rgba(0, 0, 0, 0.06f);
        p.badgeText     = rgba(82, 82, 82, 1.0f);
        p.divider       = rgba(0, 0, 0, 0.08f);
        p.starActive    = rgba(217, 119, 6, 1.0f);
        p.starInactive  = rgba(130, 130, 130, 0.72f);
        p.statusGreen   = rgba(16, 124, 16, 1.0f);
        p.statusOrange  = rgba(217, 119, 6, 1.0f);
        p.errorText     = rgba(196, 43, 28, 1.0f);
    }
    return p;
}

void applyFluentWindowChrome(HWND window, bool dark, bool smallCorner) noexcept {
    if (!window) return;
    // 同一視窗、同一設定只需套用一次；重複設定毛玻璃背景會每鍵觸發 DWM 重新合成
    const auto signature = reinterpret_cast<HANDLE>(static_cast<uintptr_t>(1 + (dark ? 2 : 0) + (smallCorner ? 4 : 0)));
    if (GetPropW(window, L"EasySmartInputChrome") == signature) return;
    SetPropW(window, L"EasySmartInputChrome", signature);
    // DWMWA_USE_IMMERSIVE_DARK_MODE (20)
    const BOOL darkValue = dark ? TRUE : FALSE;
    (void)DwmSetWindowAttribute(window, 20, &darkValue, sizeof(darkValue));
    // DWMWA_WINDOW_CORNER_PREFERENCE (33): DWMWCP_ROUND (2) / DWMWCP_ROUNDSMALL (3)
    const DWORD corner = smallCorner ? 3u : 2u;
    (void)DwmSetWindowAttribute(window, 33, &corner, sizeof(corner));
    // DWMWA_SYSTEMBACKDROP_TYPE (38): DWMSBT_TRANSIENTWINDOW (3 = Acrylic)
    const DWORD backdrop = 3u;
    (void)DwmSetWindowAttribute(window, 38, &backdrop, sizeof(backdrop));
}

UINT dpiForMonitorRect(const RECT& rect, HWND fallbackHost) noexcept {
    HMONITOR monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
    UINT dpi = queryMonitorDpi(monitor);
    if (dpi >= 96) return dpi;
    if (fallbackHost) {
        const UINT hostDpi = GetDpiForWindow(fallbackHost);
        if (hostDpi >= 96) return hostDpi;
    }
    return 96;
}

bool resolveAnchorRect(ITfContext* context, ITfRange* caret, TfEditCookie cookie,
                       RECT& outAnchor, HWND& outHost, RECT& lastKnownAnchor) noexcept {
    outAnchor = {};
    outHost = nullptr;
    if (!context) return false;

    ComPtr<ITfContextView> view;
    if (SUCCEEDED(context->GetActiveView(&view)) && view) {
        view->GetWnd(&outHost);
        BOOL clipped = FALSE;
        RECT ext{};
        if (caret && SUCCEEDED(view->GetTextExt(cookie, caret, &ext, &clipped)) &&
            !clipped && ext.bottom >= ext.top &&
            (ext.left || ext.top || ext.right || ext.bottom)) {
            outAnchor = ext;
            lastKnownAnchor = ext;
            return true;
        }
    }

    // Fallback 1：嘗試 Win32 GetGUIThreadInfo 取得游標位置（支援傳統編輯器與部分終端機）
    if (!outHost) outHost = GetForegroundWindow();
    if (outHost) {
        const DWORD threadId = GetWindowThreadProcessId(outHost, nullptr);
        GUITHREADINFO info{sizeof(GUITHREADINFO)};
        if (threadId && GetGUIThreadInfo(threadId, &info) && info.hwndCaret) {
            RECT r = info.rcCaret;
            if (r.right >= r.left && r.bottom > r.top) {
                MapWindowPoints(info.hwndCaret, nullptr, reinterpret_cast<POINT*>(&r), 2);
                outAnchor = r;
                lastKnownAnchor = r;
                return true;
            }
        }
    }

    // Fallback 2：沿用同視窗最近一次有效游標座標，避免輸入中途閃爍消失
    if (lastKnownAnchor.bottom > lastKnownAnchor.top) {
        outAnchor = lastKnownAnchor;
        return true;
    }

    // Fallback 3：宿主視窗工作區下方安全定位（確保 Windows Terminal / Electron 絕不遺失候選窗）
    if (outHost && IsWindowVisible(outHost)) {
        RECT winRect{};
        if (GetWindowRect(outHost, &winRect) && winRect.right > winRect.left && winRect.bottom > winRect.top) {
            outAnchor = {
                winRect.left + 24,
                std::max(winRect.top + 48, winRect.bottom - 96),
                winRect.left + 26,
                std::max(winRect.top + 72, winRect.bottom - 72),
            };
            return true;
        }
    }
    return false;
}

RECT placePopupNearAnchor(const RECT& anchor, int widthPx, int heightPx,
                          int gapPx, bool preferAbove) noexcept {
    MONITORINFO monitor{sizeof(MONITORINFO)};
    if (!GetMonitorInfoW(MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST), &monitor)) {
        return {anchor.left, anchor.bottom + gapPx, anchor.left + widthPx, anchor.bottom + gapPx + heightPx};
    }
    const RECT work = monitor.rcWork;
    const int clampedW = std::min(widthPx, static_cast<int>(work.right - work.left));
    const int clampedH = std::min(heightPx, static_cast<int>(work.bottom - work.top));
    const int x = std::clamp<int>(anchor.left, work.left, work.right - clampedW);

    const int belowY = anchor.bottom + gapPx;
    const int aboveY = anchor.top - gapPx - clampedH;
    int y = belowY;
    if (preferAbove) {
        y = aboveY >= work.top ? aboveY : std::min<int>(belowY, work.bottom - clampedH);
    } else {
        y = belowY + clampedH <= work.bottom
            ? belowY
            : (aboveY >= work.top ? aboveY : work.bottom - clampedH);
    }
    y = std::clamp<int>(y, work.top, work.bottom - clampedH);
    return {x, y, x + clampedW, y + clampedH};
}

} // namespace esi::ui
