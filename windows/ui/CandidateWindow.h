#pragma once
#include "../tsf/Engine.h"
#include "../tsf/Service.h"
#include <functional>

namespace esi {
enum class CandidateAction { Select, Highlight, Pin, PageBack, PageForward, Expand, Cancel };

class CandidateWindow {
    HWND window_ = nullptr;
    WNDPROC original_ = nullptr;
    DWORD elementId_ = TF_INVALID_COOKIE;
    ComPtr<ITfUIElementMgr> manager_;
    ComPtr<ITfCandidateListUIElementBehavior> element_;
    BOOL nativeAllowed_ = TRUE;
    bool uiOnly_ = false;
    int width_ = 0, height_ = 0, rowHeight_ = 0, toolbarHeight_ = 0;
    bool hostVisible_ = true;
    static LRESULT CALLBACK windowProc(HWND, UINT, WPARAM, LPARAM) noexcept;
    void paint();
    void click(int x, int y);
public:
    std::function<void(CandidateAction, UINT)> action;
    Output output;
    UINT rows = 8;
    UINT columns = 1;
    UINT pageSize() const { return rows * columns; }
    UINT start() const { return output.selected / pageSize() * pageSize(); }
    UINT count() const { return static_cast<UINT>(output.candidates.size()); }
    ~CandidateWindow() { clear(); }
    void clear() noexcept;
    void show(bool visible) noexcept;
    void update(ITfThreadMgr*, ITfContext*, ITfRange*, TfEditCookie, bool);
};
}
