#include "CandidateWindow.h"
#include <windowsx.h>

namespace esi {
namespace {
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
        for (UINT i = 1; i < count; ++i) if (indices[i] <= indices[i-1]) return E_INVALIDARG;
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
}

void CandidateWindow::clear() noexcept {
    if (window_) DestroyWindow(window_);
    window_ = nullptr;
    output = {};
    columns = 1;
    hostVisible_ = true;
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
                    ComPtr<ITfUIElementMgr> ui;
                    if (SUCCEEDED(manager->QueryInterface(IID_PPV_ARGS(&ui)))) ui->EndUIElement(id);
                    return;
                }
            } else {
                element->owner = nullptr;
                element_.Reset();
            }
        }
    } else if (manager_ && elementId_ != TF_INVALID_COOKIE) {
        auto ui = manager_;
        ui->UpdateUIElement(elementId_);
    }
    if (!count()) return;
    RECT anchor{};
    BOOL clipped{};
    ComPtr<ITfContextView> view;
    HWND host = nullptr;
    if (uiOnly_ || !hostVisible_ || (element_ && !nativeAllowed_) ||
        FAILED(context->GetActiveView(&view)) || FAILED(view->GetTextExt(cookie, caret, &anchor, &clipped)) ||
        clipped || anchor.bottom < anchor.top || (!anchor.left && !anchor.top && !anchor.right && !anchor.bottom)) {
        if (window_) ShowWindow(window_, SW_HIDE);
        return;
    }
    view->GetWnd(&host);
    const UINT dpi = host ? GetDpiForWindow(host) : 96;
    const auto scale = [&](int value) { return MulDiv(value, static_cast<int>(dpi ? dpi : 96), 96); };
    rowHeight_ = scale(32);
    toolbarHeight_ = scale(32);
    const int footer = toolbarHeight_ + (output.error.empty() ? 0 : scale(28));
    MONITORINFO monitor{sizeof(MONITORINFO)};
    if (!GetMonitorInfoW(MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST), &monitor)) return;
    width_ = std::min(scale(166) * static_cast<int>(columns), static_cast<int>(monitor.rcWork.right-monitor.rcWork.left));
    height_ = rowHeight_ * static_cast<int>(std::min(rows, count()-start())) + footer;
    const int x = std::clamp(anchor.left, monitor.rcWork.left, monitor.rcWork.right - width_);
    const int bottom = monitor.rcWork.bottom - height_;
    const int y = std::max<int>(monitor.rcWork.top, anchor.bottom <= bottom ? anchor.bottom :
                               std::min<int>(anchor.top-height_, bottom));
    if (!window_) {
        window_ = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            L"STATIC", L"EasySmartInput 候選字", WS_POPUP | WS_BORDER, x, y, width_, height_,
            host, nullptr, nullptr, nullptr);
        if (!window_) return;
        SetWindowLongPtrW(window_, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(this));
        original_ = reinterpret_cast<WNDPROC>(SetWindowLongPtrW(window_, GWLP_WNDPROC,
            reinterpret_cast<LONG_PTR>(windowProc)));
    }
    SetWindowPos(window_, HWND_TOPMOST, x, y, width_, height_, SWP_SHOWWINDOW | SWP_NOACTIVATE);
    InvalidateRect(window_, nullptr, TRUE);
}

LRESULT CALLBACK CandidateWindow::windowProc(HWND window, UINT message, WPARAM w, LPARAM l) noexcept {
    auto self = reinterpret_cast<CandidateWindow*>(GetWindowLongPtrW(window, GWLP_USERDATA));
    if (!self) return DefWindowProcW(window, message, w, l);
    try {
        if (message == WM_MOUSEACTIVATE) return MA_NOACTIVATE;
        if (message == WM_PAINT) { self->paint(); return 0; }
        if (message == WM_LBUTTONUP) { self->click(GET_X_LPARAM(l), GET_Y_LPARAM(l)); return 0; }
        if (message == WM_NCDESTROY) {
            self->window_ = nullptr;
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        }
    } catch (...) { return 0; }
    return CallWindowProcW(self->original_, window, message, w, l);
}

void CandidateWindow::paint() {
    PAINTSTRUCT paint{};
    const auto dc = BeginPaint(window_, &paint);
    RECT client{};
    GetClientRect(window_, &client);
    FillRect(dc, &client, GetSysColorBrush(COLOR_WINDOW));
    LOGFONTW font{};
    font.lfHeight = -rowHeight_ * 57 / 100;
    lstrcpyW(font.lfFaceName, L"Microsoft JhengHei UI");
    HFONT face = CreateFontIndirectW(&font);
    const auto oldFont = face ? SelectObject(dc, face) : nullptr;
    SetBkMode(dc, TRANSPARENT);
    const int cell = width_ / static_cast<int>(columns);
    const auto visible = std::min(pageSize(), count() - start());
    for (UINT i = 0; i < visible; ++i) {
        const auto index = start() + i;
        const auto& candidate = output.candidates[index];
        const auto x = static_cast<LONG>(i / rows) * cell, y = static_cast<LONG>(i % rows) * rowHeight_;
        RECT frame{x, y, x + cell, y + rowHeight_};
        if (index == output.selected) FillRect(dc, &frame, GetSysColorBrush(COLOR_HIGHLIGHT));
        SetTextColor(dc, GetSysColor(index == output.selected ? COLOR_HIGHLIGHTTEXT : COLOR_WINDOWTEXT));
        RECT label{x + 8, y, x + cell - 27, y + rowHeight_};
        const std::wstring title = (i % rows < 9 && i / rows == (output.selected-start()) / rows
            ? std::to_wstring(i % rows + 1) + L"  " : L"") + candidate.label;
        DrawTextW(dc, title.c_str(), -1, &label, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
        if (candidate.chinese && !output.reading.empty()) {
            RECT star{x + cell - 26, y, x + cell, y + rowHeight_};
            DrawTextW(dc, candidate.pinned ? L"★" : L"☆", 1, &star, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        }
    }
    SetTextColor(dc, GetSysColor(COLOR_WINDOWTEXT));
    const auto top = static_cast<LONG>(std::min(rows, count()-start())) * rowHeight_;
    const wchar_t* controls[] = { L"上一頁", L"下一頁", columns == 1 ? L"展開" : L"收合" };
    for (int i = 0; i < 3; ++i) {
        RECT rect{width_*i/3, top, width_*(i+1)/3, top + toolbarHeight_};
        DrawTextW(dc, controls[i], -1, &rect, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }
    if (!output.error.empty()) {
        RECT error{8, top + toolbarHeight_, width_-8, height_};
        DrawTextW(dc, output.error.c_str(), -1, &error, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }
    if (face) { SelectObject(dc, oldFont); DeleteObject(face); }
    EndPaint(window_, &paint);
}

void CandidateWindow::click(int x, int y) {
    if (!action || x < 0 || y < 0 || x >= width_ || !count()) return;
    const int top = static_cast<int>(std::min(rows, count()-start())) * rowHeight_;
    if (y >= top) {
        if (y >= top + toolbarHeight_) return;
        const CandidateAction actions[] = {CandidateAction::PageBack, CandidateAction::PageForward, CandidateAction::Expand};
        action(actions[x*3/width_], output.selected);
        return;
    }
    const int cell = width_ / static_cast<int>(columns);
    if (cell <= 0 || x >= cell * static_cast<int>(columns)) return;
    const UINT index = start() + static_cast<UINT>(x/cell)*rows + static_cast<UINT>(y/rowHeight_);
    if (index >= count() || index >= start()+pageSize()) return;
    const bool star = x%cell >= cell-27 && output.candidates[index].chinese && !output.reading.empty();
    action(star ? CandidateAction::Pin : CandidateAction::Select, index);
}
}
