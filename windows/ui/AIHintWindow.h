#pragma once
#include "FluentTheme.h"
#include <string>

namespace esi {

// Windows 11 AI 選字狀態膠囊（對齊 macOS AISelectionHintPanel）。
// 非互動滑鼠穿透，緊貼組字上方短暫顯示 AI 選字／確認／保留結果。
class AIHintWindow {
    HWND window_ = nullptr;
    ComPtr<ID2D1HwndRenderTarget> target_;
    UINT dpi_ = 96;
    float widthDip_ = 80.0f;
    float heightDip_ = 26.0f;
    std::wstring label_;
    bool retained_ = false;
    RECT lastAnchor_{};

    static LRESULT CALLBACK windowProc(HWND, UINT, WPARAM, LPARAM) noexcept;
    bool ensureWindow(HWND owner) noexcept;
    bool ensureRenderTarget() noexcept;
    void paint() noexcept;

public:
    ~AIHintWindow();
    void showNotice(ITfContext* context, ITfRange* caret, TfEditCookie cookie,
                    const std::wstring& kind, const std::wstring& text) noexcept;
    void hide() noexcept;
    void resetAnchor() noexcept { lastAnchor_ = {}; }
};

} // namespace esi
