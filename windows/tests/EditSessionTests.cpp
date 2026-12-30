#include "../tsf/KeyEditSession.h"
#include "../tsf/FieldAccess.h"
#include <cassert>

struct MockContext {
    HRESULT request = S_OK;
    HRESULT lock = S_OK;
    HRESULT asyncFallback = TF_E_SYNCHRONOUS;
    int asyncRequests = 0;
    esi::InputGate* loseFocus = nullptr;

    HRESULT RequestEditSession(TfClientId, ITfEditSession* session, DWORD flags, HRESULT* result) {
        assert(flags == (TF_ES_SYNC | TF_ES_READWRITE) || flags == (TF_ES_ASYNCDONTCARE | TF_ES_READWRITE));
        if (FAILED(request)) return request;
        if (flags == (TF_ES_ASYNCDONTCARE | TF_ES_READWRITE)) {
            ++asyncRequests;
            *result = asyncFallback;
            return S_OK;
        }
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
    // 僅 Win32 Edit／RichEdit 類別才檢查 ES_PASSWORD，避免誤判 Qt／Dialog／自繪視窗
    assert(isEditControlClassName(L"Edit"));
    assert(isEditControlClassName(L"EDIT"));
    assert(isEditControlClassName(L"RichEdit20W"));
    assert(isEditControlClassName(L"RICHEDIT50W"));
    assert(!isEditControlClassName(L"Qt5QWindowIcon"));
    assert(!isEditControlClassName(L"Qt6QWindowIcon"));
    assert(!isEditControlClassName(L"#32770"));
    assert(!isEditControlClassName(L"Button"));
    assert(!isEditControlClassName(nullptr));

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
    // 同步鎖失敗且非同步退讓亦被拒時，應回傳失敗且不吞鍵
    for (HRESULT failure : {TF_E_SYNCHRONOUS, TS_E_READONLY}) {
        context.lock = failure;
        context.asyncFallback = failure;
        assert(dispatch() == failure && !eaten && calls == 0);
    }
    // 同步鎖回傳 TF_E_SYNCHRONOUS 但宿主接受非同步退讓（TF_S_ASYNC）時，應安全排隊並回報已處理
    context.lock = TF_E_SYNCHRONOUS;
    context.asyncFallback = TF_S_ASYNC;
    context.asyncRequests = 0;
    assert(dispatch() == TF_S_ASYNC && eaten && context.asyncRequests == 1 && calls == 0);
    // 若明確停用非同步退讓，遇 TF_E_SYNCHRONOUS 不應重送非同步請求
    context.asyncRequests = 0;
    assert(KeyEditSession::dispatch(&context, 1, gate, key,
        [&](TfEditCookie, const InputGate::Edit&) { ++calls; return true; }, &eaten, false) == TF_E_SYNCHRONOUS &&
        !eaten && context.asyncRequests == 0 && calls == 0);

    context.lock = S_OK;
    context.loseFocus = &gate;
    assert(dispatch() == S_FALSE && !eaten && calls == 0);
    context.loseFocus = nullptr;
    gate.focus(Field::Editable);
    assert(dispatch() == S_OK && eaten && calls == 1);
}
