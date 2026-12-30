#include "../tsf/KeyEditSession.h"
#include "../tsf/FieldAccess.h"
#include <cassert>

struct MockContext {
    HRESULT request = S_OK;
    HRESULT lock = S_OK;
    esi::InputGate* loseFocus = nullptr;

    HRESULT RequestEditSession(TfClientId, ITfEditSession* session, DWORD flags, HRESULT* result) {
        assert(flags == (TF_ES_SYNC | TF_ES_READWRITE));
        if (FAILED(request)) return request;
        if (loseFocus) loseFocus->blur();
        *result = FAILED(lock) ? lock : session->DoEditSession(42);
        return S_OK;
    }
};

int main() {
    using namespace esi;
    const InputScope ordinary[] = {IS_DEFAULT};
    const InputScope sensitive[] = {IS_DEFAULT, IS_PASSWORD};
    const InputScope privateField[] = {IS_PRIVATE};
    const InputScope numericOnly[] = {IS_DIGITS};
    // 無 InputScope 的一般視窗須視為可編輯（防止封鎖真實桌面應用程式）
    assert(classifyScopes(nullptr, 0) == Field::Editable);
    assert(classifyScopes(ordinary, 1) == Field::Editable);
    assert(classifyScopes(sensitive, 2) == Field::Password);
    assert(classifyScopes(privateField, 1) == Field::Password);
    assert(classifyScopes(numericOnly, 1) == Field::ReadOnly);
    InputGate gate;
    gate.focus(Field::Editable);
    int calls = 0;
    BOOL eaten = TRUE;
    const KeyState key{Key::Printable};
    MockContext context;
    auto dispatch = [&] {
        return KeyEditSession::dispatch(&context, 1, gate, key,
            [&](TfEditCookie cookie, const InputGate::Edit& edit) {
                assert(cookie == 42 && edit.current() && !gate.test(key));
                ++calls;
                return true;
            }, &eaten);
    };
    context.request = TF_E_DISCONNECTED;
    assert(dispatch() == TF_E_DISCONNECTED && !eaten && calls == 0);
    context.request = S_OK;
    for (HRESULT failure : {TF_E_SYNCHRONOUS, TS_E_READONLY}) {
        context.lock = failure;
        assert(dispatch() == failure && !eaten && calls == 0);
    }
    context.lock = S_OK;
    context.loseFocus = &gate;
    assert(dispatch() == S_FALSE && !eaten && calls == 0);
    context.loseFocus = nullptr;
    gate.focus(Field::Editable);
    assert(dispatch() == S_OK && eaten && calls == 1);
}
