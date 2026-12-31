#pragma once

#include "InputGate.h"
#include "Diag.h"
#include <windows.h>
#include <msctf.h>
#include <wrl.h>
#include <functional>
#include <utility>

namespace esi {

// Return true only when the host must not process the key again.
using ApplyKey = std::function<bool(TfEditCookie, const InputGate::Edit&)>;

class KeyEditSession final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>, ITfEditSession> {
    InputGate::Edit edit_;
    ApplyKey apply_;
    bool consumed_ = false;

public:
    KeyEditSession(const InputGate& gate, KeyState key, ApplyKey apply)
        : edit_(gate.prepare(key)), apply_(std::move(apply)) {}

    HRESULT STDMETHODCALLTYPE DoEditSession(TfEditCookie cookie) noexcept override {
        try {
            if (!edit_.run([&] { return apply_(cookie, edit_); })) return S_FALSE;
            consumed_ = true;
            return S_OK;
        } catch (...) {
            return E_FAIL;
        }
    }

    template<class Context>
    static HRESULT dispatch(Context* context, TfClientId client, const InputGate& gate,
                            KeyState key, ApplyKey apply, BOOL* eaten,
                            bool allowAsyncFallback = true) noexcept {
        if (!eaten) return E_POINTER;
        *eaten = FALSE;
        if (!context || !gate.test(key)) return S_OK;
        try {
            auto session = Microsoft::WRL::Make<KeyEditSession>(gate, key, std::move(apply));
            if (!session) return E_OUTOFMEMORY;
            HRESULT result = E_FAIL;
            diag::Stopwatch watch;
            HRESULT request = context->RequestEditSession(
                client, session.Get(), TF_ES_SYNC | TF_ES_READWRITE, &result);
            diag::log(L"RequestEditSession(sync): request=0x%08X result=0x%08X %.2fms",
                static_cast<unsigned>(request), static_cast<unsigned>(result), watch.ms());
            // 部分宿主（如 Qt／CUAS 或正處理重繪的 Chromium）會拒絕同步鎖並回傳 TF_E_SYNCHRONOUS。
            // 同步失敗時 DoEditSession 尚未執行，直接以 TF_ES_ASYNCDONTCARE 退讓排入佇列避免丟字。
            if (allowAsyncFallback && SUCCEEDED(request) && result == TF_E_SYNCHRONOUS) {
                result = E_FAIL;
                request = context->RequestEditSession(
                    client, session.Get(), TF_ES_ASYNCDONTCARE | TF_ES_READWRITE, &result);
                diag::log(L"RequestEditSession(async fallback): request=0x%08X result=0x%08X",
                    static_cast<unsigned>(request), static_cast<unsigned>(result));
                if (SUCCEEDED(request) && result == TF_S_ASYNC) {
                    *eaten = TRUE;
                    return TF_S_ASYNC;
                }
            }
            *eaten = session->consumed_ ? TRUE : FALSE;
            return FAILED(request) ? request : result;
        } catch (...) {
            return E_FAIL;
        }
    }
};

} // namespace esi
