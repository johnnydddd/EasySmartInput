#pragma once
#include "FluentTheme.h"
#include <functional>
#include <string>

namespace esi {

// Windows 11 壓克力快捷片語提示窗（對齊 macOS SnippetPanel）。
// 完整代號吻合時顯示多行展開預覽，支援按 Tab 或滑鼠點擊插入，不搶輸入焦點。
class SnippetWindow {
    HWND window_ = nullptr;
    ComPtr<ID2D1HwndRenderTarget> target_;
    UINT dpi_ = 96;
    float widthDip_ = 360.0f;
    float heightDip_ = 128.0f;
    D2D1_RECT_F confirmButton_{};
    bool hoverConfirm_ = false;
    bool trackingLeave_ = false;
    std::wstring trigger_;
    std::wstring expansion_;
    RECT lastAnchor_{};

    static LRESULT CALLBACK windowProc(HWND, UINT, WPARAM, LPARAM) noexcept;
    bool ensureWindow(HWND owner) noexcept;
    bool ensureRenderTarget() noexcept;
    void paint() noexcept;

public:
    std::function<void(const std::wstring&)> onConfirm;

    ~SnippetWindow();
    void update(ITfContext* context, ITfRange* caret, TfEditCookie cookie,
                const std::wstring& trigger, const std::wstring& expansion) noexcept;
    void hide() noexcept;
    void resetAnchor() noexcept { lastAnchor_ = {}; }
};

} // namespace esi
