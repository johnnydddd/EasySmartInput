#include "AIHintWindow.h"
#include <algorithm>
#include <cmath>

namespace esi {
namespace {
constexpr wchar_t kAIHintClassName[] = L"EasySmartInputAIHintWindow";
constexpr UINT_PTR kHideTimerId = 1;

void registerAIHintClass() noexcept {
    static bool registered = false;
    if (registered) return;
    WNDCLASSEXW wc{sizeof(wc)};
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = DefWindowProcW;
    wc.hInstance = moduleHandle();
    wc.lpszClassName = kAIHintClassName;
    if (RegisterClassExW(&wc) || GetLastError() == ERROR_CLASS_ALREADY_EXISTS) {
        registered = true;
    }
}
} // namespace

AIHintWindow::~AIHintWindow() {
    target_.Reset();
    if (window_) {
        KillTimer(window_, kHideTimerId);
        DestroyWindow(window_);
        window_ = nullptr;
    }
}

void AIHintWindow::hide() noexcept {
    label_.clear();
    if (window_) {
        KillTimer(window_, kHideTimerId);
        ShowWindow(window_, SW_HIDE);
    }
}

bool AIHintWindow::ensureWindow(HWND owner) noexcept {
    if (window_) return true;
    registerAIHintClass();
    window_ = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT,
        kAIHintClassName, L"EasySmartInput AI 提示", WS_POPUP,
        0, 0, 1, 1, owner, nullptr, moduleHandle(), nullptr);
    if (!window_) return false;
    SetWindowLongPtrW(window_, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(this));
    SetWindowLongPtrW(window_, GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(windowProc));
    return true;
}

bool AIHintWindow::ensureRenderTarget() noexcept {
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

void AIHintWindow::showNotice(ITfContext* context, ITfRange* caret, TfEditCookie cookie,
                              const std::wstring& kind, const std::wstring& text) noexcept {
    if (text.empty()) return;
    RECT anchor{};
    HWND host = nullptr;
    if (!ui::resolveAnchorRect(context, caret, cookie, anchor, host, lastAnchor_)) return;

    retained_ = (kind == L"retained");
    if (kind == L"selected") label_ = L"AI 選字 · " + text;
    else if (kind == L"confirmed") label_ = L"AI 確認 · " + text;
    else label_ = L"AI 保留 · " + text;

    dpi_ = ui::dpiForMonitorRect(anchor, host);
    auto& res = ui::RenderResources::instance();
    const auto fmt = res.createTextFormat(11.5f, DWRITE_FONT_WEIGHT_SEMI_BOLD);
    widthDip_ = std::clamp(res.measureTextWidth(label_, fmt.Get(), 260.0f) + 32.0f, 76.0f, 280.0f);
    heightDip_ = 26.0f;

    const auto palette = ui::currentPalette();
    const int widthPx = static_cast<int>(std::ceil(widthDip_ * dpi_ / 96.0f));
    const int heightPx = static_cast<int>(std::ceil(heightDip_ * dpi_ / 96.0f));
    const int gapPx = MulDiv(6, static_cast<int>(dpi_), 96);
    // 優先置於組字上方，不干擾下方候選區
    const RECT pos = ui::placePopupNearAnchor(anchor, widthPx, heightPx, gapPx, true);

    if (!ensureWindow(host)) return;
    ui::applyFluentWindowChrome(window_, palette.dark, true);
    SetWindowPos(window_, HWND_TOPMOST, pos.left, pos.top,
                 pos.right - pos.left, pos.bottom - pos.top,
                 SWP_SHOWWINDOW | SWP_NOACTIVATE);
    SetTimer(window_, kHideTimerId, 650, nullptr);
    InvalidateRect(window_, nullptr, FALSE);
}

void AIHintWindow::paint() noexcept {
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
    const auto fmt = res.createTextFormat(11.5f, DWRITE_FONT_WEIGHT_SEMI_BOLD);

    target_->BeginDraw();
    target_->Clear(palette.surface);

    brush->SetColor(retained_ ? palette.statusOrange : palette.statusGreen);
    target_->FillEllipse(D2D1::Ellipse(D2D1::Point2F(12.5f, heightDip_ * 0.5f), 3.5f, 3.5f), brush.Get());

    if (fmt) {
        brush->SetColor(palette.textPrimary);
        target_->DrawTextW(label_.c_str(), static_cast<UINT32>(label_.size()), fmt.Get(),
                           D2D1::RectF(21.0f, 0.0f, widthDip_ - 8.0f, heightDip_), brush.Get());
    }

    brush->SetColor(palette.border);
    target_->DrawRectangle(D2D1::RectF(0.5f, 0.5f, widthDip_ - 0.5f, heightDip_ - 0.5f), brush.Get(), 1.0f);

    if (target_->EndDraw() == D2DERR_RECREATE_TARGET) target_.Reset();
    EndPaint(window_, &ps);
}

LRESULT CALLBACK AIHintWindow::windowProc(HWND window, UINT message, WPARAM w, LPARAM l) noexcept {
    auto* self = reinterpret_cast<AIHintWindow*>(GetWindowLongPtrW(window, GWLP_USERDATA));
    if (!self) return DefWindowProcW(window, message, w, l);
    if (message == WM_MOUSEACTIVATE) return MA_NOACTIVATE;
    if (message == WM_ERASEBKGND) return 1;
    if (message == WM_PAINT) { self->paint(); return 0; }
    if (message == WM_TIMER && w == kHideTimerId) { self->hide(); return 0; }
    if (message == WM_NCDESTROY) {
        self->target_.Reset();
        self->window_ = nullptr;
        SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        return 0;
    }
    return DefWindowProcW(window, message, w, l);
}

} // namespace esi
