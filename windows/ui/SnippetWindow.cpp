#include "SnippetWindow.h"
#include <windowsx.h>
#include <algorithm>
#include <cmath>

namespace esi {
namespace {
constexpr wchar_t kSnippetClassName[] = L"EasySmartInputSnippetWindow";

void registerSnippetClass() noexcept {
    static bool registered = false;
    if (registered) return;
    WNDCLASSEXW wc{sizeof(wc)};
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = DefWindowProcW;
    wc.hInstance = moduleHandle();
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.lpszClassName = kSnippetClassName;
    if (RegisterClassExW(&wc) || GetLastError() == ERROR_CLASS_ALREADY_EXISTS) {
        registered = true;
    }
}
} // namespace

SnippetWindow::~SnippetWindow() {
    target_.Reset();
    if (window_) {
        DestroyWindow(window_);
        window_ = nullptr;
    }
}

void SnippetWindow::hide() noexcept {
    trigger_.clear();
    expansion_.clear();
    hoverConfirm_ = false;
    trackingLeave_ = false;
    if (window_) ShowWindow(window_, SW_HIDE);
}

bool SnippetWindow::ensureWindow(HWND owner) noexcept {
    if (window_) return true;
    registerSnippetClass();
    window_ = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
        kSnippetClassName, L"EasySmartInput 快捷片語", WS_POPUP,
        0, 0, 1, 1, owner, nullptr, moduleHandle(), nullptr);
    if (!window_) return false;
    SetWindowLongPtrW(window_, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(this));
    SetWindowLongPtrW(window_, GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(windowProc));
    return true;
}

bool SnippetWindow::ensureRenderTarget() noexcept {
    if (!window_) return false;
    auto& res = ui::RenderResources::instance();
    if (!res.ready()) return false;
    RECT rc{};
    GetClientRect(window_, &rc);
    const D2D1_SIZE_U px = D2D1::SizeU(
        std::max<UINT32>(1u, static_cast<UINT32>(rc.right - rc.left)),
        std::max<UINT32>(1u, static_cast<UINT32>(rc.bottom - rc.top)));
    if (!target_) {
        const auto rtProps = D2D1::RenderTargetProperties(
            D2D1_RENDER_TARGET_TYPE_DEFAULT,
            D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED),
            static_cast<float>(dpi_), static_cast<float>(dpi_));
        if (FAILED(res.d2d()->CreateHwndRenderTarget(
                rtProps, D2D1::HwndRenderTargetProperties(window_, px), &target_))) {
            return false;
        }
        target_->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    } else {
        target_->SetDpi(static_cast<float>(dpi_), static_cast<float>(dpi_));
        const auto cur = target_->GetPixelSize();
        if (cur.width != px.width || cur.height != px.height) {
            if (FAILED(target_->Resize(px))) {
                target_.Reset();
                return false;
            }
        }
    }
    return true;
}

void SnippetWindow::update(ITfContext* context, ITfRange* caret, TfEditCookie cookie,
                           const std::wstring& trigger, const std::wstring& expansion) noexcept {
    if (trigger.empty() || expansion.empty()) {
        hide();
        return;
    }
    RECT anchor{};
    HWND host = nullptr;
    if (!ui::resolveAnchorRect(context, caret, cookie, anchor, host, lastAnchor_)) {
        hide();
        return;
    }
    trigger_ = trigger;
    expansion_ = expansion;
    dpi_ = ui::dpiForMonitorRect(anchor, host);
    widthDip_ = 360.0f;
    heightDip_ = 128.0f;
    confirmButton_ = D2D1::RectF(14.0f, heightDip_ - 36.0f, 100.0f, heightDip_ - 10.0f);

    const auto palette = ui::currentPalette();
    const int widthPx = static_cast<int>(std::ceil(widthDip_ * dpi_ / 96.0f));
    const int heightPx = static_cast<int>(std::ceil(heightDip_ * dpi_ / 96.0f));
    const int gapPx = MulDiv(6, static_cast<int>(dpi_), 96);
    const RECT pos = ui::placePopupNearAnchor(anchor, widthPx, heightPx, gapPx, false);

    if (!ensureWindow(host)) return;
    ui::applyFluentWindowChrome(window_, palette.dark, false);
    SetWindowPos(window_, HWND_TOPMOST, pos.left, pos.top,
                 pos.right - pos.left, pos.bottom - pos.top,
                 SWP_SHOWWINDOW | SWP_NOACTIVATE);
    InvalidateRect(window_, nullptr, FALSE);
}

void SnippetWindow::paint() noexcept {
    PAINTSTRUCT ps{};
    BeginPaint(window_, &ps);
    if (!ensureRenderTarget()) {
        EndPaint(window_, &ps);
        return;
    }
    auto& res = ui::RenderResources::instance();
    const auto palette = ui::currentPalette();
    ComPtr<ID2D1SolidColorBrush> brush;
    if (FAILED(target_->CreateSolidColorBrush(palette.surface, &brush))) {
        EndPaint(window_, &ps);
        return;
    }

    const auto titleFmt = res.createTextFormat(12.0f, DWRITE_FONT_WEIGHT_SEMI_BOLD, true);
    const auto bodyFmt = res.createTextFormat(13.5f, DWRITE_FONT_WEIGHT_NORMAL, false,
                                              DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_NEAR, true);
    const auto btnFmt = res.createTextFormat(12.0f, DWRITE_FONT_WEIGHT_SEMI_BOLD, false,
                                             DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    const auto hintFmt = res.createTextFormat(11.5f);

    target_->BeginDraw();
    target_->Clear(palette.surface);

    const std::wstring header = L"快捷片語 · " + trigger_;
    if (titleFmt) {
        brush->SetColor(palette.textSecondary);
        target_->DrawTextW(header.c_str(), static_cast<UINT32>(header.size()), titleFmt.Get(),
                           D2D1::RectF(14.0f, 10.0f, widthDip_ - 14.0f, 28.0f), brush.Get());
    }
    if (bodyFmt) {
        brush->SetColor(palette.textPrimary);
        target_->DrawTextW(expansion_.c_str(), static_cast<UINT32>(expansion_.size()), bodyFmt.Get(),
                           D2D1::RectF(14.0f, 32.0f, widthDip_ - 14.0f, heightDip_ - 44.0f),
                           brush.Get(), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP);
    }

    // 強調色 Tab 插入按鈕
    D2D1_COLOR_F btnColor = palette.accent;
    btnColor.a = hoverConfirm_ ? 0.90f : 1.0f;
    brush->SetColor(btnColor);
    target_->FillRoundedRectangle(D2D1::RoundedRect(confirmButton_, 5.0f, 5.0f), brush.Get());
    if (btnFmt) {
        brush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
        constexpr wchar_t label[] = L"Tab 插入";
        target_->DrawTextW(label, ARRAYSIZE(label) - 1, btnFmt.Get(), confirmButton_, brush.Get());
    }
    if (hintFmt) {
        brush->SetColor(palette.textSecondary);
        constexpr wchar_t esc[] = L"Esc 關閉";
        target_->DrawTextW(esc, ARRAYSIZE(esc) - 1, hintFmt.Get(),
                           D2D1::RectF(112.0f, confirmButton_.top, widthDip_ - 14.0f, confirmButton_.bottom),
                           brush.Get());
    }

    brush->SetColor(palette.border);
    target_->DrawRectangle(D2D1::RectF(0.5f, 0.5f, widthDip_ - 0.5f, heightDip_ - 0.5f), brush.Get(), 1.0f);

    if (target_->EndDraw() == D2DERR_RECREATE_TARGET) target_.Reset();
    EndPaint(window_, &ps);
}

LRESULT CALLBACK SnippetWindow::windowProc(HWND window, UINT message, WPARAM w, LPARAM l) noexcept {
    auto* self = reinterpret_cast<SnippetWindow*>(GetWindowLongPtrW(window, GWLP_USERDATA));
    if (!self) return DefWindowProcW(window, message, w, l);
    try {
        switch (message) {
            case WM_MOUSEACTIVATE:
                return MA_NOACTIVATE;
            case WM_ERASEBKGND:
                return 1;
            case WM_PAINT:
                self->paint();
                return 0;
            case WM_MOUSEMOVE: {
                if (!self->trackingLeave_) {
                    TRACKMOUSEEVENT tme{sizeof(tme), TME_LEAVE, window, 0};
                    self->trackingLeave_ = TrackMouseEvent(&tme) != FALSE;
                }
                const float scale = 96.0f / static_cast<float>(self->dpi_ ? self->dpi_ : 96u);
                const float x = GET_X_LPARAM(l) * scale;
                const float y = GET_Y_LPARAM(l) * scale;
                const auto& r = self->confirmButton_;
                const bool hover = x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
                if (hover != self->hoverConfirm_) {
                    self->hoverConfirm_ = hover;
                    InvalidateRect(window, nullptr, FALSE);
                }
                return 0;
            }
            case WM_MOUSELEAVE:
                self->trackingLeave_ = false;
                if (self->hoverConfirm_) {
                    self->hoverConfirm_ = false;
                    InvalidateRect(window, nullptr, FALSE);
                }
                return 0;
            case WM_LBUTTONUP: {
                const float scale = 96.0f / static_cast<float>(self->dpi_ ? self->dpi_ : 96u);
                const float x = GET_X_LPARAM(l) * scale;
                const float y = GET_Y_LPARAM(l) * scale;
                const auto& r = self->confirmButton_;
                if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom &&
                    self->onConfirm && !self->trigger_.empty()) {
                    const auto trigger = self->trigger_;
                    self->onConfirm(trigger);
                }
                return 0;
            }
            case WM_NCDESTROY:
                self->target_.Reset();
                self->window_ = nullptr;
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                return 0;
        }
    } catch (...) {
        return 0;
    }
    return DefWindowProcW(window, message, w, l);
}

} // namespace esi
