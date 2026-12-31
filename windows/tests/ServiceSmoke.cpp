#include "KeyboardHost.h"
#include "TextStore.h"
#include "../resources/Resource.h"
#include <shellapi.h>
#include <winrt/base.h>
#include <iostream>
#include <fstream>
#include <chrono>
#include <iomanip>
#include <psapi.h>
#include <algorithm>
#include <vector>

using namespace esi;

static void check(HRESULT result, const char* action) {
    if (FAILED(result)) {
        std::cerr << action << " failed: " << std::hex << result << std::endl;
        throw std::runtime_error(action);
    }
}

int wmain(int argc, wchar_t** argv) try {
    if (argc == 5 && std::wstring_view(argv[1]) == L"--hold-dll") {
        auto module = LoadLibraryW(argv[2]);
        if (!module) return 3;
        std::ofstream ready(std::filesystem::path(argv[3]), std::ios::out);
        ready << "loaded" << std::endl;
        ready.close();
        const auto deadline = GetTickCount64() + 240000;
        while (!std::filesystem::exists(argv[4]) && GetTickCount64() < deadline) Sleep(100);
        FreeLibrary(module);
        return std::filesystem::exists(argv[4]) ? 0 : 4;
    }
    winrt::init_apartment(winrt::apartment_type::single_threaded);
    ComPtr<ITfInputProcessorProfiles> profiles;
    check(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr, CLSCTX_INPROC_SERVER,
                           IID_PPV_ARGS(&profiles)), "profiles");
    if (argc == 2 && std::wstring_view(argv[1]) == L"--check-unregistered") {
        ComPtr<ITfInputProcessorProfileMgr> extended;
        check(profiles.As(&extended), "profile manager");
        TF_INPUTPROCESSORPROFILE entry{};
        return extended->GetProfile(TF_PROFILETYPE_INPUTPROCESSOR, language, serviceId, profileId,
                                    nullptr, &entry) == S_OK ? 5 : 0;
    }
    BOOL enabled = FALSE;
    check(profiles->IsEnabledLanguageProfile(serviceId, language, profileId, &enabled), "profile lookup");
    if (!enabled) throw std::runtime_error("zh-TW profile disabled");
    ComPtr<ITfThreadMgr> manager;
    check(CoCreateInstance(CLSID_TF_ThreadMgr, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&manager)), "manager");
    TfClientId client{};
    check(manager->Activate(&client), "activate manager");
    ComPtr<ITfDocumentMgr> document;
    check(manager->CreateDocumentMgr(&document), "document");
    auto store = Microsoft::WRL::Make<TextStore>();
    ComPtr<ITfContext> context;
    TfEditCookie cookie{};
    check(document->CreateContext(client, 0, static_cast<ITextStoreACP*>(store.Get()), &context, &cookie), "context");
    check(document->Push(context.Get()), "push");
    check(manager->SetFocus(document.Get()), "focus");
    ComPtr<ITfInputProcessorProfileMgr> profilesEx;
    check(profiles.As(&profilesEx), "profile manager");
    const DWORD flags = TF_IPPMF_FORPROCESS | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
    const bool aiCheck = argc == 2 && std::wstring_view(argv[1]) == L"--ai-headless";
    const bool headless = aiCheck || (argc == 2 && std::wstring_view(argv[1]) == L"--headless");
    ComPtr<ITfKeystrokeMgr> keys;
    ComPtr<ITfTextInputProcessor> service;
    auto host = Microsoft::WRL::Make<KeyboardHost>();
    if (headless) {
        check(manager.As(&host->source), "focus notifications");
        check(CoCreateInstance(serviceId, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&service)), "service");
        // 驗證組字底線顯示屬性提供者可正常列舉 3 組屬性
        ComPtr<ITfDisplayAttributeProvider> attrProvider;
        check(service.As(&attrProvider), "display attribute provider");
        ComPtr<IEnumTfDisplayAttributeInfo> attrEnum;
        check(attrProvider->EnumDisplayAttributeInfo(&attrEnum), "enum display attributes");
        ULONG attrCount = 0;
        ITfDisplayAttributeInfo* attrs[4]{};
        attrEnum->Next(4, attrs, &attrCount);
        for (ULONG i = 0; i < attrCount; ++i) attrs[i]->Release();
        if (attrCount != 3) throw std::runtime_error("expected 3 display attributes");
        // 驗證已註冊的 TSF 類別包含 Win11 系統匣與現代殼層支援，避免工作列與 Win+空格鍵退回顯示「繁體」
        {
            ComPtr<ITfCategoryMgr> categoryMgr;
            check(CoCreateInstance(CLSID_TF_CategoryMgr, nullptr, CLSCTX_INPROC_SERVER,
                                   IID_PPV_ARGS(&categoryMgr)), "category manager");
            ComPtr<IEnumGUID> catEnum;
            check(categoryMgr->EnumCategoriesInItem(serviceId, &catEnum), "enum tip categories");
            bool hasImmersive = false;
            bool hasSystray = false;
            GUID cat{};
            while (catEnum->Next(1, &cat, nullptr) == S_OK) {
                if (IsEqualGUID(cat, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT)) hasImmersive = true;
                if (IsEqualGUID(cat, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT)) hasSystray = true;
            }
            if (!hasImmersive || !hasSystray) {
                throw std::runtime_error("missing Win11 IMMERSIVESUPPORT or SYSTRAYSUPPORT TSF category");
            }
        }
        // 驗證登錄檔中的 TSF LanguageProfile IconFile 與 IconIndex 指向品牌多解析度 Logo
        wchar_t iconFile[32768]{};
        DWORD iconFileBytes = sizeof(iconFile);
        DWORD iconIndex = 0;
        DWORD iconIndexBytes = sizeof(iconIndex);
        constexpr wchar_t kProfileKey[] =
            L"SOFTWARE\\Microsoft\\CTF\\TIP\\{27591ACA-8FF0-45F5-9633-26E9910BAF83}"
            L"\\LanguageProfile\\0x00000404\\{AEB6AD0C-65D3-4313-B8A4-4B8FC764280E}";
        if (RegGetValueW(HKEY_LOCAL_MACHINE, kProfileKey, L"IconFile", RRF_RT_REG_SZ,
                         nullptr, iconFile, &iconFileBytes) != ERROR_SUCCESS || !iconFile[0]) {
            throw std::runtime_error("TSF LanguageProfile IconFile missing from registry");
        }
        if (RegGetValueW(HKEY_LOCAL_MACHINE, kProfileKey, L"IconIndex", RRF_RT_REG_DWORD,
                         nullptr, &iconIndex, &iconIndexBytes) != ERROR_SUCCESS ||
            iconIndex != static_cast<DWORD>(static_cast<INT>(-IDI_PROFILE_ICON))) {
            throw std::runtime_error("TSF LanguageProfile IconIndex mismatch");
        }
        const UINT iconCount = ExtractIconExW(iconFile, -1, nullptr, nullptr, 0);
        HICON brandIcon = nullptr;
        if (iconCount < 3 ||
            ExtractIconExW(iconFile, static_cast<int>(iconIndex), &brandIcon, nullptr, 1) < 1 || !brandIcon) {
            throw std::runtime_error("brand logo icon resource missing from registered IconFile");
        }
        DestroyIcon(brandIcon);
        ComPtr<ITfClientId> ids;
        check(manager.As(&ids), "client identifiers");
        TfClientId tip{};
        check(ids->GetClientId(serviceId, &tip), "TIP identifier");
        check(service->Activate(host.Get(), tip), "activate in test host");
        if (!host->sink) throw std::runtime_error("missing keyboard sink");
    } else {
        check(profilesEx->ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR, language, serviceId,
                                          profileId, nullptr, flags), "activate profile");
        check(manager.As(&keys), "keystroke manager");
        CLSID foreground{};
        check(keys->GetForeground(&foreground), "foreground keyboard");
        if (foreground != serviceId) throw std::runtime_error("TIP not in foreground");
    }
    std::vector<double> timings;
    auto press = [&](WPARAM vk, bool expected = true) {
        const auto started = std::chrono::steady_clock::now();
        BOOL eaten = FALSE;
        if (headless) {
            check(host->sink->OnTestKeyDown(context.Get(), vk, 1, &eaten), "test key");
            if (eaten) check(host->sink->OnKeyDown(context.Get(), vk, 1, &eaten), "key");
        } else {
            check(keys->TestKeyDown(vk, 1, &eaten), "test key");
            if (eaten) check(keys->KeyDown(vk, 1, &eaten), "key");
        }
        if (eaten) timings.push_back(std::chrono::duration<double, std::milli>(
            std::chrono::steady_clock::now() - started).count());
        if (!!eaten != expected) {
            std::cerr << "Unexpected key handling " << vk << ", expected " << expected << ", text length " << store->text.size() << std::endl;
            throw std::runtime_error("keystroke");
        }
    };
    if (aiCheck) {
        const auto typeSentence = [&] {
            for (char c : std::string_view("JI3RUP WU0 CP3A;6J032U03Y94CJO6SU3"))
                press(c == ';' ? VK_OEM_1 : static_cast<WPARAM>(c));
        };
        typeSentence();
        const std::wstring original = L"我今天很忙晚點再回你";
        if (store->text != original) throw std::runtime_error("unexpected preedit before AI");
        const auto deadline = GetTickCount64() + 6500;
        while (GetTickCount64() < deadline) {
            MSG message{};
            while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&message);
            Sleep(5);
        }
        press(VK_RETURN);
        auto committed = store->text;
        if (committed.empty() || committed.back() != L'。')
            throw std::runtime_error("AI punctuation did not reach the TSF commit");
        committed.pop_back();
        committed.erase(std::remove_if(committed.begin(), committed.end(),
            [](wchar_t c) { return c == L'，' || c == L'、'; }), committed.end());
        if (committed != original) throw std::runtime_error("AI punctuation changed original text");
        typeSentence();
        press(VK_ESCAPE);
        const auto immediatelyAfterEscape = store->text;
        const auto stale = GetTickCount64() + 400;
        while (GetTickCount64() < stale) {
            MSG message{};
            while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&message);
            Sleep(5);
        }
        if (store->text != immediatelyAfterEscape) throw std::runtime_error("AI result reached a canceled composition");
        check(service->Deactivate(), "deactivate");
        check(document->Pop(TF_POPF_ALL), "pop");
        check(manager->Deactivate(), "deactivate manager");
        std::cout << "Background AI punctuation reached a native TSF commit; canceled composition stayed closed" << std::endl;
        return 0;
    }
    for (char c : std::string("SU3CL3")) press(c);
    if (store->text != L"你好") throw std::runtime_error("preedit");
    if (headless) {
        press(VK_LEFT);
        if (store->selection.acpStart != 1 || store->selection.acpEnd != 2)
            throw std::runtime_error("first Left did not select the last character");
        for (const auto arrow : {VK_UP, VK_DOWN}) {
            press(arrow);
            ComPtr<ITfCandidateListUIElement> menu;
            check(host->element.As(&menu), "host-owned candidate list");
            UINT selected{}, page{};
            check(menu->GetSelection(&selected), "candidate selection");
            check(menu->GetCurrentPage(&page), "candidate page");
            if (selected != 0 || page != 0) throw std::runtime_error("candidate list did not open on page one");
            press(VK_ESCAPE);
            if (host->element) throw std::runtime_error("candidate list did not close");
        }
        press(VK_BACK);
        if (store->text != L"好") throw std::runtime_error("Backspace did not delete left of selection");
        press(VK_ESCAPE);
        if (!store->text.empty()) throw std::runtime_error("inline cancellation left text");
        for (char c : std::string("SU3CL3")) press(c);
    }
    press(VK_RETURN);
    press(VK_RETURN, false);
    if (store->text != L"你好") throw std::runtime_error("duplicate commit");
    press('S');
    press(VK_ESCAPE);
    if (store->text != L"你好") throw std::runtime_error("cancel");
    for (char c : std::string("G3M")) press(c);
    press(VK_OEM_2);
    for (char c : std::string("4API")) press(c);
    press(VK_RETURN);
    if (store->text != L"你好使用 api") throw std::runtime_error("mixed text");
    for (char c : std::string("U H4")) press(c);
    if (store->text != L"你好使用 api一次") throw std::runtime_error("first tone");
    press(VK_BACK);
    if (store->text != L"你好使用 api一") throw std::runtime_error("backspace");
    press(VK_ESCAPE);
    if (store->text != L"你好使用 api") throw std::runtime_error("cancel after delete");
    store->selection.acpStart = 0;
    const auto selected = store->text;
    press('S');
    press(VK_ESCAPE);
    if (store->text != selected) throw std::runtime_error("selected text lost on cancel");
    store->selection.acpStart = store->selection.acpEnd;
    press('S');
    std::cout << "Composition, commit, mixed input, first tone and cancellation passed" << std::endl;
    ComPtr<ITfDocumentMgr> passwordDocument;
    check(manager->CreateDocumentMgr(&passwordDocument), "password document");
    auto password = Microsoft::WRL::Make<TextStore>();
    password->scope = IS_PASSWORD;
    ComPtr<ITfContext> passwordContext;
    check(passwordDocument->CreateContext(client, 0, static_cast<ITextStoreACP*>(password.Get()),
                                          &passwordContext, &cookie), "password context");
    check(passwordDocument->Push(passwordContext.Get()), "push password");
    if (headless) check(host->sink->OnSetFocus(FALSE), "keyboard blur");
    check(manager->SetFocus(passwordDocument.Get()), "focus password");
    context.Swap(passwordContext);
    if (headless) check(host->sink->OnSetFocus(TRUE), "keyboard focus");
    const auto before = store->text;
    press(VK_RETURN, false);
    press('S', false);
    if (!password->text.empty() || store->text != before) throw std::runtime_error("password changed");
    check(manager->SetFocus(document.Get()), "restore document");
    context.Swap(passwordContext);
    press(VK_RETURN, false);
    check(passwordDocument->Pop(TF_POPF_ALL), "pop password");

    // 模擬 CUAS 暫時性上下文（如 Qt／LINE 等 IMM32 橋接桌面程式）：
    // 未建立組字前 GetSelection 回傳 TS_E_NOSELECTION，且所有寫入（含組字與直接送字）皆須經由 Composition 完成。
    {
        ComPtr<ITfDocumentMgr> cuasDocument;
        check(manager->CreateDocumentMgr(&cuasDocument), "cuas document");
        auto cuasStore = Microsoft::WRL::Make<TextStore>();
        cuasStore->staticFlags = TS_SS_NOHIDDENTEXT | TS_SS_TRANSITORY;
        cuasStore->failGetSelectionWithoutComposition = true;
        cuasStore->requireCompositionForSetText = true;
        ComPtr<ITfContext> cuasContext;
        check(cuasDocument->CreateContext(client, 0, static_cast<ITextStoreACP*>(cuasStore.Get()),
                                          &cuasContext, &cookie), "cuas context");
        check(cuasDocument->Push(cuasContext.Get()), "push cuas");
        if (headless) check(host->sink->OnSetFocus(FALSE), "blur before cuas");
        check(manager->SetFocus(cuasDocument.Get()), "focus cuas");
        context.Swap(cuasContext);
        if (headless) check(host->sink->OnSetFocus(TRUE), "focus cuas sink");

        // 1. 中文組字與送出
        for (char c : std::string_view("SU3CL3")) press(c);
        if (cuasStore->text != L"你好") throw std::runtime_error("CUAS preedit failed");
        press(VK_RETURN);
        if (cuasStore->text != L"你好" || cuasStore->activeCompositions != 0)
            throw std::runtime_error("CUAS commit did not end composition cleanly");

        // 2. 非組字直接送出數字鍵（須自動包在 StartComposition -> SetText -> EndComposition 內）
        const int startsBeforeDigit = cuasStore->compositionStarts;
        const int endsBeforeDigit = cuasStore->compositionEnds;
        press(VK_NUMPAD7);
        if (cuasStore->text != L"你好7" ||
            cuasStore->compositionStarts <= startsBeforeDigit ||
            cuasStore->compositionEnds <= endsBeforeDigit ||
            cuasStore->activeCompositions != 0) {
            throw std::runtime_error("CUAS direct commit did not go through composition lifecycle");
        }

        // 3. 驗證同一個 ITfContext*（如 Edge／VS Code／LINE）由唯讀或密碼狀態切回可編輯後，不會鎖死在英文
        cuasStore->dynamicFlags = TS_SD_READONLY;
        press('S', false);
        cuasStore->dynamicFlags = 0;
        for (char c : std::string_view("SU3")) press(c);
        if (cuasStore->text != L"你好7你") throw std::runtime_error("Same ITfContext stuck in ReadOnly after focus moved to input");

        // 4. 驗證組字期間收到同一 DocumentMgr 的 OnSetFocus 或 OnPushContext（LINE／CUAS 常見通知）不會中斷組字
        if (headless) {
            ComPtr<ITfThreadMgrEventSink> threadSink;
            check(service.As(&threadSink), "thread event sink");
            check(threadSink->OnSetFocus(cuasDocument.Get(), cuasDocument.Get()), "same docmgr focus");
            check(threadSink->OnPushContext(context.Get()), "push context notification");
        } else {
            check(manager->SetFocus(cuasDocument.Get()), "re-focus same cuas document");
        }
        for (char c : std::string_view("CL3")) press(c);
        press(VK_RETURN);
        if (cuasStore->text != L"你好7你好" || cuasStore->activeCompositions != 0) {
            throw std::runtime_error("Same-DocumentMgr focus or push notification killed active composition");
        }

        // 5. 驗證同一個 ITfContext* 切換密碼欄與一般欄可即時恢復組字（即使無組字選取範圍亦能偵測）
        cuasStore->scope = IS_PASSWORD;
        press('S', false);
        cuasStore->scope = IS_DEFAULT;
        for (char c : std::string_view("SU3")) press(c);
        press(VK_RETURN);
        if (cuasStore->text != L"你好7你好你") {
            throw std::runtime_error("Same ITfContext stuck after leaving password field");
        }

        // 6. 切回原文件還原後續測試
        if (headless) check(host->sink->OnSetFocus(FALSE), "blur cuas");
        check(manager->SetFocus(document.Get()), "restore document after cuas");
        context.Swap(cuasContext);
        if (headless) check(host->sink->OnSetFocus(TRUE), "focus main after cuas");
        check(cuasDocument->Pop(TF_POPF_ALL), "pop cuas");

        // 7. 驗證原生 TSF 同一個 ITfContext*（如 Edge／VS Code）由唯讀／密碼狀態切回一般欄位後可正常組字
        const auto nativeBefore = store->text;
        store->dynamicFlags = TS_SD_READONLY;
        press('S', false);
        store->dynamicFlags = 0;
        store->scope = IS_PASSWORD;
        press('S', false);
        store->scope = IS_DEFAULT;
        for (char c : std::string_view("SU3")) press(c);
        press(VK_ESCAPE);
        if (store->text != nativeBefore) {
            throw std::runtime_error("Native same-context field recovery corrupted document text");
        }
    }
    if (headless) {
        press('G');
        press('4');
        press(VK_DOWN);
        ComPtr<ITfCandidateListUIElementBehavior> menu;
        check(host->element.As(&menu), "candidate behavior");
        UINT count{}, beforePages{}, afterPages{}, page{};
        check(menu->GetCount(&count), "candidate count");
        check(menu->GetPageIndex(nullptr, 0, &beforePages), "initial pages");
        if (count <= 8 || beforePages < 2) throw std::runtime_error("need multiple candidate pages");
        press(VK_RIGHT);
        check(menu->GetPageIndex(nullptr, 0, &afterPages), "expanded pages");
        if (afterPages >= beforePages) throw std::runtime_error("four columns did not expand");
        if (afterPages > 1) {
            press(VK_NEXT);
            check(menu->GetCurrentPage(&page), "page after Page Down");
            if (page != 1) throw std::runtime_error("Page Down did not advance");
        }
        check(menu->SetSelection(0), "host highlight");
        UINT selected{};
        check(menu->GetSelection(&selected), "highlight result");
        if (selected) throw std::runtime_error("host highlight did not move");
        press('1');
        if (host->element) throw std::runtime_error("number key did not choose candidate");
        if (!host->updates) throw std::runtime_error("host did not receive UI updates");
        press(VK_ESCAPE);
        const size_t previous = timings.size();
        const auto length = store->text.size();
        for (int sequence = 0; sequence < 256; ++sequence) {
            for (char c : std::string_view("SU3CL3")) press(c);
            press(VK_RETURN);
        }
        if (store->text.size() != length + 512 ||
            store->text.substr(store->text.size()-2) != L"你好")
            throw std::runtime_error("continued input lost or duplicated committed text");
        const auto cold = timings.front();
        timings.erase(timings.begin(), timings.begin() + static_cast<std::ptrdiff_t>(previous));
        std::sort(timings.begin(), timings.end());
        PROCESS_MEMORY_COUNTERS memory{};
        const bool measured = GetProcessMemoryInfo(GetCurrentProcess(), &memory, sizeof(memory)) != FALSE;
        std::cout << std::fixed << std::setprecision(2) << "TSF metrics: "
                  << timings.size() << " handled keys, first " << cold << " ms, p50 "
                  << timings[(timings.size()-1)/2] << " ms, p95 "
                  << timings[(timings.size()-1)*95/100] << " ms";
        if (measured) std::cout << ", working set "
                                << static_cast<double>(memory.WorkingSetSize) / 1048576 << " MiB";
        std::cout << std::endl;
        check(service->Deactivate(), "deactivate");
    }
    else check(profilesEx->DeactivateProfile(TF_PROFILETYPE_INPUTPROCESSOR, language, serviceId,
                                        profileId, nullptr, flags), "deactivate profile");
    check(document->Pop(TF_POPF_ALL), "pop");
    check(manager->Deactivate(), "deactivate manager");
    std::cout << "TSF composition, commit, cancellation, focus and password checks passed" << std::endl;
    return 0;
} catch (const std::exception& e) {
    std::cerr << e.what() << std::endl;
    return 1;
} catch (...) {
    return 2;
}
