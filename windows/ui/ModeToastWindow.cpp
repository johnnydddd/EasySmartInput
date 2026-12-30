#include "ModeToastWindow.h"
#include <algorithm>
#include <cmath>

namespace esi {
namespace {
constexpr wchar_t kModeToastClassName[] = L"EasySmartInputModeToastWindow";
constexpr UINT_PTR kToastTimerId = 1;

void registerModeToastClass() noexcept {
    static bool registered = false;
    if (registered) return;
    WNDCLASSEXW wc{sizeof(wc)};
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = DefWindowProcW;
    wc.hInstance = moduleHandle();
    wc.lpszClassName = kModeToastClassName;
    if (RegisterClassExW(&wc) || GetLastError() == ERROR_CLASS_ALREADY_EXISTS) {
        registered = true;
    }
}
} // namespace

ModeToastWindow::~ModeToastWindow() {
    target_.Reset();
    if (window_) {
        KillTimer(window_, kToastTimerId);
        DestroyWindow(window_);
        window_ = nullptr;
    }
}

void ModeToastWindow::hide() noexcept {
    if (window_) {
        KillTimer(window_, kToastTimerId);
        ShowWindow(window_, SW_HIDE);
    }
}

bool ModeToastWindow::ensureWindow() noexcept {
    if (window_) return true;
    registerModeToastClass();
    window_ = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT,
        kModeToastClassName, L"EasySmartInput 模式提示", WS_POPUP,
        0, 0, 1, 1, nullptr, nullptr, moduleHandle(), nullptr);
    if (!window_) return false;
    SetWindowLongPtrW(window_, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(this));
    SetWindowLongPtrW(window_, GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(windowProc));
    return true;
}

bool ModeToastWindow::ensureRenderTarget() noexcept {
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

void ModeToastWindow::showMode(bool englishMode, const std::wstring& punctuationWidth,
                               bool aiEnabled, UINT durationMs, HWND referenceWindow) noexcept {
    const bool half = englishMode || punctuationWidth == L"half";
    const std::wstring widthText = half ? L"・半形" :
        (punctuationWidth == L"smart" ? L"・智慧標點" : L"・全形");
    message_ = (englishMode ? L"英文" : L"中英混打") + widthText +
               (!englishMode && aiEnabled ? L"・AI" : L"");

    HWND ref = referenceWindow ? referenceWindow : GetForegroundWindow();
    HMONITOR monitor = ref ? MonitorFromWindow(ref, MONITOR_DEFAULTTONEAREST)
                           : MonitorFromPoint({0, 0}, MONITOR_DEFAULTTOPRIMARY);
    MONITORINFO info{sizeof(info)};
    if (!GetMonitorInfoW(monitor, &info)) return;

    dpi_ = ui::dpiForMonitorRect(info.rcWork, ref);
    auto& res = ui::RenderResources::instance();
    const auto fmt = res.createTextFormat(15.0f, DWRITE_FONT_WEIGHT_SEMI_BOLD, false,
                                          DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    widthDip_ = std::clamp(res.measureTextWidth(message_, fmt.Get(), 420.0f) + 38.0f, 128.0f, 440.0f);
    heightDip_ = 42.0f;

    const int widthPx = static_cast<int>(std::ceil(widthDip_ * dpi_ / 96.0f));
    const int heightPx = static_cast<int>(std::ceil(heightDip_ * dpi_ / 96.0f));
    const int x = info.rcWork.left + ((info.rcWork.right - info.rcWork.left) - widthPx) / 2;
    const int marginBottom = MulDiv(56, static_cast<int>(dpi_), 96);
    const int y = std::max<int>(info.rcWork.top + 16, info.rcWork.bottom - heightPx - marginBottom);

    if (!ensureWindow()) return;
    const auto palette = ui::currentPalette();
    ui::applyFluentWindowChrome(window_, palette.dark, false);
    SetWindowPos(window_, HWND_TOPMOST, x, y, widthPx, heightPx, SWP_SHOWWINDOW | SWP_NOACTIVATE);
    SetTimer(window_, kToastTimerId, std::clamp(durationMs, 500u, 3000u), nullptr);
    InvalidateRect(window_, nullptr, FALSE);
}

void ModeToastWindow::paint() noexcept {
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
    const auto fmt = res.createTextFormat(15.0f, DWRITE_FONT_WEIGHT_SEMI_BOLD, false,
                                          DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);

    target_->BeginDraw();
    target_->Clear(palette.surface);
    if (fmt) {
        brush->SetColor(palette.textPrimary);
        target_->DrawTextW(message_.c_str(), static_cast<UINT32>(message_.size()), fmt.Get(),
                           D2D1::RectF(12.0f, 0.0f, widthDip_ - 12.0f, heightDip_), brush.Get());
    }
    brush->SetColor(palette.border);
    target_->DrawRectangle(D2D1::RectF(0.5f, 0.5f, widthDip_ - 0.5f, heightDip_ - 0.5f), brush.Get(), 1.0f);

    if (target_->EndDraw() == D2DERR_RECREATE_TARGET) target_.Reset();
    EndPaint(window_, &ps);
}

LRESULT CALLBACK ModeToastWindow::windowProc(HWND window, UINT message, WPARAM w, LPARAM l) noexcept {
    auto* self = reinterpret_cast<ModeToastWindow*>(GetWindowLongPtrW(window, GWLP_USERDATA));
    if (!self) return DefWindowProcW(window, message, w, l);
    if (message == WM_MOUSEACTIVATE) return MA_NOACTIVATE;
    if (message == WM_ERASEBKGND) return 1;
    if (message == WM_PAINT) { self->paint(); return 0; }
    if (message == WM_TIMER && w == kToastTimerId) { self->hide(); return 0; }
    if (message == WM_NCDESTROY) {
        self->target_.Reset();
        self->window_ = nullptr;
        SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        return 0;
    }
    return DefWindowProcW(window, message, w, l);
}

} // namespace esi
