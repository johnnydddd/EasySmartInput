#include "Service.h"
#include "FieldAccess.h"
#include "KeyEditSession.h"
#include "Engine.h"
#include "LocalAI.h"
#include "../ui/CandidateWindow.h"
#include <optional>

namespace esi {
namespace {
struct Stroke {
    KeyState state;
    const wchar_t* kind;
    wchar_t character;
    bool shift;
};

bool down(int key) { return (GetKeyState(key) & 0x8000) != 0; }

std::optional<Stroke> translate(WPARAM vk, bool composing) {
    if (down(VK_CONTROL) || down(VK_MENU) || down(VK_LWIN) || down(VK_RWIN)) return {};
    const bool shift = down(VK_SHIFT);
    if (composing) {
        const KeyState editing{Key::Editing, true};
        switch (vk) {
            case VK_SPACE: return Stroke{editing, L"space", 0, shift};
            case VK_BACK: return Stroke{editing, L"backspace", 0, shift};
            case VK_RETURN: return Stroke{editing, L"enter", 0, shift};
            case VK_ESCAPE: return Stroke{editing, L"escape", 0, shift};
            case VK_LEFT: return Stroke{editing, L"left", 0, shift};
            case VK_RIGHT: return Stroke{editing, L"right", 0, shift};
            case VK_UP: return Stroke{editing, L"up", 0, shift};
            case VK_DOWN: return Stroke{editing, L"down", 0, shift};
            case VK_HOME: return Stroke{editing, L"home", 0, shift};
            case VK_END: return Stroke{editing, L"end", 0, shift};
            case VK_DELETE: return Stroke{editing, L"forward_delete", 0, shift};
            case VK_PRIOR: return Stroke{editing, L"page_up", 0, shift};
            case VK_NEXT: return Stroke{editing, L"page_down", 0, shift};
            case VK_TAB: return Stroke{editing, L"tab", 0, shift};
        }
    }
    if (vk >= 'A' && vk <= 'Z') {
        return Stroke{{Key::Printable}, L"character", static_cast<wchar_t>(vk + (shift ? 0 : 32)), shift};
    }
    constexpr UINT codes[] = {'0','1','2','3','4','5','6','7','8','9',VK_OEM_MINUS,
        VK_OEM_PLUS,VK_OEM_1,VK_OEM_2,VK_OEM_3,VK_OEM_4,VK_OEM_5,VK_OEM_6,VK_OEM_7,VK_OEM_COMMA,VK_OEM_PERIOD};
    constexpr wchar_t plain[] = LR"(0123456789-=;/`[\]',.)";
    constexpr wchar_t shifted[] = LR"()!@#$%^&*(_+:?~{|}"<>)";
    static_assert(ARRAYSIZE(codes) + 1 == ARRAYSIZE(plain) && ARRAYSIZE(plain) == ARRAYSIZE(shifted));
    for (size_t i = 0; i < ARRAYSIZE(codes); ++i) {
        if (vk == codes[i]) return Stroke{{Key::Printable}, shift ? L"literal" : L"character",
                                         shift ? shifted[i] : plain[i], shift};
    }
    return {};
}


}

class TextService final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>,
    Microsoft::WRL::ChainInterfaces<ITfTextInputProcessorEx, ITfTextInputProcessor>,
    ITfKeyEventSink, ITfCompositionSink, ITfThreadMgrEventSink> {
    TfClientId client_ = TF_CLIENTID_NULL;
    DWORD subscription_ = TF_INVALID_COOKIE;
    ComPtr<ITfThreadMgr> manager_;
    ComPtr<ITfContext> context_;
    ComPtr<ITfComposition> composition_;
    std::unique_ptr<Engine> engine_;
    InputGate gate_;
    std::wstring original_;
    std::wstring rendered_;
    bool secure_ = false;
    bool uiOnly_ = false;
    ComPtr<ITfRange> caret_;
    CandidateWindow panel_;

    LocalAI ai_;
    bool aiEnabled_ = false;

    bool aiAccess(ITfContext* context, TfEditCookie cookie, const InputGate::Edit& edit) {
        if (!edit.current() || !engine_ || !composition_ || !caret_ || panel_.count() || secure_)
            return false;
        TF_SELECTION selection{};
        ULONG fetched = 0;
        if (context->GetSelection(cookie, TF_DEFAULT_SELECTION, 1, &selection, &fetched) != S_OK ||
            !fetched || !selection.range) return false;
        ComPtr<ITfRange> range;
        range.Attach(selection.range);
        LONG start = 0, end = 0;
        auto caret = caret_;
        if (!caret || !edit.current() ||
            FAILED(range->CompareStart(cookie, caret.Get(), TF_ANCHOR_START, &start)) ||
            FAILED(range->CompareEnd(cookie, caret.Get(), TF_ANCHOR_END, &end)) ||
            start || end || inspectField(context, range.Get(), cookie) != Field::Editable ||
            !edit.current()) return false;
        const auto prefs = engine_->send(event(L"get_preferences")).GetNamedObject(L"preferences");
        return prefs.GetNamedBoolean(L"ai_candidate_ranking_enabled") && edit.current();
    }

    std::optional<json::JsonObject> requestAi(unsigned phase) {
        auto context = context_;
        std::optional<json::JsonObject> result;
        if (!context) return result;
        BOOL ignored = FALSE;
        KeyEditSession::dispatch(context.Get(), client_, gate_, {Key::Editing, true},
            [&](TfEditCookie cookie, const InputGate::Edit& edit) {
                if (!aiAccess(context.Get(), cookie, edit)) { ai_.cancel(); return false; }
                const bool punctuation = phase == 2;
                auto query = event(punctuation ? L"get_ai_punctuation_request" :
                    phase == 0 ? L"get_ai_request" : L"get_ai_backward_request");
                if (phase == 1) query.SetNamedValue(L"index", json::JsonValue::CreateNumberValue(1));
                const auto response = engine_->send(query, true);
                const auto field = punctuation ? L"ai_punctuation_request" : L"ai_ranking_request";
                if (!isValue(response, field, json::JsonValueType::Object)) return false;
                result = response.GetNamedObject(field);
                result->SetNamedValue(L"task", json::JsonValue::CreateStringValue(punctuation ? L"punctuate" : L"rank"));
                return true;
            }, &ignored);
        return result;
    }

    void deliverAi(const json::JsonObject& operation) {
        auto context = context_;
        if (!context) return;
        BOOL ignored = FALSE;
        KeyEditSession::dispatch(context.Get(), client_, gate_, {Key::Editing, true},
            [&](TfEditCookie cookie, const InputGate::Edit& edit) {
                if (!aiAccess(context.Get(), cookie, edit)) { ai_.cancel(); return false; }
                if (operation.GetNamedString(L"type") == L"apply_ai_punctuation") {
                    engine_->send(operation, true);
                    return true;
                }
                return apply(context.Get(), cookie, edit, operation, true);
            }, &ignored);
    }

    json::JsonObject candidateEvent(CandidateAction action, UINT index) {
        if (action == CandidateAction::Cancel) return Engine::key(L"escape");
        if (action == CandidateAction::Expand) {
            panel_.columns = panel_.columns == 1 && panel_.count() > panel_.rows ? 4 : 1;
        } else if (action == CandidateAction::PageBack) {
            index = index >= panel_.pageSize() ? index - panel_.pageSize() : 0;
        } else if (action == CandidateAction::PageForward) {
            index = std::min(index + panel_.pageSize(), panel_.count()-1);
        }
        if (action == CandidateAction::Pin) {
            const auto& term = panel_.output.candidates.at(index);
            auto pin = event(L"set_pinned_candidate");
            pin.SetNamedValue(L"reading", json::JsonValue::CreateStringValue(panel_.output.reading));
            pin.SetNamedValue(L"text", json::JsonValue::CreateStringValue(term.text));
            pin.SetNamedValue(L"pinned", json::JsonValue::CreateBooleanValue(!term.pinned));
            return pin;
        }
        auto select = event(action == CandidateAction::Select ? L"select_candidate" : L"highlight_candidate");
        select.SetNamedValue(L"index", json::JsonValue::CreateNumberValue(index));
        return select;
    }

    void candidate(CandidateAction action, UINT index) {
        auto context = context_;
        if (!context || !panel_.count() || index >= panel_.count()) return;
        BOOL ignored = FALSE;
        const HRESULT hr = KeyEditSession::dispatch(context.Get(), client_, gate_,
            {Key::CandidateNavigation, true, true}, [&](TfEditCookie cookie, const InputGate::Edit& edit) {
                return apply(context.Get(), cookie, edit, candidateEvent(action, index));
            }, &ignored);
        if (FAILED(hr) && panel_.count()) {
            panel_.output.error = L"暫時無法修改，請再試一次";
        }
    }

    json::JsonObject operationForKey(WPARAM vk, Stroke stroke) {
        const auto count = panel_.count();
        if (count && !stroke.shift) {
            const auto index = panel_.output.selected;
            if (vk == VK_PRIOR || vk == VK_NEXT)
                return candidateEvent(vk == VK_PRIOR ? CandidateAction::PageBack : CandidateAction::PageForward, index);
            if (vk == VK_RIGHT) {
                if (panel_.columns == 1 && count > panel_.rows)
                    return candidateEvent(CandidateAction::Expand, index);
                if (panel_.columns > 1) {
                    const auto next = index + panel_.rows;
                    return candidateEvent(CandidateAction::Highlight,
                        next < panel_.start() + panel_.pageSize() && next < count ? next : index);
                }
            }
            if (vk == VK_LEFT && panel_.columns > 1)
                return candidateEvent(index-panel_.start() < panel_.rows ?
                    CandidateAction::Expand : CandidateAction::Highlight,
                    index-panel_.start() < panel_.rows ? index : index-panel_.rows);
            if ((vk >= '1' && vk <= '9') || (vk >= VK_NUMPAD1 && vk <= VK_NUMPAD9)) {
                const auto digit = static_cast<UINT>(vk - (vk >= VK_NUMPAD1 ? VK_NUMPAD1 : '1'));
                const auto target = index / panel_.rows * panel_.rows + digit;
                if (digit < panel_.rows && target < count)
                    return candidateEvent(CandidateAction::Select, target);
                return candidateEvent(CandidateAction::Highlight, index);
            }
        }
        return Engine::key(stroke.kind, stroke.character, stroke.shift);
    }

    void reset() noexcept {
        gate_.blur();
        ai_.cancel();
        aiEnabled_ = false;
        panel_.clear();
        caret_.Reset();
        composition_.Reset();
        context_.Reset();
        engine_.reset();
        original_.clear();
        rendered_.clear();
    }

    void finish() noexcept {
        auto context = context_;
        auto composition = composition_;
        reset();
        if (!context || !composition) return;
        try {
            InputGate cleanup;
            cleanup.focus(Field::Editable);
            BOOL ignored = FALSE;
            KeyEditSession::dispatch(context.Get(), client_, cleanup, {Key::Editing, true},
                [composition](TfEditCookie cookie, const InputGate::Edit&) {
                    return SUCCEEDED(composition->EndComposition(cookie));
                }, &ignored);
        } catch (...) {}
    }

    bool apply(ITfContext* context, TfEditCookie cookie, const InputGate::Edit& edit, const json::JsonObject& operation, bool fromAi = false) {
        if (!fromAi) ai_.cancel();
        TF_SELECTION selection{};
        ULONG fetched = 0;
        if (context->GetSelection(cookie, TF_DEFAULT_SELECTION, 1, &selection, &fetched) != S_OK ||
            !fetched || !selection.range) return false;
        ComPtr<ITfRange> range;
        range.Attach(selection.range);
        if (inspectField(context, range.Get(), cookie) != Field::Editable || !edit.current()) {
            if (edit.current()) finish();
            return false;
        }
        auto composition = composition_;
        if (composition) {
            ComPtr<ITfRange> marked;
            winrt::check_hresult(composition->GetRange(&marked));
            LONG startDifference = 0, endDifference = 0;
            winrt::check_hresult(range->CompareStart(cookie, caret_ ? caret_.Get() : marked.Get(),
                                                    caret_ ? TF_ANCHOR_START : TF_ANCHOR_END, &startDifference));
            winrt::check_hresult(range->CompareEnd(cookie, caret_ ? caret_.Get() : marked.Get(),
                                                  TF_ANCHOR_END, &endDifference));
            if (startDifference || endDifference) {
                reset();
                composition->EndComposition(cookie);
                return false;
            }
            range = marked;
        }
        if (!edit.current()) return false;
        if (!engine_) engine_ = std::make_unique<Engine>(modulePath().parent_path() / L"resources", userDirectory());
        if (!composition) {
            const auto prefs = engine_->send(event(L"get_preferences")).GetNamedObject(L"preferences");
            aiEnabled_ = prefs.GetNamedBoolean(L"ai_candidate_ranking_enabled");
            panel_.rows = std::clamp(static_cast<UINT>(prefs.GetNamedNumber(L"candidate_page_size")), 3u, 12u);
        }
        auto output = engine_->apply(operation);
        if (fromAi && output.composing && output.text == rendered_) return true;
        if (!output.handled && output.text.empty()) return false;
        if (!composition && output.composing) {
            wchar_t saved[4097];
            ULONG length = 0;
            winrt::check_hresult(range->GetText(cookie, 0, saved, ARRAYSIZE(saved), &length));
            if (length == ARRAYSIZE(saved)) { reset(); return false; }
            original_.assign(saved, length);
            ComPtr<ITfContextComposition> owner;
            winrt::check_hresult(context->QueryInterface(IID_PPV_ARGS(&owner)));
            if (!edit.current()) return false;
            winrt::check_hresult(owner->StartComposition(cookie, range.Get(), this, &composition));
            if (!composition || !edit.current()) {
                if (composition) composition->EndComposition(cookie);
                reset();
                return false;
            }
            composition_ = composition;
            range.Reset();
            winrt::check_hresult(composition->GetRange(&range));
        }
        if (!edit.current()) return false;
        const bool cancel = composition && !output.composing && output.text.empty();
        const auto& text = cancel ? original_ : output.text;
        winrt::check_hresult(range->SetText(cookie, 0, text.data(), static_cast<LONG>(text.size())));
        if (!edit.current()) return output.handled;
        rendered_ = output.composing ? output.text : std::wstring{};
        if (!cancel) {
            if (output.composing) {
                range->Collapse(cookie, TF_ANCHOR_START);
                LONG shifted = 0;
                range->ShiftEnd(cookie, static_cast<LONG>(output.caret), &shifted, nullptr);
                range->ShiftStart(cookie, static_cast<LONG>(output.selectionStart), &shifted, nullptr);
            } else {
                range->Collapse(cookie, TF_ANCHOR_END);
            }
        }
        TF_SELECTION caret{range.Get(), {output.composing && output.selectionStart != output.caret ? TF_AE_END : TF_AE_NONE, FALSE}};
        if (edit.current()) context->SetSelection(cookie, 1, &caret);
        if (edit.current()) {
            if (composition && !output.composing) {
                composition_.Reset();
                caret_.Reset();
                original_.clear();
                composition->EndComposition(cookie);
            } else if (output.composing) {
                caret_ = range;
            }
            if (edit.current()) {
                const bool handled = output.handled;
                const bool schedule = !fromAi && handled && output.composing && output.candidates.empty() &&
                    operation.GetNamedString(L"type") == L"key" &&
                    (operation.GetNamedString(L"key") == L"character" || operation.GetNamedString(L"key") == L"space");
                panel_.output = std::move(output);
                try {
                    auto manager = manager_;
                    if (manager) panel_.update(manager.Get(), context, range.Get(), cookie, uiOnly_);
                } catch (...) { panel_.clear(); }
                if (edit.current() && aiEnabled_ && schedule) ai_.schedule();
                return handled;
            }
        }
        return output.handled;
    }

public:
    TextService() {
        panel_.action = [this](CandidateAction action, UINT index) { candidate(action, index); };
        ai_.request = [this](unsigned phase) { return requestAi(phase); };
        ai_.deliver = [this](const json::JsonObject& result) { deliverAi(result); };
    }

    HRESULT STDMETHODCALLTYPE Activate(ITfThreadMgr* manager, TfClientId client) noexcept override {
        return ActivateEx(manager, client, 0);
    }
    HRESULT STDMETHODCALLTYPE ActivateEx(ITfThreadMgr* manager, TfClientId client, DWORD flags) noexcept override {
        if (!manager || manager_) return E_INVALIDARG;
        ComPtr<ITfSource> source;
        ComPtr<ITfKeystrokeMgr> keys;
        if (FAILED(manager->QueryInterface(IID_PPV_ARGS(&source))) ||
            FAILED(manager->QueryInterface(IID_PPV_ARGS(&keys)))) return E_NOINTERFACE;
        client_ = client;
        secure_ = (flags & TF_TMAE_SECUREMODE) != 0;
        uiOnly_ = (flags & TF_TMAE_UIELEMENTENABLEDONLY) != 0;
        manager_ = manager;
        HRESULT hr = source->AdviseSink(IID_ITfThreadMgrEventSink,
            static_cast<ITfThreadMgrEventSink*>(this), &subscription_);
        if (SUCCEEDED(hr)) hr = keys->AdviseKeyEventSink(client, this, TRUE);
        if (FAILED(hr)) {
            if (subscription_ != TF_INVALID_COOKIE) source->UnadviseSink(subscription_);
            subscription_ = TF_INVALID_COOKIE;
            manager_.Reset();
        }
        return hr;
    }
    HRESULT STDMETHODCALLTYPE Deactivate() noexcept override {
        ai_.close();
        finish();
        ComPtr<ITfKeystrokeMgr> keys;
        ComPtr<ITfSource> source;
        if (manager_ && SUCCEEDED(manager_.As(&keys))) keys->UnadviseKeyEventSink(client_);
        if (manager_ && SUCCEEDED(manager_.As(&source))) source->UnadviseSink(subscription_);
        subscription_ = TF_INVALID_COOKIE;
        manager_.Reset();
        return S_OK;
    }
    std::optional<Stroke> keyForContext(ITfContext* context, WPARAM vk) const {
        if (context == context_.Get() && panel_.count() && vk >= VK_NUMPAD1 && vk <= VK_NUMPAD9 &&
            !down(VK_CONTROL) && !down(VK_MENU) && !down(VK_LWIN) && !down(VK_RWIN) && !down(VK_SHIFT))
            return Stroke{{Key::CandidateNavigation, true, true}, L"character", 0, false};
        return translate(vk, context == context_.Get() && composition_);
    }

    HRESULT STDMETHODCALLTYPE OnTestKeyDown(ITfContext* context, WPARAM vk, LPARAM, BOOL* eaten) noexcept override {
        if (!eaten) return E_POINTER;
        *eaten = manager_ && !secure_ && context && keyForContext(context, vk).has_value();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnKeyDown(ITfContext* context, WPARAM vk, LPARAM, BOOL* eaten) noexcept override {
        if (!eaten) return E_POINTER;
        *eaten = FALSE;
        if (!manager_ || secure_ || !context) return S_OK;
        try {
            if (context != context_.Get()) {
                finish();
                gate_.focus(Field::Editable);
                context_ = context;
            }
            auto key = keyForContext(context, vk);
            if (!key) return S_OK;
            const HRESULT hr = KeyEditSession::dispatch(context, client_, gate_, key->state,
                [&](TfEditCookie cookie, const InputGate::Edit& edit) {
                    return apply(context, cookie, edit, operationForKey(vk, *key));
                }, eaten);
            if (FAILED(hr)) finish();
        } catch (...) { finish(); }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnCompositionTerminated(TfEditCookie, ITfComposition* composition) noexcept override {
        if (composition == composition_.Get()) reset();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnSetFocus(BOOL active) noexcept override { if (!active) finish(); return S_OK; }
    HRESULT STDMETHODCALLTYPE OnSetFocus(ITfDocumentMgr*, ITfDocumentMgr*) noexcept override { finish(); return S_OK; }
    HRESULT STDMETHODCALLTYPE OnInitDocumentMgr(ITfDocumentMgr*) noexcept override { return S_OK; }
    HRESULT STDMETHODCALLTYPE OnUninitDocumentMgr(ITfDocumentMgr*) noexcept override { return S_OK; }
    HRESULT STDMETHODCALLTYPE OnPushContext(ITfContext*) noexcept override { finish(); return S_OK; }
    HRESULT STDMETHODCALLTYPE OnPopContext(ITfContext* context) noexcept override {
        if (context == context_.Get()) finish();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnTestKeyUp(ITfContext*, WPARAM, LPARAM, BOOL* eaten) noexcept override {
        if (!eaten) return E_POINTER;
        *eaten = FALSE;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnKeyUp(ITfContext* c, WPARAM v, LPARAM l, BOOL* e) noexcept override {
        return OnTestKeyUp(c, v, l, e);
    }
    HRESULT STDMETHODCALLTYPE OnPreservedKey(ITfContext*, REFGUID, BOOL* eaten) noexcept override {
        return OnTestKeyUp(nullptr, 0, 0, eaten);
    }
};

HRESULT createService(REFIID iid, void** result) noexcept {
    auto service = Microsoft::WRL::Make<TextService>();
    return service ? service->QueryInterface(iid, result) : E_OUTOFMEMORY;
}
}
