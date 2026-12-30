#include "CandidateWindow.h"
#include <windowsx.h>
#include <algorithm>
#include <cmath>
#include <cwchar>
#include <utility>

namespace esi {
namespace {

constexpr wchar_t kCandidateClassName[] = L"EasySmartInputCandidateWindow";
constexpr float kPaddingDip = 6.0f;
constexpr float kCardRadiusDip = 6.0f;
constexpr float kColGapDip = 6.0f;
constexpr float kToolbarHeightDip = 30.0f;
constexpr float kErrorHeightDip = 24.0f;

void registerCandidateClass() noexcept {
    static bool registered = false;
    if (registered) return;
    WNDCLASSEXW wc{sizeof(wc)};
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = DefWindowProcW;
    wc.hInstance = moduleHandle();
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.lpszClassName = kCandidateClassName;
    if (RegisterClassExW(&wc) || GetLastError() == ERROR_CLASS_ALREADY_EXISTS) {
        registered = true;
    }
}

bool containsPoint(const D2D1_RECT_F& r, float x, float y) noexcept {
    return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
}

class CandidateElement final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>,
    Microsoft::WRL::ChainInterfaces<ITfCandidateListUIElementBehavior, ITfCandidateListUIElement, ITfUIElement>> {
    BOOL shown_ = TRUE;
    std::vector<UINT> pages_;

public:
    CandidateWindow* owner;
    ComPtr<ITfDocumentMgr> document;
    explicit CandidateElement(CandidateWindow* window) : owner(window) {}

    STDMETHOD(GetDescription)(BSTR* text) override {
        if (!text) return E_POINTER;
        *text = SysAllocString(L"EasySmartInput");
        return *text ? S_OK : E_OUTOFMEMORY;
    }
    STDMETHOD(GetGUID)(GUID* id) override { if (!id) return E_POINTER; *id = profileId; return S_OK; }
    STDMETHOD(Show)(BOOL show) override {
        shown_ = show;
        if (owner) owner->show(show != FALSE);
        return S_OK;
    }
    STDMETHOD(IsShown)(BOOL* show) override { if (!show) return E_POINTER; *show = shown_; return S_OK; }
    STDMETHOD(GetUpdatedFlags)(DWORD* flags) override {
        if (!flags) return E_POINTER;
        *flags = TF_CLUIE_DOCUMENTMGR | TF_CLUIE_COUNT | TF_CLUIE_SELECTION |
                 TF_CLUIE_STRING | TF_CLUIE_PAGEINDEX | TF_CLUIE_CURRENTPAGE;
        return S_OK;
    }
    STDMETHOD(GetDocumentMgr)(ITfDocumentMgr** doc) override { return document.CopyTo(doc); }
    STDMETHOD(GetCount)(UINT* count) override {
        if (!count) return E_POINTER;
        *count = owner ? owner->count() : 0;
        return S_OK;
    }
    STDMETHOD(GetSelection)(UINT* selection) override {
        if (!selection) return E_POINTER;
        *selection = owner ? owner->output.selected : 0;
        return owner ? S_OK : E_FAIL;
    }
    STDMETHOD(GetString)(UINT index, BSTR* value) override {
        if (!value) return E_POINTER;
        *value = nullptr;
        if (!owner || index >= owner->count()) return E_INVALIDARG;
        *value = SysAllocString(owner->output.candidates[index].label.c_str());
        return *value ? S_OK : E_OUTOFMEMORY;
    }
    STDMETHOD(GetPageIndex)(UINT* pages, UINT size, UINT* count) override {
        if (!count || (size && !pages)) return E_POINTER;
        const UINT total = owner ? owner->count() : 0;
        const UINT step = owner ? owner->pageSize() : 1;
        if (owner && !pages_.empty() && pages_.back() < total) {
            *count = static_cast<UINT>(pages_.size());
            std::copy_n(pages_.begin(), std::min(*count, size), pages);
        } else {
            *count = (total + step - 1) / step;
            for (UINT i = 0; i < std::min(*count, size); ++i) pages[i] = i * step;
        }
        return S_OK;
    }
    STDMETHOD(SetPageIndex)(UINT* indices, UINT count) override {
        if (!count) { pages_.clear(); return S_OK; }
        if (!owner || !indices || indices[0] || count > owner->count() ||
            indices[count - 1] >= owner->count()) return E_INVALIDARG;
        for (UINT i = 1; i < count; ++i) if (indices[i] <= indices[i - 1]) return E_INVALIDARG;
        try { pages_.assign(indices, indices + count); return S_OK; }
        catch (...) { return E_OUTOFMEMORY; }
    }
    STDMETHOD(GetCurrentPage)(UINT* page) override {
        if (!page) return E_POINTER;
        *page = owner ? owner->start() / owner->pageSize() : 0;
        if (owner && !pages_.empty() && pages_.back() < owner->count())
            *page = static_cast<UINT>(std::upper_bound(pages_.begin(), pages_.end(),
                                                       owner->output.selected) - pages_.begin() - 1);
        return S_OK;
    }
    STDMETHOD(SetSelection)(UINT index) override { return invoke(CandidateAction::Highlight, index); }
    STDMETHOD(Finalize)() override { return invoke(CandidateAction::Select, owner ? owner->output.selected : 0); }
    STDMETHOD(Abort)() override { return invoke(CandidateAction::Cancel, 0); }

private:
    HRESULT invoke(CandidateAction command, UINT index) noexcept {
        if (!owner || !owner->action || index >= owner->count()) return E_INVALIDARG;
        try { owner->action(command, index); return S_OK; } catch (...) { return E_FAIL; }
    }
};

} // namespace

CandidateWindow::~CandidateWindow() {
    clear();
    discardDeviceResources();
    if (window_) {
        DestroyWindow(window_);
        window_ = nullptr;
    }
}

void CandidateWindow::discardDeviceResources() noexcept {
    target_.Reset();
}

void CandidateWindow::hide() noexcept {
    hoverCandidate_ = -1;
    hoverStar_ = false;
    hoverButton_ = -1;
    trackingLeave_ = false;
    if (window_) ShowWindow(window_, SW_HIDE);
}

void CandidateWindow::clear() noexcept {
    hide();
    output = {};
    columns = 1;
    hostVisible_ = true;
    hitItems_.clear();
    hitButtons_.clear();
    if (element_) {
        static_cast<CandidateElement*>(element_.Get())->owner = nullptr;
        element_.Reset();
    }
    const auto id = std::exchange(elementId_, TF_INVALID_COOKIE);
    auto manager = std::move(manager_);
    if (manager && id != TF_INVALID_COOKIE) manager->EndUIElement(id);
}

void CandidateWindow::show(bool visible) noexcept {
    hostVisible_ = visible;
    if (window_ && !visible) ShowWindow(window_, SW_HIDE);
}

bool CandidateWindow::ensureWindow(HWND owner) noexcept {
    if (window_) return true;
    registerCandidateClass();
    window_ = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
        kCandidateClassName, L"EasySmartInput 候選字", WS_POPUP,
        0, 0, 1, 1, owner, nullptr, moduleHandle(), nullptr);
    if (!window_) return false;
    SetWindowLongPtrW(window_, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(this));
    SetWindowLongPtrW(window_, GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(windowProc));
    return true;
}

bool CandidateWindow::ensureRenderTarget() noexcept {
    if (!window_) return false;
    auto& res = ui::RenderResources::instance();
    if (!res.ready()) return false;
    RECT rc{};
    GetClientRect(window_, &rc);
    const D2D1_SIZE_U pxSize = D2D1::SizeU(
        std::max<UINT32>(1u, static_cast<UINT32>(rc.right - rc.left)),
        std::max<UINT32>(1u, static_cast<UINT32>(rc.bottom - rc.top)));
    if (!target_) {
        const auto rtProps = D2D1::RenderTargetProperties(
            D2D1_RENDER_TARGET_TYPE_DEFAULT,
            D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED),
            static_cast<float>(dpi_), static_cast<float>(dpi_));
        const auto hwndProps = D2D1::HwndRenderTargetProperties(window_, pxSize, D2D1_PRESENT_OPTIONS_NONE);
        if (FAILED(res.d2d()->CreateHwndRenderTarget(rtProps, hwndProps, &target_))) {
            return false;
        }
        target_->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    } else {
        target_->SetDpi(static_cast<float>(dpi_), static_cast<float>(dpi_));
        const auto cur = target_->GetPixelSize();
        if (cur.width != pxSize.width || cur.height != pxSize.height) {
            if (FAILED(target_->Resize(pxSize))) {
                discardDeviceResources();
                return false;
            }
        }
    }
    return true;
}

void CandidateWindow::computeLayout(const ui::FluentPalette&) noexcept {
    hitItems_.clear();
    hitButtons_.clear();
    if (!count()) return;

    auto& res = ui::RenderResources::instance();
    const float fontDip = static_cast<float>(std::clamp(fontSizePt, 12u, 32u)) * (96.0f / 72.0f) * 0.86f;
    const float rowHeightDip = std::max(30.0f, std::ceil(fontDip * 1.72f));
    const auto textFmt = res.createTextFormat(fontDip);

    const UINT pageStart = start();
    const UINT visible = std::min(pageSize(), count() - pageStart);
    const UINT totalPages = (count() + pageSize() - 1) / pageSize();
    const bool showExpandBtn = !horizontal && (columns > 1 || count() > rows);
    const bool showToolbar = totalPages > 1 || showExpandBtn;
    const float toolbarDip = showToolbar ? kToolbarHeightDip : 0.0f;
    const float errorDip = output.error.empty() ? 0.0f : kErrorHeightDip;

    if (horizontal) {
        // 水平單列：每項依字寬自適應排版
        float cursorX = kPaddingDip;
        const float topY = kPaddingDip;
        const float itemHeight = rowHeightDip;
        for (UINT i = 0; i < visible; ++i) {
            const UINT index = pageStart + i;
            const auto& cand = output.candidates[index];
            const bool pinnable = cand.chinese && !output.reading.empty();
            const float labelW = std::clamp(res.measureTextWidth(cand.label, textFmt.Get(), 220.0f), 20.0f, 220.0f);
            const float itemW = 30.0f + labelW + (pinnable ? 24.0f : 10.0f);
            const D2D1_RECT_F card = D2D1::RectF(cursorX, topY, cursorX + itemW, topY + itemHeight);
            const D2D1_RECT_F star = pinnable
                ? D2D1::RectF(card.right - 24.0f, card.top, card.right - 2.0f, card.bottom)
                : D2D1::RectF();
            hitItems_.push_back({card, star, index, pinnable});
            cursorX += itemW + 4.0f;
        }
        widthDip_ = std::max(180.0f, cursorX - 4.0f + kPaddingDip);
        const float contentBottom = topY + itemHeight;
        heightDip_ = contentBottom + (showToolbar ? 4.0f + toolbarDip : 0.0f) + errorDip + kPaddingDip;
        if (showToolbar) {
            const float barTop = contentBottom + 4.0f;
            hitButtons_.push_back({D2D1::RectF(widthDip_ - kPaddingDip - 58.0f, barTop + 2.0f,
                                               widthDip_ - kPaddingDip - 32.0f, barTop + toolbarDip - 2.0f),
                                   CandidateAction::PageBack, pageStart > 0});
            hitButtons_.push_back({D2D1::RectF(widthDip_ - kPaddingDip - 28.0f, barTop + 2.0f,
                                               widthDip_ - kPaddingDip - 2.0f, barTop + toolbarDip - 2.0f),
                                   CandidateAction::PageForward, pageStart + visible < count()});
        }
        return;
    }

    // 垂直單欄／四欄展開：動態計算最佳欄寬，避免長詞或 Emoji 說明截斷
    const UINT cols = effectiveColumns();
    const UINT usedCols = std::min(cols, (visible + rows - 1) / rows);
    const UINT usedRows = std::min(rows, visible);
    float maxLabelW = 76.0f;
    for (UINT i = 0; i < visible; ++i) {
        const float w = res.measureTextWidth(output.candidates[pageStart + i].label, textFmt.Get(), 240.0f);
        if (w > maxLabelW) maxLabelW = w;
    }
    const float colWidthDip = std::clamp(maxLabelW + 70.0f, 156.0f, cols > 1 ? 188.0f : 300.0f);
    widthDip_ = kPaddingDip * 2.0f + colWidthDip * static_cast<float>(usedCols) +
                kColGapDip * static_cast<float>(usedCols > 1 ? usedCols - 1 : 0);
    const float gridHeight = rowHeightDip * static_cast<float>(usedRows);
    heightDip_ = kPaddingDip * 2.0f + gridHeight + (showToolbar ? 6.0f + toolbarDip : 0.0f) + errorDip;

    for (UINT i = 0; i < visible; ++i) {
        const UINT index = pageStart + i;
        const UINT c = i / rows;
        const UINT r = i % rows;
        const float x = kPaddingDip + static_cast<float>(c) * (colWidthDip + kColGapDip);
        const float y = kPaddingDip + static_cast<float>(r) * rowHeightDip;
        const bool pinnable = output.candidates[index].chinese && !output.reading.empty();
        const D2D1_RECT_F card = D2D1::RectF(x, y, x + colWidthDip, y + rowHeightDip);
        const D2D1_RECT_F star = pinnable
            ? D2D1::RectF(card.right - 26.0f, card.top, card.right - 2.0f, card.bottom)
            : D2D1::RectF();
        hitItems_.push_back({card, star, index, pinnable});
    }

    if (showToolbar) {
        const float barTop = kPaddingDip + gridHeight + 6.0f;
        float right = widthDip_ - kPaddingDip;
        if (showExpandBtn) {
            hitButtons_.push_back({D2D1::RectF(right - 44.0f, barTop + 2.0f, right, barTop + toolbarDip - 2.0f),
                                   CandidateAction::Expand, true});
            right -= 48.0f;
        }
        if (totalPages > 1) {
            hitButtons_.push_back({D2D1::RectF(right - 26.0f, barTop + 2.0f, right, barTop + toolbarDip - 2.0f),
                                   CandidateAction::PageForward, pageStart + visible < count()});
            right -= 30.0f;
            hitButtons_.push_back({D2D1::RectF(right - 26.0f, barTop + 2.0f, right, barTop + toolbarDip - 2.0f),
                                   CandidateAction::PageBack, pageStart > 0});
        }
    }
}

void CandidateWindow::update(ITfThreadMgr* manager, ITfContext* context, ITfRange* caret,
                             TfEditCookie cookie, bool uiOnly) {
    if (!count()) { clear(); return; }
    uiOnly_ = uiOnly;
    if (elementId_ == TF_INVALID_COOKIE && SUCCEEDED(manager->QueryInterface(IID_PPV_ARGS(&manager_)))) {
        auto element = Microsoft::WRL::Make<CandidateElement>(this);
        if (element) {
            context->GetDocumentMgr(&element->document);
            element_ = element;
            nativeAllowed_ = !uiOnly_;
            DWORD id = TF_INVALID_COOKIE;
            if (SUCCEEDED(manager_->BeginUIElement(element.Get(), &nativeAllowed_, &id))) {
                if (element_) elementId_ = id;
                else {
                    ComPtr<ITfUIElementMgr> uiMgr;
                    if (SUCCEEDED(manager->QueryInterface(IID_PPV_ARGS(&uiMgr)))) uiMgr->EndUIElement(id);
                    return;
                }
            } else {
                element->owner = nullptr;
                element_.Reset();
            }
        }
    } else if (manager_ && elementId_ != TF_INVALID_COOKIE) {
        auto uiMgr = manager_;
        uiMgr->UpdateUIElement(elementId_);
    }
    if (!count()) return;

    if (uiOnly_ || !hostVisible_ || (element_ && !nativeAllowed_)) {
        hide();
        return;
    }

    RECT anchor{};
    HWND host = nullptr;
    if (!ui::resolveAnchorRect(context, caret, cookie, anchor, host, lastAnchor_)) {
        hide();
        return;
    }

    dpi_ = ui::dpiForMonitorRect(anchor, host);
    const auto palette = ui::currentPalette();
    computeLayout(palette);

    const int widthPx = std::max(1, static_cast<int>(std::ceil(widthDip_ * dpi_ / 96.0f)));
    const int heightPx = std::max(1, static_cast<int>(std::ceil(heightDip_ * dpi_ / 96.0f)));
    const int gapPx = MulDiv(6, static_cast<int>(dpi_), 96);
    const RECT pos = ui::placePopupNearAnchor(anchor, widthPx, heightPx, gapPx, false);

    if (!ensureWindow(host)) return;
    ui::applyFluentWindowChrome(window_, palette.dark, false);
    hoverCandidate_ = -1;
    hoverStar_ = false;
    hoverButton_ = -1;
    SetWindowPos(window_, HWND_TOPMOST, pos.left, pos.top,
                 pos.right - pos.left, pos.bottom - pos.top,
                 SWP_SHOWWINDOW | SWP_NOACTIVATE);
    InvalidateRect(window_, nullptr, FALSE);
}

void CandidateWindow::paint() noexcept {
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

    const float fontDip = static_cast<float>(std::clamp(fontSizePt, 12u, 32u)) * (96.0f / 72.0f) * 0.86f;
    const auto labelFmt = res.createTextFormat(fontDip);
    const auto numFmt = res.createTextFormat(std::max(11.0f, fontDip * 0.72f), DWRITE_FONT_WEIGHT_SEMI_BOLD,
                                             false, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    const auto metaFmt = res.createTextFormat(12.0f, DWRITE_FONT_WEIGHT_NORMAL,
                                              false, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    const auto btnFmt = res.createTextFormat(12.0f, DWRITE_FONT_WEIGHT_MEDIUM,
                                             false, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    const auto starFmt = res.createTextFormat(std::max(12.0f, fontDip * 0.82f), DWRITE_FONT_WEIGHT_NORMAL,
                                              false, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);

    target_->BeginDraw();
    target_->Clear(palette.surface);

    const UINT pageStart = start();
    const UINT activeCol = (output.selected >= pageStart) ? ((output.selected - pageStart) / rows) : 0;

    for (size_t idx = 0; idx < hitItems_.size(); ++idx) {
        const auto& item = hitItems_[idx];
        const auto& cand = output.candidates[item.index];
        const bool selected = (item.index == output.selected);
        const bool hovered = (static_cast<int>(idx) == hoverCandidate_);

        if (selected || hovered) {
            brush->SetColor(selected ? palette.selectedBg : palette.hoverBg);
            target_->FillRoundedRectangle(D2D1::RoundedRect(item.card, kCardRadiusDip, kCardRadiusDip), brush.Get());
        }
        if (selected) {
            // Windows 11 原生風格左側 3px 圓角強調色指示條
            brush->SetColor(palette.accent);
            const float padY = std::max(5.0f, (item.card.bottom - item.card.top) * 0.22f);
            const auto pill = D2D1::RoundedRect(
                D2D1::RectF(item.card.left + 2.0f, item.card.top + padY,
                            item.card.left + 5.0f, item.card.bottom - padY),
                1.5f, 1.5f);
            target_->FillRoundedRectangle(pill, brush.Get());
        }

        // 僅於目前欄（或水平排列）繪製 1-9 序號徽章
        const UINT rel = item.index - pageStart;
        const UINT col = horizontal ? 0 : (rel / rows);
        const UINT row = horizontal ? rel : (rel % rows);
        const bool showDigit = (row < 9) && (horizontal || col == activeCol);
        float textLeft = item.card.left + 10.0f;
        if (showDigit && numFmt) {
            const float badgeSize = 18.0f;
            const float badgeY = (item.card.top + item.card.bottom - badgeSize) * 0.5f;
            const D2D1_RECT_F badgeRect = D2D1::RectF(textLeft, badgeY, textLeft + badgeSize, badgeY + badgeSize);
            brush->SetColor(selected ? palette.accent : palette.badgeBg);
            target_->FillRoundedRectangle(D2D1::RoundedRect(badgeRect, 4.0f, 4.0f), brush.Get());
            brush->SetColor(selected ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f) : palette.badgeText);
            const std::wstring digit = std::to_wstring(row + 1);
            target_->DrawTextW(digit.c_str(), static_cast<UINT32>(digit.size()), numFmt.Get(), badgeRect, brush.Get());
            textLeft += badgeSize + 8.0f;
        } else if (!horizontal) {
            textLeft += 24.0f;
        }

        // 候選詞本文（啟用彩色 Emoji 渲染！）
        if (labelFmt) {
            const float textRight = item.pinnable ? (item.star.left - 2.0f) : (item.card.right - 8.0f);
            const D2D1_RECT_F textRect = D2D1::RectF(textLeft, item.card.top, std::max(textLeft, textRight), item.card.bottom);
            brush->SetColor(palette.textPrimary);
            target_->DrawTextW(cand.label.c_str(), static_cast<UINT32>(cand.label.size()),
                               labelFmt.Get(), textRect, brush.Get(),
                               D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }

        // 已置頂或滑鼠移入時顯示置頂星號
        if (item.pinnable && starFmt && (cand.pinned || hovered || selected)) {
            if (hovered && hoverStar_) {
                brush->SetColor(palette.hoverBg);
                target_->FillRoundedRectangle(D2D1::RoundedRect(item.star, 4.0f, 4.0f), brush.Get());
            }
            brush->SetColor(cand.pinned ? palette.starActive : palette.starInactive);
            const wchar_t* glyph = cand.pinned ? L"★" : L"☆";
            target_->DrawTextW(glyph, 1, starFmt.Get(), item.star, brush.Get());
        }
    }

    // 底部極簡工具列（僅多頁或可展開四欄時顯示）
    if (!hitButtons_.empty()) {
        const float lineY = hitButtons_.front().rect.top - 4.0f;
        brush->SetColor(palette.divider);
        target_->DrawLine(D2D1::Point2F(kPaddingDip, lineY),
                          D2D1::Point2F(widthDip_ - kPaddingDip, lineY), brush.Get(), 1.0f);

        const UINT totalPages = (count() + pageSize() - 1) / pageSize();
        const UINT currentPage = pageSize() ? (pageStart / pageSize() + 1) : 1;
        if (metaFmt) {
            const std::wstring pageText = std::to_wstring(currentPage) + L" / " + std::to_wstring(totalPages);
            brush->SetColor(palette.textSecondary);
            target_->DrawTextW(pageText.c_str(), static_cast<UINT32>(pageText.size()), metaFmt.Get(),
                               D2D1::RectF(kPaddingDip + 6.0f, lineY + 2.0f, widthDip_ * 0.5f, lineY + kToolbarHeightDip),
                               brush.Get());
        }

        for (size_t i = 0; i < hitButtons_.size(); ++i) {
            const auto& btn = hitButtons_[i];
            if (btn.enabled && static_cast<int>(i) == hoverButton_) {
                brush->SetColor(palette.hoverBg);
                target_->FillRoundedRectangle(D2D1::RoundedRect(btn.rect, 4.0f, 4.0f), brush.Get());
            }
            brush->SetColor(btn.enabled ? palette.textPrimary : palette.divider);
            const wchar_t* label = L"";
            if (btn.command == CandidateAction::PageBack) label = L"‹";
            else if (btn.command == CandidateAction::PageForward) label = L"›";
            else if (btn.command == CandidateAction::Expand) label = (columns > 1) ? L"收合" : L"展開";
            if (btnFmt) {
                target_->DrawTextW(label, static_cast<UINT32>(wcslen(label)), btnFmt.Get(), btn.rect, brush.Get());
            }
        }
    }

    // 錯誤提示條（如置頂寫入失敗重試提示）
    if (!output.error.empty() && metaFmt) {
        brush->SetColor(palette.errorText);
        const D2D1_RECT_F errRect = D2D1::RectF(
            kPaddingDip + 6.0f, heightDip_ - kPaddingDip - kErrorHeightDip,
            widthDip_ - kPaddingDip - 6.0f, heightDip_ - kPaddingDip);
        target_->DrawTextW(output.error.c_str(), static_cast<UINT32>(output.error.size()),
                           metaFmt.Get(), errRect, brush.Get());
    }

    // 1px 細緻外框
    brush->SetColor(palette.border);
    target_->DrawRectangle(D2D1::RectF(0.5f, 0.5f, widthDip_ - 0.5f, heightDip_ - 0.5f), brush.Get(), 1.0f);

    if (target_->EndDraw() == D2DERR_RECREATE_TARGET) {
        discardDeviceResources();
    }
    EndPaint(window_, &ps);
}

void CandidateWindow::onMouseMove(float dipX, float dipY) noexcept {
    if (!trackingLeave_) {
        TRACKMOUSEEVENT tme{sizeof(tme), TME_LEAVE, window_, 0};
        trackingLeave_ = TrackMouseEvent(&tme) != FALSE;
    }
    int newCand = -1;
    bool newStar = false;
    int newBtn = -1;
    for (size_t i = 0; i < hitItems_.size(); ++i) {
        if (containsPoint(hitItems_[i].card, dipX, dipY)) {
            newCand = static_cast<int>(i);
            newStar = hitItems_[i].pinnable && containsPoint(hitItems_[i].star, dipX, dipY);
            break;
        }
    }
    if (newCand < 0) {
        for (size_t i = 0; i < hitButtons_.size(); ++i) {
            if (hitButtons_[i].enabled && containsPoint(hitButtons_[i].rect, dipX, dipY)) {
                newBtn = static_cast<int>(i);
                break;
            }
        }
    }
    if (newCand != hoverCandidate_ || newStar != hoverStar_ || newBtn != hoverButton_) {
        hoverCandidate_ = newCand;
        hoverStar_ = newStar;
        hoverButton_ = newBtn;
        InvalidateRect(window_, nullptr, FALSE);
    }
}

void CandidateWindow::onMouseLeave() noexcept {
    trackingLeave_ = false;
    if (hoverCandidate_ != -1 || hoverStar_ || hoverButton_ != -1) {
        hoverCandidate_ = -1;
        hoverStar_ = false;
        hoverButton_ = -1;
        InvalidateRect(window_, nullptr, FALSE);
    }
}

void CandidateWindow::onClick(float dipX, float dipY) noexcept {
    if (!action || !count()) return;
    for (const auto& item : hitItems_) {
        if (containsPoint(item.card, dipX, dipY)) {
            const bool pinClick = item.pinnable && containsPoint(item.star, dipX, dipY);
            action(pinClick ? CandidateAction::Pin : CandidateAction::Select, item.index);
            return;
        }
    }
    for (const auto& btn : hitButtons_) {
        if (btn.enabled && containsPoint(btn.rect, dipX, dipY)) {
            action(btn.command, output.selected);
            return;
        }
    }
}

void CandidateWindow::onWheel(short delta) noexcept {
    if (!action || !count() || delta == 0) return;
    action(delta > 0 ? CandidateAction::PageBack : CandidateAction::PageForward, output.selected);
}

LRESULT CALLBACK CandidateWindow::windowProc(HWND window, UINT message, WPARAM w, LPARAM l) noexcept {
    auto* self = reinterpret_cast<CandidateWindow*>(GetWindowLongPtrW(window, GWLP_USERDATA));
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
                const float scale = 96.0f / static_cast<float>(self->dpi_ ? self->dpi_ : 96u);
                self->onMouseMove(GET_X_LPARAM(l) * scale, GET_Y_LPARAM(l) * scale);
                return 0;
            }
            case WM_MOUSELEAVE:
                self->onMouseLeave();
                return 0;
            case WM_LBUTTONUP: {
                const float scale = 96.0f / static_cast<float>(self->dpi_ ? self->dpi_ : 96u);
                self->onClick(GET_X_LPARAM(l) * scale, GET_Y_LPARAM(l) * scale);
                return 0;
            }
            case WM_MOUSEWHEEL:
                self->onWheel(GET_WHEEL_DELTA_WPARAM(w));
                return 0;
            case WM_SETTINGCHANGE:
                InvalidateRect(window, nullptr, FALSE);
                return 0;
            case WM_NCDESTROY:
                self->discardDeviceResources();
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
