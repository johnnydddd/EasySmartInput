#pragma once
#include "../tsf/HostClient.h"
#include "../tsf/Service.h"
#include "FluentTheme.h"
#include <functional>
#include <vector>

namespace esi {
enum class CandidateAction { Select, Highlight, Pin, PageBack, PageForward, Expand, Cancel };

// Windows 11 Fluent 2 風格 Direct2D 候選視窗。
// 支援垂直單欄、垂直四欄展開、水平單列、自訂字體大小、彩色 Emoji、
// 自動深淺色與系統強調色、滑鼠懸停／滾輪翻頁／星號置頂，並保留 TSF UIElement 降級。
class CandidateWindow {
    struct HitItem {
        D2D1_RECT_F card{};
        D2D1_RECT_F star{};
        UINT index = 0;
        bool pinnable = false;
    };
    struct HitButton {
        D2D1_RECT_F rect{};
        CandidateAction command = CandidateAction::Cancel;
        bool enabled = true;
    };

    HWND window_ = nullptr;
    ComPtr<ID2D1HwndRenderTarget> target_;
    DWORD elementId_ = TF_INVALID_COOKIE;
    ComPtr<ITfUIElementMgr> manager_;
    ComPtr<ITfCandidateListUIElementBehavior> element_;
    BOOL nativeAllowed_ = TRUE;
    bool uiOnly_ = false;
    bool hostVisible_ = true;
    bool trackingLeave_ = false;
    UINT dpi_ = 96;
    float widthDip_ = 0.0f;
    float heightDip_ = 0.0f;
    int hoverCandidate_ = -1;
    bool hoverStar_ = false;
    int hoverButton_ = -1;
    RECT lastAnchor_{};
    std::vector<HitItem> hitItems_;
    std::vector<HitButton> hitButtons_;

    static LRESULT CALLBACK windowProc(HWND, UINT, WPARAM, LPARAM) noexcept;
    bool ensureWindow(HWND owner) noexcept;
    bool ensureRenderTarget() noexcept;
    void discardDeviceResources() noexcept;
    void computeLayout(const ui::FluentPalette& palette) noexcept;
    void paint() noexcept;
    void onMouseMove(float dipX, float dipY) noexcept;
    void onMouseLeave() noexcept;
    void onClick(float dipX, float dipY) noexcept;
    void onWheel(short delta) noexcept;

public:
    std::function<void(CandidateAction, UINT)> action;
    Output output;
    UINT rows = 8;
    UINT columns = 1;
    UINT fontSizePt = 15;
    bool horizontal = false;

    UINT effectiveColumns() const noexcept { return horizontal ? 1u : columns; }
    UINT pageSize() const noexcept { return rows * effectiveColumns(); }
    UINT start() const noexcept {
        const UINT size = pageSize();
        return size ? (output.selected / size * size) : 0;
    }
    UINT count() const noexcept { return static_cast<UINT>(output.candidates.size()); }

    ~CandidateWindow();
    void clear() noexcept;
    void hide() noexcept;
    void show(bool visible) noexcept;
    void resetAnchor() noexcept { lastAnchor_ = {}; }
    void update(ITfThreadMgr*, ITfContext*, ITfRange*, TfEditCookie, bool);
};

} // namespace esi
