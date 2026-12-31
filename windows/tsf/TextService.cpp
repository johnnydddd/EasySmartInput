#include "Service.h"
#include "DisplayAttribute.h"
#include "FieldAccess.h"
#include "HostClient.h"
#include "KeyEditSession.h"
#include "Diag.h"
#include "LangBar.h"
#include "LocalAI.h"
#include "../ui/AIHintWindow.h"
#include "../ui/CandidateWindow.h"
#include "../ui/ModeToastWindow.h"
#include "../ui/SnippetWindow.h"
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
bool asyncDown(int key) { return (GetAsyncKeyState(key) & 0x8000) != 0; }
bool isShiftKey(WPARAM vk) { return vk == VK_SHIFT || vk == VK_LSHIFT || vk == VK_RSHIFT; }
bool anyMouseButtonDown() {
    return down(VK_LBUTTON) || down(VK_RBUTTON) || down(VK_MBUTTON) ||
           down(VK_XBUTTON1) || down(VK_XBUTTON2) ||
           asyncDown(VK_LBUTTON) || asyncDown(VK_RBUTTON) || asyncDown(VK_MBUTTON);
}
bool anyNonShiftModifierDown() {
    return down(VK_CONTROL) || down(VK_MENU) || down(VK_LWIN) || down(VK_RWIN) ||
           asyncDown(VK_CONTROL) || asyncDown(VK_MENU) || asyncDown(VK_LWIN) || asyncDown(VK_RWIN);
}

// 僅於組字包含至少 2 個已完成漢字且無未完成注音符號時才排程背景 AI，
// 避免在拼打單一注音符號期間頻繁喚醒計時器與跨行程推論。
bool shouldScheduleAi(const std::wstring& text) noexcept {
    size_t hanCount = 0;
    for (wchar_t c : text) {
        if ((c >= 0x3105 && c <= 0x312F) ||
            c == 0x02CA || c == 0x02C7 || c == 0x02CB || c == 0x02D9) {
            return false;
        }
        if ((c >= 0x3400 && c <= 0x9FFF) || (c >= 0xF900 && c <= 0xFAFF)) {
            ++hanCount;
        }
    }
    return hanCount >= 2;
}

// 在 TSF 讀取鎖內偵測目前游標欄位的屬性，供 OnTestKeyDown 與 OnKeyDown 共享一致判定。
class FieldInspectSession final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>, ITfEditSession> {
    ComPtr<ITfContext> context_;
    Field* out_;

public:
    FieldInspectSession(ITfContext* context, Field* out) : context_(context), out_(out) {}

    HRESULT STDMETHODCALLTYPE DoEditSession(TfEditCookie cookie) noexcept override {
        TF_SELECTION selection{};
        ULONG fetched = 0;
        ComPtr<ITfRange> range;
        if (context_->GetSelection(cookie, TF_DEFAULT_SELECTION, 1, &selection, &fetched) == S_OK &&
            fetched && selection.range) {
            range.Attach(selection.range);
        } else {
            // CUAS（如 LINE／Qt）在建立組字前可能回傳 TS_E_NOSELECTION；
            // 改以文件起始範圍查詢 GUID_PROP_INPUTSCOPE，避免漏判密碼欄位。
            (void)context_->GetStart(cookie, &range);
        }
        *out_ = inspectField(context_.Get(), range.Get(), cookie);
        return S_OK;
    }
};

// 將 Win32 虛擬按鍵轉為統一引擎按鍵描述。
// 支援一般打字、句中編輯、數字鍵盤與 Windows 台灣注音慣用的 Ctrl+標點快捷輸入。
std::optional<Stroke> translate(WPARAM vk, bool composing, bool englishMode) {
    const bool ctrl = down(VK_CONTROL);
    const bool alt = down(VK_MENU);
    const bool win = down(VK_LWIN) || down(VK_RWIN);
    const bool shift = down(VK_SHIFT);
    if (alt || win) return {};

    // Windows 慣用全形中文標點快捷鍵：Ctrl + , / . / ; / ' / [ / ]
    if (ctrl) {
        if (shift || englishMode) return {};
        switch (vk) {
            case VK_OEM_COMMA:  return Stroke{{Key::Printable}, L"literal", L',', false};
            case VK_OEM_PERIOD: return Stroke{{Key::Printable}, L"literal", L'.', false};
            case VK_OEM_1:      return Stroke{{Key::Printable}, L"literal", L';', false};
            case VK_OEM_7:      return Stroke{{Key::Printable}, L"literal", L'\'', false};
            case VK_OEM_4:      return Stroke{{Key::Printable}, L"literal", L'[', false};
            case VK_OEM_6:      return Stroke{{Key::Printable}, L"literal", L']', false};
            default: return {};
        }
    }

    // 全英文模式且無活躍組字時，按鍵直接交由系統與應用程式原生處理，零 IPC 延遲亦不干擾自動完成／遊戲／LINE Enter 送出
    if (englishMode && !composing) {
        return {};
    }

    if (composing) {
        const KeyState editing{Key::Editing, true};
        switch (vk) {
            case VK_SPACE:  return Stroke{editing, L"space", 0, shift};
            case VK_BACK:   return Stroke{editing, L"backspace", 0, shift};
            case VK_RETURN: return Stroke{editing, L"enter", 0, shift};
            case VK_ESCAPE: return Stroke{editing, L"escape", 0, shift};
            case VK_LEFT:   return Stroke{editing, L"left", 0, shift};
            case VK_RIGHT:  return Stroke{editing, L"right", 0, shift};
            case VK_UP:     return Stroke{editing, L"up", 0, shift};
            case VK_DOWN:   return Stroke{editing, L"down", 0, shift};
            case VK_HOME:   return Stroke{editing, L"home", 0, shift};
            case VK_END:    return Stroke{editing, L"end", 0, shift};
            case VK_DELETE: return Stroke{editing, L"forward_delete", 0, shift};
            case VK_PRIOR:  return Stroke{editing, L"page_up", 0, shift};
            case VK_NEXT:   return Stroke{editing, L"page_down", 0, shift};
            case VK_TAB:    return Stroke{editing, L"tab", 0, shift};
        }
    }

    if (vk >= 'A' && vk <= 'Z') {
        const bool caps = (GetKeyState(VK_CAPITAL) & 1) != 0;
        const bool upper = englishMode ? (shift ^ caps) : shift;
        return Stroke{{Key::Printable}, L"character", static_cast<wchar_t>(vk + (upper ? 0 : 32)), shift};
    }

    // 數字鍵盤直接輸出半形數字與運算符號
    if (vk >= VK_NUMPAD0 && vk <= VK_NUMPAD9) {
        return Stroke{{Key::Printable}, L"literal", static_cast<wchar_t>(L'0' + (vk - VK_NUMPAD0)), false};
    }
    switch (vk) {
        case VK_DECIMAL:  return Stroke{{Key::Printable}, L"literal", L'.', false};
        case VK_ADD:      return Stroke{{Key::Printable}, L"literal", L'+', false};
        case VK_SUBTRACT: return Stroke{{Key::Printable}, L"literal", L'-', false};
        case VK_MULTIPLY: return Stroke{{Key::Printable}, L"literal", L'*', false};
        case VK_DIVIDE:   return Stroke{{Key::Printable}, L"literal", L'/', false};
    }

    constexpr UINT codes[] = {'0','1','2','3','4','5','6','7','8','9',VK_OEM_MINUS,
        VK_OEM_PLUS,VK_OEM_1,VK_OEM_2,VK_OEM_3,VK_OEM_4,VK_OEM_5,VK_OEM_6,VK_OEM_7,VK_OEM_COMMA,VK_OEM_PERIOD};
    constexpr wchar_t plain[] = LR"(0123456789-=;/`[\]',.)";
    constexpr wchar_t shifted[] = LR"()!@#$%^&*(_+:?~{|}"<>)";
    static_assert(ARRAYSIZE(codes) + 1 == ARRAYSIZE(plain) && ARRAYSIZE(plain) == ARRAYSIZE(shifted));
    for (size_t i = 0; i < ARRAYSIZE(codes); ++i) {
        if (vk == codes[i]) {
            return Stroke{{Key::Printable}, shift ? L"literal" : L"character",
                          shift ? shifted[i] : plain[i], shift};
        }
    }
    return {};
}

} // namespace

class TextService final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>,
    Microsoft::WRL::ChainInterfaces<ITfTextInputProcessorEx, ITfTextInputProcessor>,
    ITfKeyEventSink,
    ITfCompositionSink,
    ITfThreadMgrEventSink,
    ITfDisplayAttributeProvider> {

    TfClientId client_ = TF_CLIENTID_NULL;
    DWORD subscription_ = TF_INVALID_COOKIE;
    ComPtr<ITfThreadMgr> manager_;
    ComPtr<ITfContext> context_;
    ComPtr<ITfComposition> composition_;
    ComPtr<ITfRange> caret_;
    ComPtr<LangBarButton> langBar_;

    TfGuidAtom inputAtom_ = TF_INVALID_GUIDATOM;
    TfGuidAtom targetAtom_ = TF_INVALID_GUIDATOM;
    TfGuidAtom convertedAtom_ = TF_INVALID_GUIDATOM;

    HostClient host_;
    InputGate gate_;
    CandidateWindow panel_;
    SnippetWindow snippetPanel_;
    AIHintWindow aiHintPanel_;
    ModeToastWindow modeToast_;
    LocalAI ai_;

    std::wstring original_;
    std::wstring rendered_;
    Field currentField_ = Field::Unknown;
    bool secure_ = false;
    bool uiOnly_ = false;
    bool shiftDown_ = false;
    bool shiftDirty_ = false;
    ULONGLONG shiftDownTick_ = 0;
    bool lastEnglishMode_ = false;
    bool modeTracked_ = false;
    ITfContext* lastTestedContext_ = nullptr;
    WPARAM lastTestedVk_ = 0;

    void launchSettingsApp() noexcept {
        try {
            const auto exe = installRootDirectory() / L"EasySmartInputSettings.exe";
            std::wstring command = L"\"" + exe.wstring() + L"\"";
            STARTUPINFOW startup{};
            startup.cb = sizeof(startup);
            PROCESS_INFORMATION child{};
            if (CreateProcessW(exe.c_str(), command.data(), nullptr, nullptr, FALSE,
                               0, nullptr, exe.parent_path().c_str(), &startup, &child)) {
                CloseHandle(child.hThread);
                CloseHandle(child.hProcess);
            }
        } catch (...) {}
    }

    void syncSystemModeIndicators(bool allowToast = false) noexcept {
        const bool english = host_.englishMode();
        if (langBar_) langBar_->setEnglishMode(english);
        if (allowToast && modeTracked_ && english != lastEnglishMode_ &&
            !uiOnly_ && host_.preferences().showModeHint) {
            HWND ref = nullptr;
            if (context_) {
                ComPtr<ITfContextView> view;
                if (SUCCEEDED(context_->GetActiveView(&view)) && view) view->GetWnd(&ref);
            }
            const auto& prefs = host_.preferences();
            modeToast_.showMode(english, prefs.punctuationWidth, prefs.aiEnabled,
                                prefs.modeHintDurationMs, ref);
        }
        lastEnglishMode_ = english;
        modeTracked_ = true;
        if (!manager_) return;
        ComPtr<ITfCompartmentMgr> compMgr;
        if (FAILED(manager_.As(&compMgr))) return;

        auto setDwordIfChanged = [&](REFGUID guid, DWORD val) {
            ComPtr<ITfCompartment> comp;
            if (SUCCEEDED(compMgr->GetCompartment(guid, &comp)) && comp) {
                VARIANT cur{};
                VariantInit(&cur);
                const bool same = SUCCEEDED(comp->GetValue(&cur)) &&
                                  cur.vt == VT_I4 &&
                                  cur.lVal == static_cast<LONG>(val);
                VariantClear(&cur);
                if (!same) {
                    VARIANT v{};
                    v.vt = VT_I4;
                    v.lVal = static_cast<LONG>(val);
                    comp->SetValue(client_, &v);
                }
            }
        };
        // 對應 <ime_cmodes.h> 之 TF_CONVERSIONMODE_ALPHANUMERIC (0x0) 與 TF_CONVERSIONMODE_NATIVE (0x1)。
        // 僅於現值實際不同時才寫入 Compartment，避免每鍵重送 WM_IME_NOTIFY (IMN_SETOPENSTATUS / IMN_SETCONVERSIONMODE)
        // 導致 Qt／LINE 等 CUAS 宿主在組字中途重置輸入狀態。
        constexpr DWORD kConversionModeAlphanumeric = 0x0000;
        constexpr DWORD kConversionModeNative = 0x0001;
        setDwordIfChanged(GUID_COMPARTMENT_KEYBOARD_OPENCLOSE, 1);
        setDwordIfChanged(GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION,
                          english ? kConversionModeAlphanumeric : kConversionModeNative);
    }

    void registerDisplayAttributeAtoms() noexcept {
        ComPtr<ITfCategoryMgr> categories;
        if (FAILED(CoCreateInstance(CLSID_TF_CategoryMgr, nullptr, CLSCTX_INPROC_SERVER,
                                    IID_PPV_ARGS(&categories)))) return;
        categories->RegisterGUID(attrInputGuid, &inputAtom_);
        categories->RegisterGUID(attrTargetGuid, &targetAtom_);
        categories->RegisterGUID(attrConvertedGuid, &convertedAtom_);
    }

    void applyDisplayAttributes(ITfContext* context, TfEditCookie cookie,
                                ITfRange* compositionRange, UINT selectionStart, UINT caret) noexcept {
        if (!context || !compositionRange || inputAtom_ == TF_INVALID_GUIDATOM) return;
        ComPtr<ITfProperty> prop;
        if (FAILED(context->GetProperty(GUID_PROP_ATTRIBUTE, &prop)) || !prop) return;

        VARIANT value{};
        value.vt = VT_I4;
        value.lVal = static_cast<LONG>(inputAtom_);
        prop->SetValue(cookie, compositionRange, &value);

        // 若正處於句中選取改字，將標示詞彙套上粗實線強調底線
        if (targetAtom_ != TF_INVALID_GUIDATOM && caret > selectionStart) {
            ComPtr<ITfRange> target;
            if (SUCCEEDED(compositionRange->Clone(&target)) && target) {
                target->Collapse(cookie, TF_ANCHOR_START);
                LONG shifted = 0;
                target->ShiftEnd(cookie, static_cast<LONG>(caret), &shifted, nullptr);
                target->ShiftStart(cookie, static_cast<LONG>(selectionStart), &shifted, nullptr);
                value.lVal = static_cast<LONG>(targetAtom_);
                prop->SetValue(cookie, target.Get(), &value);
            }
        }
    }

    void clearDisplayAttributes(ITfContext* context, TfEditCookie cookie, ITfRange* compositionRange) noexcept {
        if (!context || !compositionRange) return;
        ComPtr<ITfProperty> prop;
        if (SUCCEEDED(context->GetProperty(GUID_PROP_ATTRIBUTE, &prop)) && prop) {
            prop->Clear(cookie, compositionRange);
        }
    }

    static ComPtr<ITfRange> queryInsertRange(ITfContext* context, TfEditCookie cookie) noexcept {
        ComPtr<ITfInsertAtSelection> inserter;
        if (FAILED(context->QueryInterface(IID_PPV_ARGS(&inserter))) || !inserter) return {};
        ComPtr<ITfRange> range;
        if (SUCCEEDED(inserter->InsertTextAtSelection(cookie, TF_IAS_QUERYONLY, nullptr, 0, &range)) && range) {
            return range;
        }
        return {};
    }

    void refreshContextField(ITfContext* context, bool isNewContext) {
        diag::Stopwatch refreshWatch;
        Field detected = Field::Editable;
        TF_STATUS traced{};
        const HRESULT statusHr = context->GetStatus(&traced);
        struct RefreshLog {
            diag::Stopwatch& watch; Field& field; HRESULT hr; TF_STATUS& status; bool fresh;
            ~RefreshLog() {
                diag::log(L"refreshContextField: new=%d field=%d statusHr=0x%08X static=0x%X dynamic=0x%X %.2fms",
                    fresh ? 1 : 0, static_cast<int>(field), static_cast<unsigned>(hr),
                    status.dwStaticFlags, status.dwDynamicFlags, watch.ms());
            }
        } refreshLog{refreshWatch, detected, statusHr, traced, isNewContext};
        if (secure_) {
            detected = Field::Password;
        } else {
            TF_STATUS status{};
            if (FAILED(context->GetStatus(&status))) {
                detected = Field::Unknown;
            } else if ((status.dwDynamicFlags & TS_SD_READONLY) != 0) {
                detected = Field::ReadOnly;
            } else {
                auto inspector = Microsoft::WRL::Make<FieldInspectSession>(context, &detected);
                HRESULT sessionResult = S_OK;
                if (inspector) {
                    const HRESULT reqHr = context->RequestEditSession(
                        client_, inspector.Get(), TF_ES_SYNC | TF_ES_READ, &sessionResult);
                    if (FAILED(reqHr) || sessionResult == TF_E_SYNCHRONOUS) {
                        detected = Field::Editable;
                    }
                }
            }
        }
        if (isNewContext || detected != currentField_) {
            currentField_ = detected;
            gate_.focus(detected);
            if (detected == Field::Editable) {
                host_.focusApp(currentProcessFileName());
                syncSystemModeIndicators();
            }
        }
    }

    void bindContext(ITfContext* context, bool skipIfSameTestedKey = false, WPARAM vk = 0) {
        if (context == context_.Get()) {
            // Chromium（Edge／VS Code）與 Qt（LINE）整個視窗共用同一個 ITfContext*；
            // 未組字時須即時重驗欄位狀態，避免曾停留在唯讀區或密碼欄就永久鎖死成全英文。
            // 同一按鍵由 OnTestKeyDown 剛檢驗過同一 context 時，OnKeyDown 不必重複做一次同步讀取鎖。
            if (context && !composition_) {
                if (skipIfSameTestedKey && context == lastTestedContext_ && vk == lastTestedVk_) {
                    return;
                }
                refreshContextField(context, false);
            }
            return;
        }
        finish();
        panel_.resetAnchor();
        snippetPanel_.resetAnchor();
        aiHintPanel_.resetAnchor();
        if (!context) return;
        context_ = context;
        currentField_ = Field::Unknown;
        refreshContextField(context, true);
    }

    void toggleModeNow() {
        if (secure_) return;
        auto context = context_;
        if (context && composition_) {
            ComPtr<TextService> self(this);
            BOOL ignored = FALSE;
            KeyEditSession::dispatch(context.Get(), client_, gate_, {Key::Printable},
                [self, context](TfEditCookie cookie, const InputGate::Edit& edit) {
                    const bool handled = self->applyEvent(context.Get(), cookie, edit, makeJsonEvent(L"toggle_input_mode"));
                    self->syncSystemModeIndicators(true);
                    return handled;
                }, &ignored);
            return;
        }
        if (host_.handleEvent(makeJsonEvent(L"toggle_input_mode"))) {
            panel_.clear();
            snippetPanel_.hide();
            aiHintPanel_.hide();
            syncSystemModeIndicators(true);
        }
    }

    void confirmSnippet(const std::wstring& trigger) {
        auto context = context_;
        if (!context || secure_ || trigger.empty()) return;
        ComPtr<TextService> self(this);
        BOOL ignored = FALSE;
        KeyEditSession::dispatch(context.Get(), client_, gate_, {Key::Editing, true},
            [self, context, trigger](TfEditCookie cookie, const InputGate::Edit& edit) {
                auto op = makeJsonEvent(L"confirm_snippet");
                op.SetNamedValue(L"trigger", json::JsonValue::CreateStringValue(trigger));
                return self->applyEvent(context.Get(), cookie, edit, op);
            }, &ignored);
    }

    bool aiAccess(ITfContext* context, TfEditCookie cookie, const InputGate::Edit& edit) {
        if (!edit.current() || !host_.hasSession() || !composition_ || !caret_ || panel_.count() || secure_)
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
        return host_.preferences().aiEnabled && edit.current();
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
                auto query = makeJsonEvent(punctuation ? L"get_ai_punctuation_request" :
                    phase == 0 ? L"get_ai_request" : L"get_ai_backward_request");
                if (phase == 1) query.SetNamedValue(L"index", json::JsonValue::CreateNumberValue(1));
                const auto response = host_.sendRawEvent(query, true);
                if (!response) return false;
                const auto field = punctuation ? L"ai_punctuation_request" : L"ai_ranking_request";
                if (!isJsonValue(*response, field, json::JsonValueType::Object)) return false;
                result = response->GetNamedObject(field);
                result->SetNamedValue(L"task", json::JsonValue::CreateStringValue(punctuation ? L"punctuate" : L"rank"));
                return true;
            }, &ignored, false);
        return result;
    }

    void deliverAi(const json::JsonObject& operation) {
        auto context = context_;
        if (!context) return;
        ComPtr<TextService> self(this);
        BOOL ignored = FALSE;
        KeyEditSession::dispatch(context.Get(), client_, gate_, {Key::Editing, true},
            [self, context, operation](TfEditCookie cookie, const InputGate::Edit& edit) {
                if (!self->aiAccess(context.Get(), cookie, edit)) { self->ai_.cancel(); return false; }
                if (operation.GetNamedString(L"type") == L"apply_ai_punctuation") {
                    (void)self->host_.sendRawEvent(operation, true);
                    return true;
                }
                return self->applyEvent(context.Get(), cookie, edit, operation, true);
            }, &ignored);
    }

    static json::JsonObject makeCandidateCommand(CandidateAction action, UINT index) {
        json::JsonObject cmd;
        switch (action) {
            case CandidateAction::Cancel:
                cmd.SetNamedValue(L"action", json::JsonValue::CreateStringValue(L"cancel"));
                break;
            case CandidateAction::Expand:
                cmd.SetNamedValue(L"action", json::JsonValue::CreateStringValue(L"toggle_expand"));
                break;
            case CandidateAction::PageBack:
                cmd.SetNamedValue(L"action", json::JsonValue::CreateStringValue(L"page"));
                cmd.SetNamedValue(L"forward", json::JsonValue::CreateBooleanValue(false));
                break;
            case CandidateAction::PageForward:
                cmd.SetNamedValue(L"action", json::JsonValue::CreateStringValue(L"page"));
                cmd.SetNamedValue(L"forward", json::JsonValue::CreateBooleanValue(true));
                break;
            case CandidateAction::Pin:
                cmd.SetNamedValue(L"action", json::JsonValue::CreateStringValue(L"toggle_pin"));
                cmd.SetNamedValue(L"index", json::JsonValue::CreateNumberValue(index));
                break;
            case CandidateAction::Select:
                cmd.SetNamedValue(L"action", json::JsonValue::CreateStringValue(L"select"));
                cmd.SetNamedValue(L"index", json::JsonValue::CreateNumberValue(index));
                break;
            case CandidateAction::Highlight:
                cmd.SetNamedValue(L"action", json::JsonValue::CreateStringValue(L"highlight"));
                cmd.SetNamedValue(L"index", json::JsonValue::CreateNumberValue(index));
                break;
        }
        return cmd;
    }

    void candidate(CandidateAction action, UINT index) {
        auto context = context_;
        if (!context || !panel_.count() || index >= panel_.count()) return;
        ComPtr<TextService> self(this);
        BOOL ignored = FALSE;
        const HRESULT hr = KeyEditSession::dispatch(context.Get(), client_, gate_,
            {Key::CandidateNavigation, true, true}, [self, context, action, index](TfEditCookie cookie, const InputGate::Edit& edit) {
                auto output = self->host_.candidateCommand(makeCandidateCommand(action, index));
                return output && self->applyOutput(context.Get(), cookie, edit, std::move(*output), false, false);
            }, &ignored);
        if (FAILED(hr) && panel_.count()) {
            panel_.output.error = L"暫時無法修改，請再試一次";
        }
    }

    void resetComposition() noexcept {
        gate_.blur();
        ai_.cancel();
        panel_.clear();
        snippetPanel_.hide();
        aiHintPanel_.hide();
        caret_.Reset();
        composition_.Reset();
        context_.Reset();
        currentField_ = Field::Unknown;
        original_.clear();
        rendered_.clear();
        shiftDown_ = false;
        shiftDirty_ = false;
        lastTestedContext_ = nullptr;
        lastTestedVk_ = 0;
    }

    void finish() noexcept {
        auto context = context_;
        auto composition = composition_;
        if (host_.hasSession() && composition) {
            (void)host_.handleEvent(makeJsonEvent(L"reset"));
        }
        resetComposition();
        if (!context || !composition) return;
        try {
            InputGate cleanup;
            cleanup.focus(Field::Editable);
            BOOL ignored = FALSE;
            KeyEditSession::dispatch(context.Get(), client_, cleanup, {Key::Editing, true},
                [composition](TfEditCookie cookie, const InputGate::Edit&) {
                    return SUCCEEDED(composition->EndComposition(cookie));
                }, &ignored, false);
        } catch (...) {}
    }

    bool applyKey(ITfContext* context, TfEditCookie cookie, const InputGate::Edit& edit,
                  WPARAM vk, Stroke stroke) {
        if (panel_.count() && !stroke.shift) {
            // 候選窗開啟時的四欄導覽、翻頁與 1-9 數字鍵交由常駐宿主統一處理
            if ((vk >= '1' && vk <= '9') || (vk >= VK_NUMPAD1 && vk <= VK_NUMPAD9)) {
                const UINT digit = static_cast<UINT>(vk - (vk >= VK_NUMPAD1 ? VK_NUMPAD1 : '1')) + 1;
                json::JsonObject cmd;
                cmd.SetNamedValue(L"action", json::JsonValue::CreateStringValue(L"digit"));
                cmd.SetNamedValue(L"digit", json::JsonValue::CreateNumberValue(digit));
                auto output = host_.candidateCommand(cmd);
                return output && applyOutput(context, cookie, edit, std::move(*output), false, false);
            }
            if (vk == VK_LEFT || vk == VK_RIGHT || vk == VK_PRIOR || vk == VK_NEXT) {
                json::JsonObject cmd;
                cmd.SetNamedValue(L"action", json::JsonValue::CreateStringValue(L"navigate_key"));
                cmd.SetNamedValue(L"key", json::JsonValue::CreateStringValue(stroke.kind));
                cmd.SetNamedValue(L"shift", json::JsonValue::CreateBooleanValue(stroke.shift));
                auto output = host_.candidateCommand(cmd);
                return output && applyOutput(context, cookie, edit, std::move(*output), false, false);
            }
        }
        return applyEvent(context, cookie, edit,
                          HostClient::keyEvent(stroke.kind, stroke.character, stroke.shift), false);
    }

    bool applyEvent(ITfContext* context, TfEditCookie cookie, const InputGate::Edit& edit,
                    const json::JsonObject& operation, bool fromAi = false) {
        const bool isPrintableSchedule = !fromAi &&
            operation.GetNamedString(L"type") == L"key" &&
            (operation.GetNamedString(L"key") == L"character" || operation.GetNamedString(L"key") == L"space");
        diag::Stopwatch hostWatch;
        auto output = host_.handleEvent(operation, true);
        const double hostMs = hostWatch.ms();
        if (!output) {
            diag::log(L"applyEvent: host failed after %.2fms", hostMs);
            return false;
        }
        diag::Stopwatch applyWatch;
        const bool applied = applyOutput(context, cookie, edit, std::move(*output), fromAi, isPrintableSchedule);
        diag::log(L"applyEvent: host=%.2fms applyOutput=%.2fms result=%d", hostMs, applyWatch.ms(), applied ? 1 : 0);
        return applied;
    }

    bool applyOutput(ITfContext* context, TfEditCookie cookie, const InputGate::Edit& edit,
                     Output output, bool fromAi, bool scheduleAiCandidate) {
        if (!fromAi) ai_.cancel();
        const bool transitory = isTransitoryContext(context);

        ComPtr<ITfRange> selectionRange;
        {
            TF_SELECTION selection{};
            ULONG fetched = 0;
            if (context->GetSelection(cookie, TF_DEFAULT_SELECTION, 1, &selection, &fetched) == S_OK &&
                fetched && selection.range) {
                selectionRange.Attach(selection.range);
            }
        }
        const Field inspected = inspectField(context, selectionRange.Get(), cookie);
        if (inspected != Field::Editable || !edit.current()) {
            diag::log(L"applyOutput: rejected field=%d current=%d transitory=%d", static_cast<int>(inspected),
                edit.current() ? 1 : 0, transitory ? 1 : 0);
            if (edit.current()) finish();
            return false;
        }

        auto composition = composition_;
        ComPtr<ITfRange> range;
        if (composition) {
            ComPtr<ITfRange> marked;
            if (FAILED(composition->GetRange(&marked)) || !marked) {
                resetComposition();
                composition->EndComposition(cookie);
                return false;
            }
            // 原生 TSF 文件若偵測到游標已移動離開上次組字區，先同步結束舊組字避免覆寫錯位；
            // CUAS（TS_SS_TRANSITORY，如 Qt／LINE）由宿主透過 OnCompositionTerminated／OnSetFocus 管理組字生命週期。
            if (!transitory && selectionRange) {
                LONG startDifference = 0, endDifference = 0;
                const HRESULT cmpStart = selectionRange->CompareStart(
                    cookie, caret_ ? caret_.Get() : marked.Get(),
                    caret_ ? TF_ANCHOR_START : TF_ANCHOR_END, &startDifference);
                const HRESULT cmpEnd = selectionRange->CompareEnd(
                    cookie, caret_ ? caret_.Get() : marked.Get(),
                    TF_ANCHOR_END, &endDifference);
                if (SUCCEEDED(cmpStart) && SUCCEEDED(cmpEnd) && (startDifference || endDifference)) {
                    if (host_.hasSession()) {
                        (void)host_.handleEvent(makeJsonEvent(L"reset"));
                    }
                    resetComposition();
                    clearDisplayAttributes(context, cookie, marked.Get());
                    composition->EndComposition(cookie);
                    return false;
                }
            }
            range = marked;
        }
        if (!edit.current()) return false;

        const auto& prefs = host_.preferences();
        ai_.configure(prefs.aiModelTier, prefs.aiExecutionProvider);
        panel_.rows = prefs.candidatePageSize;
        panel_.fontSizePt = prefs.candidateFontSize;
        panel_.horizontal = prefs.horizontalCandidates;
        panel_.columns = output.candidateColumns;
        syncSystemModeIndicators(true);

        if (fromAi && output.composing && output.text == rendered_) return true;
        if (!output.handled && output.text.empty()) return false;

        // 無活躍組字且無文字需要寫入時（例如僅切換中英模式），直接更新 UI，避免 SetText("") 誤刪既有選取文字
        if (!composition && !output.composing && output.text.empty()) {
            panel_.clear();
            snippetPanel_.hide();
            aiHintPanel_.hide();
            return output.handled;
        }

        // 無論進入預編輯組字或直接送出單字／數字／標點／英文，皆統一建立 TSF Composition，
        // 讓走 CUAS（IMM32 橋接，例如 Qt／LINE）的程式能完整收到 WM_IME_COMPOSITION 與 GCS_RESULTSTR。
        bool directInserted = false;
        if (!composition) {
            if (transitory) {
                range = queryInsertRange(context, cookie);
                if (!range) range = selectionRange;
                if (!range) (void)context->GetEnd(cookie, &range);
            } else {
                range = selectionRange;
                if (!range) range = queryInsertRange(context, cookie);
            }
            if (!range) return false;

            original_.clear();
            if (!transitory && output.composing) {
                wchar_t saved[4097];
                ULONG length = 0;
                if (SUCCEEDED(range->GetText(cookie, 0, saved, ARRAYSIZE(saved), &length))) {
                    if (length == ARRAYSIZE(saved)) {
                        resetComposition();
                        return false;
                    }
                    original_.assign(saved, length);
                }
            }

            ComPtr<ITfContextComposition> owner;
            if (SUCCEEDED(context->QueryInterface(IID_PPV_ARGS(&owner))) && owner) {
                if (!edit.current()) return false;
                HRESULT startHr = owner->StartComposition(cookie, range.Get(), this, &composition);
                if ((FAILED(startHr) || !composition) && !transitory) {
                    if (auto fallbackRange = queryInsertRange(context, cookie)) {
                        range = fallbackRange;
                        startHr = owner->StartComposition(cookie, range.Get(), this, &composition);
                    }
                }
                if (SUCCEEDED(startHr) && composition) {
                    if (!edit.current()) {
                        composition->EndComposition(cookie);
                        resetComposition();
                        return false;
                    }
                    composition_ = composition;
                    range.Reset();
                    if (FAILED(composition->GetRange(&range)) || !range) {
                        composition->EndComposition(cookie);
                        resetComposition();
                        return false;
                    }
                } else if (output.composing) {
                    diag::log(L"applyOutput: StartComposition failed hr=0x%08X transitory=%d",
                        static_cast<unsigned>(startHr), transitory ? 1 : 0);
                    resetComposition();
                    return false;
                }
            } else if (output.composing) {
                diag::log(L"applyOutput: QueryInterface(ITfContextComposition) failed");
                resetComposition();
                return false;
            }
        }
        if (!edit.current()) return false;

        const bool cancel = composition && !output.composing && output.text.empty();
        const auto& text = cancel ? original_ : output.text;
        if (!composition && !output.composing) {
            ComPtr<ITfInsertAtSelection> inserter;
            ComPtr<ITfRange> inserted;
            if (SUCCEEDED(context->QueryInterface(IID_PPV_ARGS(&inserter))) && inserter &&
                SUCCEEDED(inserter->InsertTextAtSelection(
                    cookie, 0, text.data(), static_cast<LONG>(text.size()), &inserted)) && inserted) {
                range = inserted;
                directInserted = true;
            }
        }
        if (!directInserted) {
            const HRESULT setHr = range->SetText(cookie, 0, text.data(), static_cast<LONG>(text.size()));
            if (FAILED(setHr)) {
                diag::log(L"applyOutput: SetText failed hr=0x%08X len=%zu transitory=%d",
                    static_cast<unsigned>(setHr), text.size(), transitory ? 1 : 0);
                if (composition) composition->EndComposition(cookie);
                resetComposition();
                return false;
            }
            if (composition && output.composing) {
                // 顯式同步 ITfComposition 兩端錨點以包覆寫入後的範圍，防止 TF_GRAVITY_BACKWARD
                // 或 CUAS／Qt 暫時性上下文於後續按鍵退化為空範圍而疊字或掉字。
                (void)composition->ShiftEnd(cookie, range.Get());
                (void)composition->ShiftStart(cookie, range.Get());
            }
        }
        if (!edit.current()) return output.handled;

        rendered_ = output.composing ? output.text : std::wstring{};

        // 為未確認組字套用虛線底線與句中選取粗實線底線；結束組字前先清除屬性避免底線殘留
        if (composition) {
            ComPtr<ITfRange> compRange;
            if (SUCCEEDED(composition->GetRange(&compRange)) && compRange) {
                if (output.composing) {
                    applyDisplayAttributes(context, cookie, compRange.Get(), output.selectionStart, output.caret);
                } else {
                    clearDisplayAttributes(context, cookie, compRange.Get());
                }
            }
        }

        ComPtr<ITfRange> caretRange;
        if (FAILED(range->Clone(&caretRange)) || !caretRange) {
            caretRange = range;
        }
        if (!cancel) {
            if (output.composing) {
                caretRange->Collapse(cookie, TF_ANCHOR_START);
                LONG shifted = 0;
                caretRange->ShiftEnd(cookie, static_cast<LONG>(output.caret), &shifted, nullptr);
                caretRange->ShiftStart(cookie, static_cast<LONG>(output.selectionStart), &shifted, nullptr);
            } else {
                caretRange->Collapse(cookie, TF_ANCHOR_END);
            }
        }

        TF_SELECTION caretSel{caretRange.Get(),
            {output.composing && output.selectionStart != output.caret ? TF_AE_END : TF_AE_NONE, FALSE}};
        if (edit.current()) context->SetSelection(cookie, 1, &caretSel);

        if (edit.current()) {
            if (composition && !output.composing) {
                composition_.Reset();
                caret_.Reset();
                original_.clear();
                composition->EndComposition(cookie);
            } else if (output.composing) {
                caret_.Reset();
                caretRange->Clone(&caret_);
            }
            if (edit.current()) {
                const bool handled = output.handled;
                const bool schedule = scheduleAiCandidate && handled && output.composing &&
                    output.candidates.empty() && !output.englishMode &&
                    shouldScheduleAi(output.text);
                const std::wstring composedForAi = schedule ? output.text : std::wstring{};
                const std::wstring snippetTrigger = output.snippetTrigger;
                const std::wstring snippetExpansion = output.snippetExpansion;
                const std::wstring aiKind = output.aiNoticeKind;
                const std::wstring aiText = output.aiNoticeText;
                const bool composingNow = output.composing;
                const bool hasCandidates = !output.candidates.empty();
                panel_.output = std::move(output);
                diag::Stopwatch panelWatch;
                try {
                    auto manager = manager_;
                    if (manager) panel_.update(manager.Get(), context, caretRange.Get(), cookie, uiOnly_);
                } catch (...) { panel_.clear(); }
                const double panelMs = panelWatch.ms();
                if (panelMs >= 5.0) {
                    diag::log(L"applyOutput: panel_.update=%.2fms candidates=%u", panelMs, panel_.count());
                }
                if (!uiOnly_ && composingNow && !hasCandidates && !snippetTrigger.empty()) {
                    snippetPanel_.update(context, caretRange.Get(), cookie, snippetTrigger, snippetExpansion);
                } else {
                    snippetPanel_.hide();
                }
                if (!uiOnly_ && composingNow && !hasCandidates &&
                    host_.preferences().showAiHint && !aiText.empty()) {
                    aiHintPanel_.showNotice(context, caretRange.Get(), cookie, aiKind, aiText);
                } else if (!composingNow || hasCandidates) {
                    aiHintPanel_.hide();
                }
                if (edit.current() && host_.preferences().aiEnabled && schedule) {
                    ai_.schedule(composedForAi);
                }
                return handled;
            }
        }
        return output.handled;
    }

public:
    TextService() {
        panel_.action = [this](CandidateAction action, UINT index) { candidate(action, index); };
        snippetPanel_.onConfirm = [this](const std::wstring& trigger) { confirmSnippet(trigger); };
        ai_.request = [this](unsigned phase) { return requestAi(phase); };
        ai_.deliver = [this](const json::JsonObject& result) { deliverAi(result); };
    }

    HRESULT STDMETHODCALLTYPE Activate(ITfThreadMgr* manager, TfClientId client) noexcept override {
        return ActivateEx(manager, client, 0);
    }

    HRESULT STDMETHODCALLTYPE ActivateEx(ITfThreadMgr* manager, TfClientId client, DWORD flags) noexcept override {
        diag::log(L"ActivateEx flags=0x%X", flags);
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
            return hr;
        }

        registerDisplayAttributeAtoms();

        // 掛載工作列語言列中／英按鈕（若宿主不支援語言列則安靜略過）
        ComPtr<ITfLangBarItemMgr> langBarMgr;
        if (SUCCEEDED(manager->QueryInterface(IID_PPV_ARGS(&langBarMgr))) && langBarMgr) {
            auto button = Microsoft::WRL::Make<LangBarButton>(
                [this]() { toggleModeNow(); },
                [this]() { launchSettingsApp(); });
            if (button && SUCCEEDED(langBarMgr->AddItem(button.Get()))) {
                button->Show(TRUE);
                langBar_ = button;
            }
        }
        syncSystemModeIndicators();
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE Deactivate() noexcept override {
        ai_.close();
        modeToast_.hide();
        finish();
        host_.close();

        if (manager_ && langBar_) {
            ComPtr<ITfLangBarItemMgr> langBarMgr;
            if (SUCCEEDED(manager_.As(&langBarMgr))) langBarMgr->RemoveItem(langBar_.Get());
        }
        langBar_.Reset();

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
        return translate(vk, context == context_.Get() && composition_, host_.englishMode());
    }

    HRESULT STDMETHODCALLTYPE OnTestKeyDown(ITfContext* context, WPARAM vk, LPARAM lParam, BOOL* eaten) noexcept override {
        if (!eaten) return E_POINTER;
        *eaten = FALSE;
        diag::KeyTrace trace{L"TestKeyDown", vk, eaten};
        if (!manager_ || secure_ || !context) return S_OK;
        try {
            if (isShiftKey(vk)) {
                const bool isRepeat = (lParam & 0x40000000) != 0;
                if (!isRepeat && !anyNonShiftModifierDown() && !anyMouseButtonDown()) {
                    shiftDown_ = true;
                    shiftDirty_ = false;
                    shiftDownTick_ = GetTickCount64();
                } else {
                    shiftDirty_ = true;
                }
                return S_OK;
            }
            if (shiftDown_) shiftDirty_ = true;
            bindContext(context);
            lastTestedContext_ = context;
            lastTestedVk_ = vk;
            auto key = keyForContext(context, vk);
            diag::log(L"TestKeyDown detail: hasKey=%d field=%d composing=%d session=%d english=%d transitory=%d ctxSame=%d",
                key.has_value() ? 1 : 0, static_cast<int>(currentField_), composition_ ? 1 : 0,
                host_.hasSession() ? 1 : 0, host_.englishMode() ? 1 : 0,
                isTransitoryContext(context) ? 1 : 0, context == context_.Get() ? 1 : 0);
            if (!key.has_value() || !gate_.test(key->state)) {
                return S_OK;
            }
            // 常駐宿主無法連線時絕不在 OnTestKeyDown 吃鍵，避免 CUAS 將按鍵轉為 VK_PROCESSKEY 鎖死輸入
            if (!host_.hasSession() && !host_.openSession(currentProcessFileName())) {
                return S_OK;
            }
            *eaten = TRUE;
        } catch (...) {
            *eaten = FALSE;
        }
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE OnKeyDown(ITfContext* context, WPARAM vk, LPARAM, BOOL* eaten) noexcept override {
        if (!eaten) return E_POINTER;
        *eaten = FALSE;
        diag::KeyTrace trace{L"KeyDown", vk, eaten};
        if (!manager_ || secure_ || !context) return S_OK;
        try {
            if (isShiftKey(vk)) return S_OK;
            if (shiftDown_) shiftDirty_ = true;

            // 若使用者在設定將切換鍵改為 CapsLock 或 Both，亦支援 CapsLock 切換
            if (vk == VK_CAPITAL) {
                const auto& modeKey = host_.preferences().windowsModeToggleKey;
                if (modeKey == L"caps_lock" || modeKey == L"both") {
                    bindContext(context);
                    toggleModeNow();
                }
                return S_OK;
            }

            bindContext(context, true, vk);
            lastTestedContext_ = nullptr;
            lastTestedVk_ = 0;
            auto key = keyForContext(context, vk);
            if (!key) return S_OK;
            ComPtr<TextService> self(this);
            ComPtr<ITfContext> ctx(context);
            const Stroke stroke = *key;
            const HRESULT hr = KeyEditSession::dispatch(context, client_, gate_, stroke.state,
                [self, ctx, vk, stroke](TfEditCookie cookie, const InputGate::Edit& edit) {
                    return self->applyKey(ctx.Get(), cookie, edit, vk, stroke);
                }, eaten);
            if (FAILED(hr)) finish();
        } catch (...) { finish(); }
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE OnTestKeyUp(ITfContext* context, WPARAM vk, LPARAM, BOOL* eaten) noexcept override {
        if (!eaten) return E_POINTER;
        *eaten = FALSE;
        if (!manager_ || secure_ || !context) return S_OK;
        try {
            if (isShiftKey(vk) && shiftDown_) {
                if (anyNonShiftModifierDown() || anyMouseButtonDown()) shiftDirty_ = true;
                const bool tapped = !shiftDirty_ && (GetTickCount64() - shiftDownTick_ <= 350);
                const auto& modeKey = host_.preferences().windowsModeToggleKey;
                if (tapped && (modeKey == L"shift_tap" || modeKey == L"both")) {
                    bindContext(context);
                    if (gate_.test({Key::Printable})) {
                        *eaten = TRUE;
                        return S_OK;
                    }
                }
                shiftDown_ = false;
                shiftDirty_ = false;
            }
        } catch (...) {
            shiftDown_ = false;
            shiftDirty_ = false;
        }
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE OnKeyUp(ITfContext* context, WPARAM vk, LPARAM, BOOL* eaten) noexcept override {
        if (!eaten) return E_POINTER;
        *eaten = FALSE;
        if (!manager_ || secure_ || !context) return S_OK;
        try {
            if (isShiftKey(vk) && shiftDown_) {
                if (anyNonShiftModifierDown() || anyMouseButtonDown()) shiftDirty_ = true;
                const bool tapped = !shiftDirty_ && (GetTickCount64() - shiftDownTick_ <= 350);
                shiftDown_ = false;
                shiftDirty_ = false;
                const auto& modeKey = host_.preferences().windowsModeToggleKey;
                if (tapped && (modeKey == L"shift_tap" || modeKey == L"both")) {
                    bindContext(context);
                    if (gate_.test({Key::Printable})) {
                        toggleModeNow();
                        *eaten = TRUE;
                    }
                }
            }
        } catch (...) {}
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE OnPreservedKey(ITfContext*, REFGUID, BOOL* eaten) noexcept override {
        if (!eaten) return E_POINTER;
        *eaten = FALSE;
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE OnCompositionTerminated(TfEditCookie, ITfComposition* composition) noexcept override {
        diag::log(L"OnCompositionTerminated: same=%d", composition == composition_.Get() ? 1 : 0);
        if (composition == composition_.Get()) {
            if (host_.hasSession()) {
                try { (void)host_.handleEvent(makeJsonEvent(L"reset")); } catch (...) {}
            }
            resetComposition();
        }
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE OnSetFocus(BOOL active) noexcept override {
        shiftDown_ = false;
        shiftDirty_ = false;
        if (!active) finish();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnSetFocus(ITfDocumentMgr* dimFocus, ITfDocumentMgr*) noexcept override {
        shiftDown_ = false;
        shiftDirty_ = false;
        if (!dimFocus) {
            diag::log(L"OnSetFocus(dim): null dimFocus composing=%d", composition_ ? 1 : 0);
            finish();
            return S_OK;
        }
        // 若焦點仍位於目前活躍 context 所屬的同一個 DocumentMgr（例如 CUAS／Qt 組字通知或無焦點浮動視窗更新），
        // 必須保留進行中的組字，不可誤呼叫 finish() 中斷輸入。
        if (context_) {
            ComPtr<ITfDocumentMgr> currentDoc;
            if (SUCCEEDED(context_->GetDocumentMgr(&currentDoc)) && currentDoc.Get() == dimFocus) {
                diag::log(L"OnSetFocus(dim): same docMgr preserved composing=%d", composition_ ? 1 : 0);
                return S_OK;
            }
        }
        diag::log(L"OnSetFocus(dim): switched docMgr composing=%d", composition_ ? 1 : 0);
        finish();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnInitDocumentMgr(ITfDocumentMgr*) noexcept override { return S_OK; }
    HRESULT STDMETHODCALLTYPE OnUninitDocumentMgr(ITfDocumentMgr*) noexcept override { return S_OK; }
    HRESULT STDMETHODCALLTYPE OnPushContext(ITfContext*) noexcept override { return S_OK; }
    HRESULT STDMETHODCALLTYPE OnPopContext(ITfContext* context) noexcept override {
        if (context == context_.Get()) finish();
        return S_OK;
    }

    // ITfDisplayAttributeProvider
    HRESULT STDMETHODCALLTYPE EnumDisplayAttributeInfo(IEnumTfDisplayAttributeInfo** enumerator) noexcept override {
        return createDisplayAttributeEnum(enumerator);
    }
    HRESULT STDMETHODCALLTYPE GetDisplayAttributeInfo(REFGUID guid, ITfDisplayAttributeInfo** info) noexcept override {
        return createDisplayAttributeInfo(guid, info);
    }
};

HRESULT createService(REFIID iid, void** result) noexcept {
    auto service = Microsoft::WRL::Make<TextService>();
    return service ? service->QueryInterface(iid, result) : E_OUTOFMEMORY;
}

} // namespace esi
