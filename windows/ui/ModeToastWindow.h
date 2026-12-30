#pragma once
#include "FluentTheme.h"
#include <string>

namespace esi {

// Windows 11 中英／標點模式切換浮動提示（對齊 macOS ModeStatusPanel）。
// 短暫顯示於目前螢幕下方中央，滑鼠穿透且絕不搶奪輸入焦點。
class ModeToastWindow {
    HWND window_ = nullptr;
    ComPtr<ID2D1HwndRenderTarget> target_;
    UINT dpi_ = 96;
    float widthDip_ = 180.0f;
    float heightDip_ = 42.0f;
    std::wstring message_;

    static LRESULT CALLBACK windowProc(HWND, UINT, WPARAM, LPARAM) noexcept;
    bool ensureWindow() noexcept;
    bool ensureRenderTarget() noexcept;
    void paint() noexcept;

public:
    ~ModeToastWindow();
    void showMode(bool englishMode, const std::wstring& punctuationWidth,
                  bool aiEnabled, UINT durationMs, HWND referenceWindow) noexcept;
    void hide() noexcept;
};

} // namespace esi
