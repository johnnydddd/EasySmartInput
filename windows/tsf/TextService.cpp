#include "Service.h"
#include "FieldAccess.h"
#include "KeyEditSession.h"
#include "Engine.h"
#include <shlobj.h>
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

std::filesystem::path userDirectory() {
    PWSTR local = nullptr;
    winrt::check_hresult(SHGetKnownFolderPath(FOLDERID_LocalAppData, 0, nullptr, &local));
    std::unique_ptr<wchar_t, decltype(&CoTaskMemFree)> holder(local, CoTaskMemFree);
    auto path = std::filesystem::path(local) / L"EasySmartInput";
    std::filesystem::create_directories(path);
    return path;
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
    bool secure_ = false;

    void reset() noexcept {
        gate_.blur();
        composition_.Reset();
        context_.Reset();
        engine_.reset();
        original_.clear();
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

    bool apply(ITfContext* context, TfEditCookie cookie, const InputGate::Edit& edit, Stroke key) {
        TF_SELECTION selection{};
        ULONG fetched = 0;
        if (context->GetSelection(cookie, TF_DEFAULT_SELECTION, 1, &selection, &fetched) != S_OK ||
            !fetched || !selection.range) return false;
        ComPtr<ITfRange> range;
        range.Attach(selection.range);
        if (inspectField(context, range.Get(), cookie) != Field::Editable || !edit.current()) return false;
        auto composition = composition_;
        if (composition) {
            ComPtr<ITfRange> marked;
            winrt::check_hresult(composition->GetRange(&marked));
            LONG difference = 0;
            winrt::check_hresult(range->CompareStart(cookie, marked.Get(), TF_ANCHOR_END, &difference));
            BOOL empty = FALSE;
            winrt::check_hresult(range->IsEmpty(cookie, &empty));
            if (difference || !empty) {
                finish();
                return false;
            }
            range = marked;
        }
        if (!edit.current()) return false;
        if (!engine_) engine_ = std::make_unique<Engine>(modulePath().parent_path() / L"resources", userDirectory());
        auto output = engine_->key(key.kind, key.character, key.shift);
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
        if (!cancel) range->Collapse(cookie, TF_ANCHOR_END);
        TF_SELECTION caret{range.Get(), {TF_AE_NONE, FALSE}};
        if (edit.current()) context->SetSelection(cookie, 1, &caret);
        if (composition && !output.composing && edit.current()) {
            composition_.Reset();
            original_.clear();
            composition->EndComposition(cookie);
        }
        return output.handled;
    }

public:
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
        finish();
        ComPtr<ITfKeystrokeMgr> keys;
        ComPtr<ITfSource> source;
        if (manager_ && SUCCEEDED(manager_.As(&keys))) keys->UnadviseKeyEventSink(client_);
        if (manager_ && SUCCEEDED(manager_.As(&source))) source->UnadviseSink(subscription_);
        subscription_ = TF_INVALID_COOKIE;
        manager_.Reset();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnTestKeyDown(ITfContext* context, WPARAM vk, LPARAM, BOOL* eaten) noexcept override {
        if (!eaten) return E_POINTER;
        *eaten = manager_ && !secure_ && context && translate(vk, context == context_.Get() && composition_).has_value();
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
            auto key = translate(vk, composition_ != nullptr);
            if (!key) return S_OK;
            const HRESULT hr = KeyEditSession::dispatch(context, client_, gate_, key->state,
                [&](TfEditCookie cookie, const InputGate::Edit& edit) {
                    return apply(context, cookie, edit, *key);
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
