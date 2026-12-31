#pragma once
#include "../tsf/Service.h"
#include <inputscope.h>
#include <algorithm>
#include <string>

// In-memory host. MSCTF supplies the real context, ranges, edit locks and composition.
class TextStore final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>,
    ITextStoreACP, ITfContextOwnerCompositionSink, ITfInputScope> {
    esi::ComPtr<ITextStoreACPSink> sink_;
    bool requested_ = false;
public:
    std::wstring text;
    TS_SELECTION_ACP selection{0, 0, {TS_AE_NONE, FALSE}};
    InputScope scope = IS_DEFAULT;
    DWORD dynamicFlags = 0;
    DWORD staticFlags = TS_SS_NOHIDDENTEXT;
    bool failGetSelectionWithoutComposition = false;
    bool requireCompositionForSetText = false;
    int activeCompositions = 0;
    int compositionStarts = 0;
    int compositionEnds = 0;

    STDMETHOD(OnStartComposition)(ITfCompositionView*, BOOL* ok) override {
        if (ok) *ok = TRUE;
        ++activeCompositions;
        ++compositionStarts;
        return S_OK;
    }
    STDMETHOD(OnUpdateComposition)(ITfCompositionView*, ITfRange*) override { return S_OK; }
    STDMETHOD(OnEndComposition)(ITfCompositionView*) override {
        if (activeCompositions > 0) --activeCompositions;
        ++compositionEnds;
        return S_OK;
    }

    STDMETHOD(AdviseSink)(REFIID iid, IUnknown* sink, DWORD) override {
        if (iid != IID_ITextStoreACPSink) return E_NOINTERFACE;
        sink_.Reset();
        return sink->QueryInterface(IID_PPV_ARGS(&sink_));
    }
    STDMETHOD(UnadviseSink)(IUnknown*) override { sink_.Reset(); return S_OK; }
    STDMETHOD(RequestLock)(DWORD flags, HRESULT* result) override {
        if (!sink_) return E_UNEXPECTED;
        *result = sink_->OnLockGranted(flags);
        return S_OK;
    }
    STDMETHOD(GetStatus)(TS_STATUS* status) override {
        *status = {dynamicFlags, staticFlags};
        return S_OK;
    }
    STDMETHOD(QueryInsert)(LONG start, LONG end, ULONG, LONG* a, LONG* b) override {
        *a = start;
        *b = end;
        return S_OK;
    }
    STDMETHOD(GetSelection)(ULONG, ULONG count, TS_SELECTION_ACP* out, ULONG* fetched) override {
        if (failGetSelectionWithoutComposition && activeCompositions == 0) {
            *fetched = 0;
            return TS_E_NOSELECTION;
        }
        *fetched = count ? 1 : 0;
        if (count) *out = selection;
        return S_OK;
    }
    STDMETHOD(SetSelection)(ULONG count, const TS_SELECTION_ACP* replacement) override {
        if (count != 1) return E_INVALIDARG;
        selection = *replacement;
        return S_OK;
    }
    STDMETHOD(GetText)(LONG start, LONG end, WCHAR* out, ULONG capacity, ULONG* copied,
                       TS_RUNINFO* runs, ULONG maxRuns, ULONG* used, LONG* next) override {
        if (end < 0) end = static_cast<LONG>(text.size());
        if (start < 0 || start > end || end > static_cast<LONG>(text.size())) return TS_E_INVALIDPOS;
        ULONG length = static_cast<ULONG>(end - start);
        if (capacity) {
            length = std::min(capacity, length);
            text.copy(out, length, start);
        }
        if (copied) *copied = capacity ? length : 0;
        if (used) *used = maxRuns && length ? 1 : 0;
        if (maxRuns && length) *runs = {length, TS_RT_PLAIN};
        *next = start + length;
        return S_OK;
    }
    STDMETHOD(SetText)(DWORD, LONG start, LONG end, const WCHAR* replacement, ULONG size,
                       TS_TEXTCHANGE* change) override {
        if (requireCompositionForSetText && activeCompositions == 0) return E_FAIL;
        if (start < 0 || start > end || end > static_cast<LONG>(text.size())) return TS_E_INVALIDPOS;
        text.replace(start, end - start, replacement ? replacement : L"", size);
        auto after = start + static_cast<LONG>(size);
        if (change) *change = {start, end, after};
        selection.acpStart = selection.acpEnd = after;
        return S_OK;
    }
    STDMETHOD(InsertTextAtSelection)(DWORD flags, const WCHAR* replacement, ULONG size,
                                    LONG* start, LONG* end, TS_TEXTCHANGE* change) override {
        if (start) *start = selection.acpStart;
        if (end) *end = selection.acpStart + static_cast<LONG>(size);
        if (flags & TS_IAS_QUERYONLY) return S_OK;
        return SetText(0, selection.acpStart, selection.acpEnd, replacement, size, change);
    }
    STDMETHOD(GetEndACP)(LONG* end) override { *end = static_cast<LONG>(text.size()); return S_OK; }
    STDMETHOD(GetActiveView)(TsViewCookie* view) override { *view = 1; return S_OK; }
    STDMETHOD(GetWnd)(TsViewCookie, HWND* window) override { *window = nullptr; return S_OK; }
    STDMETHOD(GetTextExt)(TsViewCookie, LONG, LONG, RECT*, BOOL*) override { return TS_E_NOLAYOUT; }
    STDMETHOD(GetScreenExt)(TsViewCookie, RECT* rect) override { *rect = {}; return S_OK; }
    STDMETHOD(GetACPFromPoint)(TsViewCookie, const POINT*, DWORD, LONG*) override { return E_NOTIMPL; }
    STDMETHOD(GetFormattedText)(LONG, LONG, IDataObject**) override { return E_NOTIMPL; }
    STDMETHOD(GetEmbedded)(LONG, REFGUID, REFIID, IUnknown**) override { return E_NOTIMPL; }
    STDMETHOD(QueryInsertEmbedded)(const GUID*, const FORMATETC*, BOOL* ok) override { *ok = FALSE; return S_OK; }
    STDMETHOD(InsertEmbedded)(DWORD, LONG, LONG, IDataObject*, TS_TEXTCHANGE*) override { return E_NOTIMPL; }
    STDMETHOD(InsertEmbeddedAtSelection)(DWORD, IDataObject*, LONG*, LONG*, TS_TEXTCHANGE*) override { return E_NOTIMPL; }
    STDMETHOD(RequestSupportedAttrs)(DWORD, ULONG count, const TS_ATTRID* ids) override {
        requested_ = !count;
        for (ULONG i = 0; i < count; ++i) requested_ |= ids[i] == GUID_PROP_INPUTSCOPE;
        return S_OK;
    }
    STDMETHOD(RequestAttrsAtPosition)(LONG, ULONG count, const TS_ATTRID* ids, DWORD flags) override {
        return RequestSupportedAttrs(flags, count, ids);
    }
    STDMETHOD(RequestAttrsTransitioningAtPosition)(LONG, ULONG, const TS_ATTRID*, DWORD) override {
        requested_ = false;
        return S_OK;
    }
    STDMETHOD(FindNextAttrTransition)(LONG, LONG halt, ULONG, const TS_ATTRID*, DWORD,
                                      LONG* next, BOOL* found, LONG* offset) override {
        *next = halt;
        *found = FALSE;
        *offset = 0;
        return S_OK;
    }
    STDMETHOD(RetrieveRequestedAttrs)(ULONG count, TS_ATTRVAL* values, ULONG* fetched) override {
        *fetched = 0;
        if (!count || !requested_) return S_OK;
        requested_ = false;
        values[0] = {};
        values[0].idAttr = GUID_PROP_INPUTSCOPE;
        values[0].varValue.vt = VT_UNKNOWN;
        values[0].varValue.punkVal = static_cast<ITfInputScope*>(this);
        AddRef();
        *fetched = 1;
        return S_OK;
    }
    STDMETHOD(GetInputScopes)(InputScope** scopes, UINT* count) override {
        *scopes = static_cast<InputScope*>(CoTaskMemAlloc(sizeof(InputScope)));
        if (!*scopes) return E_OUTOFMEMORY;
        **scopes = scope;
        *count = 1;
        return S_OK;
    }
    STDMETHOD(GetPhrase)(BSTR**, UINT*) override { return E_NOTIMPL; }
    STDMETHOD(GetRegularExpression)(BSTR*) override { return E_NOTIMPL; }
    STDMETHOD(GetSRGS)(BSTR*) override { return E_NOTIMPL; }
    STDMETHOD(GetXML)(BSTR*) override { return E_NOTIMPL; }
};
