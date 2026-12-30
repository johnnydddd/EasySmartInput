#pragma once
#include "../tsf/Service.h"

// Headless runners do not have a foreground zh-TW desktop. Keep Windows'
// document manager and focus notifications, but capture the keyboard sink locally.
class KeyboardHost final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>,
    ITfThreadMgr, ITfSource, ITfKeystrokeMgr, ITfUIElementMgr> {
public:
    esi::ComPtr<ITfSource> source;
    esi::ComPtr<ITfKeyEventSink> sink;
    esi::ComPtr<ITfUIElement> element;
    UINT updates = 0;
    STDMETHOD(BeginUIElement)(ITfUIElement* ui, BOOL* show, DWORD* id) override {
        if (element) return E_UNEXPECTED;
        element = ui;
        *show = FALSE;
        *id = 1;
        return S_OK;
    }
    STDMETHOD(UpdateUIElement)(DWORD id) override {
        if (id != 1 || !element) return E_INVALIDARG;
        ++updates;
        return S_OK;
    }
    STDMETHOD(EndUIElement)(DWORD id) override {
        if (id != 1 || !element) return E_INVALIDARG;
        element.Reset();
        return S_OK;
    }
    STDMETHOD(GetUIElement)(DWORD id, ITfUIElement** ui) override {
        return id == 1 ? element.CopyTo(ui) : E_INVALIDARG;
    }
    STDMETHOD(EnumUIElements)(IEnumTfUIElements**) override { return E_NOTIMPL; }
    STDMETHOD(AdviseSink)(REFIID iid, IUnknown* object, DWORD* id) override {
        return source->AdviseSink(iid, object, id);
    }
    STDMETHOD(UnadviseSink)(DWORD id) override { return source->UnadviseSink(id); }
    STDMETHOD(AdviseKeyEventSink)(TfClientId, ITfKeyEventSink* handler, BOOL) override {
        sink = handler;
        return S_OK;
    }
    STDMETHOD(UnadviseKeyEventSink)(TfClientId) override { sink.Reset(); return S_OK; }
    STDMETHOD(Activate)(TfClientId*) override { return E_NOTIMPL; }
    STDMETHOD(Deactivate)() override { return E_NOTIMPL; }
    STDMETHOD(CreateDocumentMgr)(ITfDocumentMgr**) override { return E_NOTIMPL; }
    STDMETHOD(EnumDocumentMgrs)(IEnumTfDocumentMgrs**) override { return E_NOTIMPL; }
    STDMETHOD(GetFocus)(ITfDocumentMgr**) override { return E_NOTIMPL; }
    STDMETHOD(SetFocus)(ITfDocumentMgr*) override { return E_NOTIMPL; }
    STDMETHOD(AssociateFocus)(HWND, ITfDocumentMgr*, ITfDocumentMgr**) override { return E_NOTIMPL; }
    STDMETHOD(IsThreadFocus)(BOOL*) override { return E_NOTIMPL; }
    STDMETHOD(GetFunctionProvider)(REFCLSID, ITfFunctionProvider**) override { return E_NOTIMPL; }
    STDMETHOD(EnumFunctionProviders)(IEnumTfFunctionProviders**) override { return E_NOTIMPL; }
    STDMETHOD(GetGlobalCompartment)(ITfCompartmentMgr**) override { return E_NOTIMPL; }
    STDMETHOD(GetForeground)(CLSID*) override { return E_NOTIMPL; }
    STDMETHOD(TestKeyDown)(WPARAM, LPARAM, BOOL*) override { return E_NOTIMPL; }
    STDMETHOD(KeyDown)(WPARAM, LPARAM, BOOL*) override { return E_NOTIMPL; }
    STDMETHOD(TestKeyUp)(WPARAM, LPARAM, BOOL*) override { return E_NOTIMPL; }
    STDMETHOD(KeyUp)(WPARAM, LPARAM, BOOL*) override { return E_NOTIMPL; }
    STDMETHOD(GetPreservedKey)(ITfContext*, const TF_PRESERVEDKEY*, GUID*) override { return E_NOTIMPL; }
    STDMETHOD(IsPreservedKey)(REFGUID, const TF_PRESERVEDKEY*, BOOL*) override { return E_NOTIMPL; }
    STDMETHOD(PreserveKey)(TfClientId, REFGUID, const TF_PRESERVEDKEY*, const WCHAR*, ULONG) override { return E_NOTIMPL; }
    STDMETHOD(UnpreserveKey)(REFGUID, const TF_PRESERVEDKEY*) override { return E_NOTIMPL; }
    STDMETHOD(SetPreservedKeyDescription)(REFGUID, const WCHAR*, ULONG) override { return E_NOTIMPL; }
    STDMETHOD(GetPreservedKeyDescription)(REFGUID, BSTR*) override { return E_NOTIMPL; }
    STDMETHOD(SimulatePreservedKey)(ITfContext*, REFGUID, BOOL*) override { return E_NOTIMPL; }
};
