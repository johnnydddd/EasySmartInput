#include "../tsf/Engine.h"
#include <windows.h>
#include <commctrl.h>
#include <commdlg.h>
#include <array>
#include <fstream>

namespace {
using namespace esi;
enum Control { Packs = 100, Punctuation, Emoji, Snippets, Rows, Save, Library,
               Entries, Reading, Text, Upsert, Remove, Export, Import, Reload, NewEntry, LocalAi };

class Settings {
    std::filesystem::path resources_;
    Engine engine_;
    HWND window_ = nullptr;
    HFONT font_ = nullptr;
    UINT dpi_ = 96;
    std::vector<UINT> packIds_;
    std::vector<json::JsonObject> entries_;

    HWND control(int id) const { return GetDlgItem(window_, id); }
    int scale(int value) const { return MulDiv(value, static_cast<int>(dpi_), 96); }

    HWND add(const wchar_t* kind, const wchar_t* title, DWORD style, int id,
             int x, int y, int w, int h, DWORD extended = 0) {
        auto handle = CreateWindowExW(extended, kind, title, WS_CHILD | WS_VISIBLE | style,
            scale(x), scale(y), scale(w), scale(h), window_,
            reinterpret_cast<HMENU>(static_cast<INT_PTR>(id)),
            GetModuleHandleW(nullptr), nullptr);
        if (!handle) throw std::runtime_error("Cannot create settings control");
        SendMessageW(handle, WM_SETFONT, reinterpret_cast<WPARAM>(font_), TRUE);
        return handle;
    }

    void label(const wchar_t* text, int x, int y, int width) {
        add(L"STATIC", text, 0, 0, x, y, width, 24);
    }

    void button(const wchar_t* text, int id, int x, int y, int width) {
        add(L"BUTTON", text, WS_TABSTOP | BS_PUSHBUTTON, id, x, y, width, 28);
    }

    void options(int id, std::initializer_list<const wchar_t*> choices, int x, int y, int width) {
        auto combo = add(L"COMBOBOX", L"", WS_TABSTOP | CBS_DROPDOWNLIST | WS_VSCROLL, id, x, y, width, 200);
        for (auto label : choices) SendMessageW(combo, CB_ADDSTRING, 0, reinterpret_cast<LPARAM>(label));
        SendMessageW(combo, CB_SETCURSEL, 0, 0);
    }

    static std::wstring value(HWND handle) {
        const int length = GetWindowTextLengthW(handle);
        std::wstring text(static_cast<size_t>(length) + 1, L'\0');
        text.resize(GetWindowTextW(handle, text.data(), length + 1));
        return text;
    }

    size_t selected(int id, UINT message) const {
        return static_cast<size_t>(SendMessageW(control(id), message, 0, 0));
    }

    void create() {
        dpi_ = GetDpiForWindow(window_);
        if (!dpi_) dpi_ = 96;
        font_ = CreateFontW(-scale(15), 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE,
            DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, DEFAULT_PITCH,
            L"Microsoft JhengHei UI");
        label(L"專業詞庫", 16, 16, 240);
        auto packs = add(WC_LISTVIEWW, L"", WS_TABSTOP | LVS_REPORT | LVS_NOCOLUMNHEADER | LVS_SINGLESEL,
                         Packs, 16, 42, 242, 292, WS_EX_CLIENTEDGE);
        ListView_SetExtendedListViewStyle(packs, LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT);
        wchar_t name[] = L"詞庫";
        LVCOLUMNW column{LVCF_WIDTH | LVCF_TEXT, 0, scale(214), name};
        ListView_InsertColumn(packs, 0, &column);
        label(L"標點", 16, 350, 55);
        options(Punctuation, {L"半形", L"全形", L"智慧"}, 75, 345, 183);
        label(L"每欄候選", 16, 382, 80);
        options(Rows, {L"3", L"4", L"5", L"6", L"7", L"8", L"9", L"10", L"11", L"12"},
                110, 378, 148);
        add(L"BUTTON", L"Emoji 候選", WS_TABSTOP | BS_AUTOCHECKBOX, Emoji, 16, 411, 112, 24);
        add(L"BUTTON", L"啟用快捷片語", WS_TABSTOP | BS_AUTOCHECKBOX, Snippets, 128, 411, 132, 24);
        button(L"儲存設定", Save, 16, 446, 112);
        button(L"重新載入", Reload, 146, 446, 112);

        label(L"個人資料", 278, 16, 325);
        options(Library, {L"快捷片語", L"個人中文詞庫", L"已置頂候選"}, 278, 42, 331);
        add(L"LISTBOX", L"", WS_TABSTOP | WS_VSCROLL | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT,
            Entries, 278, 75, 331, 221, WS_EX_CLIENTEDGE);
        label(L"代號／注音讀音", 278, 305, 160);
        add(L"EDIT", L"", WS_TABSTOP | ES_AUTOHSCROLL, Reading, 278, 328, 331, 24, WS_EX_CLIENTEDGE);
        label(L"文字", 278, 360, 160);
        add(L"EDIT", L"", WS_TABSTOP | ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | WS_VSCROLL,
            Text, 278, 382, 331, 57, WS_EX_CLIENTEDGE);
        button(L"新增／更新", Upsert, 278, 446, 104);
        button(L"移除", Remove, 390, 446, 92);
        add(L"BUTTON", L"啟用本機 AI", WS_TABSTOP | BS_AUTOCHECKBOX, LocalAi, 16, 489, 115, 24);
        button(L"新增一筆", NewEntry, 146, 486, 112);
        button(L"匯出備份", Export, 278, 489, 155);
        button(L"還原備份", Import, 453, 489, 156);
        loadCatalog();
        reload();
    }

    void loadCatalog() {
        std::ifstream file(resources_ / L"dictionaries" / L"domains.json", std::ios::binary);
        if (!file) throw std::runtime_error("Missing domain catalog");
        const std::string bytes((std::istreambuf_iterator<char>(file)), {});
        for (auto entry : json::JsonArray::Parse(winrt::to_hstring(bytes))) {
            const auto pack = entry.GetObject();
            const UINT id = static_cast<UINT>(pack.GetNamedNumber(L"id"));
            if (id >= 21) continue;
            std::wstring label(pack.GetNamedString(L"name"));
            LVITEMW row{};
            row.mask = LVIF_TEXT;
            row.iItem = static_cast<int>(packIds_.size());
            row.pszText = label.data();
            if (ListView_InsertItem(control(Packs), &row) < 0) throw std::runtime_error("Cannot display domain");
            packIds_.push_back(id);
        }
    }

    void reload() {
        const auto settings = engine_.checked(event(L"get_settings"));
        const auto prefs = settings.GetNamedObject(L"preferences");
        std::array<bool, 64> enabled{};
        for (auto entry : settings.GetNamedArray(L"active_domains")) {
            const auto id = static_cast<size_t>(entry.GetNumber());
            if (id < enabled.size()) enabled[id] = true;
        }
        for (size_t row = 0; row < packIds_.size(); ++row)
            ListView_SetCheckState(control(Packs), static_cast<int>(row), enabled[packIds_[row]]);
        const auto punctuation = prefs.GetNamedString(L"punctuation_width");
        SendMessageW(control(Punctuation), CB_SETCURSEL, punctuation == L"half" ? 0 : punctuation == L"full" ? 1 : 2, 0);
        SendMessageW(control(Rows), CB_SETCURSEL, static_cast<WPARAM>(prefs.GetNamedNumber(L"candidate_page_size")) - 3, 0);
        CheckDlgButton(window_, Emoji, prefs.GetNamedBoolean(L"emoji_enabled") ? BST_CHECKED : BST_UNCHECKED);
        CheckDlgButton(window_, Snippets, prefs.GetNamedBoolean(L"snippets_enabled") ? BST_CHECKED : BST_UNCHECKED);
        CheckDlgButton(window_, LocalAi, prefs.GetNamedBoolean(L"ai_candidate_ranking_enabled") ? BST_CHECKED : BST_UNCHECKED);
        loadEntries(settings);
    }

    void loadEntries(const json::JsonObject& settings) {
        const auto mode = selected(Library, CB_GETCURSEL);
        const auto listKey = mode == 0 ? L"snippets" : mode == 1 ? L"user_phrases" : L"pinned_candidates";
        auto list = control(Entries);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        entries_.clear();
        for (auto entry : settings.GetNamedArray(listKey)) {
            auto item = entry.GetObject();
            const auto name = item.GetNamedString(mode == 0 ? L"trigger" : L"text");
            const auto reading = item.GetNamedString(mode == 0 ? L"expansion" : L"reading");
            const std::wstring title = std::wstring(name) + L"  ·  " + std::wstring(reading);
            SendMessageW(list, LB_ADDSTRING, 0, reinterpret_cast<LPARAM>(title.c_str()));
            entries_.push_back(item);
        }
        EnableWindow(control(Upsert), mode != 2);
        EnableWindow(control(NewEntry), mode != 2);
        SendMessageW(control(Reading), EM_SETREADONLY, mode == 2, 0);
        SendMessageW(control(Text), EM_SETREADONLY, mode == 2, 0);
        SetWindowTextW(control(Reading), L"");
        SetWindowTextW(control(Text), L"");
        EnableWindow(control(Remove), FALSE);
    }

    void save() {
        auto update = event(L"update_typing_preferences");
        uint32_t mask = 0;
        for (size_t row = 0; row < packIds_.size(); ++row)
            if (ListView_GetCheckState(control(Packs), static_cast<int>(row))) mask |= 1u << packIds_[row];
        constexpr const wchar_t* punctuation[] = {L"half", L"full", L"smart"};
        update.SetNamedValue(L"domains", json::JsonValue::CreateNumberValue(mask));
        update.SetNamedValue(L"punctuation_width", json::JsonValue::CreateStringValue(
            punctuation[std::min<size_t>(selected(Punctuation, CB_GETCURSEL), 2)]));
        update.SetNamedValue(L"candidate_page_size", json::JsonValue::CreateNumberValue(
            std::min<size_t>(selected(Rows, CB_GETCURSEL), 9) + 3));
        for (const auto& field : {std::pair{Emoji, L"emoji_enabled"}, std::pair{Snippets, L"snippets_enabled"},
                                  std::pair{LocalAi, L"ai_candidate_ranking_enabled"}})
            update.SetNamedValue(field.second, json::JsonValue::CreateBooleanValue(
                IsDlgButtonChecked(window_, field.first) == BST_CHECKED));
        persist(update);
        std::error_code error;
        const bool hasModel = std::filesystem::is_regular_file(
            userDirectory() / L"Models" / L"ckip-onnx-v1" / L"model.onnx", error);
        notify(IsDlgButtonChecked(window_, LocalAi) == BST_CHECKED && !hasModel ?
            L"設定已儲存。安裝 ONNX 模型後就能使用本機 AI。" : L"設定已儲存，從下次組字生效。");
    }

    void persist(const json::JsonObject& update) {
        engine_.checked(update);
        engine_.checked(event(L"flush_user_data"));
    }

    void selectEntry() {
        const auto index = selected(Entries, LB_GETCURSEL);
        if (index >= entries_.size()) return;
        const auto mode = selected(Library, CB_GETCURSEL);
        const auto& item = entries_[index];
        SetWindowTextW(control(Reading), item.GetNamedString(mode == 0 ? L"trigger" : L"reading").c_str());
        SetWindowTextW(control(Text), item.GetNamedString(mode == 0 ? L"expansion" : L"text").c_str());
        EnableWindow(control(Remove), TRUE);
    }

    void editEntry(bool remove) {
        const auto mode = selected(Library, CB_GETCURSEL);
        const auto index = selected(Entries, LB_GETCURSEL);
        if ((remove || mode == 2) && index >= entries_.size()) return;
        auto update = event(mode == 0 ? (remove ? L"remove_snippet" : L"upsert_snippet") :
            mode == 2 ? L"set_pinned_candidate" : remove ? L"remove_user_phrase" :
                       index < entries_.size() ? L"replace_user_phrase" : L"upsert_user_phrase");
        if (mode == 0) {
            const auto trigger = remove ? entries_[index].GetNamedString(L"trigger") : winrt::hstring(value(control(Reading)));
            update.SetNamedValue(L"trigger", json::JsonValue::CreateStringValue(trigger));
            if (!remove) update.SetNamedValue(L"expansion", json::JsonValue::CreateStringValue(value(control(Text))));
        } else if (mode == 1 && remove) {
            update.SetNamedValue(L"reading", entries_[index].GetNamedValue(L"reading"));
            update.SetNamedValue(L"text", entries_[index].GetNamedValue(L"text"));
        } else {
            if (mode == 2) {
                update.SetNamedValue(L"pinned", json::JsonValue::CreateBooleanValue(false));
                update.SetNamedValue(L"reading", entries_[index].GetNamedValue(L"reading"));
                update.SetNamedValue(L"text", entries_[index].GetNamedValue(L"text"));
            } else {
                if (index < entries_.size()) update.SetNamedValue(L"previous", entries_[index]);
                update.SetNamedValue(L"reading", json::JsonValue::CreateStringValue(value(control(Reading))));
                update.SetNamedValue(L"text", json::JsonValue::CreateStringValue(value(control(Text))));
            }
        }
        persist(update);
        loadEntries(engine_.checked(event(L"get_settings")));
    }

    void backup(bool restore) {
        wchar_t file[4096]{};
        OPENFILENAMEW dialog{};
        dialog.lStructSize = sizeof(dialog);
        dialog.hwndOwner = window_;
        dialog.lpstrFilter = L"JSON 備份\0*.json\0";
        dialog.lpstrFile = file;
        dialog.nMaxFile = ARRAYSIZE(file);
        dialog.lpstrDefExt = L"json";
        dialog.Flags = OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_NODEREFERENCELINKS |
            (restore ? OFN_FILEMUSTEXIST : 0);
        if (!(restore ? GetOpenFileNameW(&dialog) : GetSaveFileNameW(&dialog))) {
            if (CommDlgExtendedError()) throw std::runtime_error("Cannot open file dialog");
            return;
        }
        if (restore && MessageBoxW(window_, L"備份會取代目前的偏好、個人詞庫與學習資料。要繼續嗎？",
                L"還原備份", MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING) != IDYES) return;
        auto update = event(restore ? L"import_backup" : L"export_backup");
        update.SetNamedValue(L"path", json::JsonValue::CreateStringValue(file));
        persist(update);
        if (restore) reload();
        notify(restore ? L"備份已還原。" : L"備份已匯出。");
    }

    void notify(const wchar_t* message) {
        MessageBoxW(window_, message, L"EasySmartInput 設定", MB_OK);
    }

    static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM w, LPARAM l) noexcept {
        auto self = reinterpret_cast<Settings*>(GetWindowLongPtrW(window, GWLP_USERDATA));
        if (message == WM_NCCREATE) {
            self = static_cast<Settings*>(reinterpret_cast<CREATESTRUCTW*>(l)->lpCreateParams);
            self->window_ = window;
            SetWindowLongPtrW(window, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(self));
        }
        if (!self) return DefWindowProcW(window, message, w, l);
        try {
            if (message == WM_CREATE) { self->create(); return 0; }
            if (message == WM_COMMAND) {
                switch (LOWORD(w)) {
                case Save: self->save(); break;
                case Reload: self->reload(); break;
                case Library:
                    if (HIWORD(w) == CBN_SELCHANGE)
                        self->loadEntries(self->engine_.checked(event(L"get_settings")));
                    break;
                case Entries:
                    if (HIWORD(w) == LBN_SELCHANGE) self->selectEntry();
                    break;
                case NewEntry:
                    SendMessageW(self->control(Entries), LB_SETCURSEL, static_cast<WPARAM>(-1), 0);
                    SetWindowTextW(self->control(Reading), L"");
                    SetWindowTextW(self->control(Text), L"");
                    EnableWindow(self->control(Remove), FALSE);
                    SetFocus(self->control(Reading));
                    break;
                case Upsert: self->editEntry(false); break;
                case Remove: self->editEntry(true); break;
                case Export: self->backup(false); break;
                case Import: self->backup(true); break;
                }
                return 0;
            }
            if (message == WM_DESTROY) {
                if (self->font_) DeleteObject(self->font_);
                PostQuitMessage(0);
                return 0;
            }
        } catch (const winrt::hresult_error& error) {
            self->notify(error.message().c_str());
            return message == WM_CREATE ? -1 : 0;
        } catch (...) {
            self->notify(L"無法完成操作，請檢查詞庫與檔案權限。");
            return message == WM_CREATE ? -1 : 0;
        }
        return DefWindowProcW(window, message, w, l);
    }

public:
    explicit Settings(std::filesystem::path folder)
        : resources_(std::move(folder)), engine_(resources_, userDirectory()) {}

    int run(HINSTANCE instance, int show, bool checkControls) {
        const wchar_t className[] = L"EasySmartInputSettings";
        WNDCLASSW windowClass{};
        windowClass.hInstance = instance;
        windowClass.lpfnWndProc = procedure;
        windowClass.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        windowClass.hbrBackground = reinterpret_cast<HBRUSH>(COLOR_BTNFACE + 1);
        windowClass.lpszClassName = className;
        if (!RegisterClassW(&windowClass)) return 1;
        const DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        const UINT dpi = GetDpiForSystem();
        RECT size{0, 0, MulDiv(626, dpi, 96), MulDiv(534, dpi, 96)};
        AdjustWindowRectExForDpi(&size, style, FALSE, WS_EX_CONTROLPARENT, dpi);
        HWND window = CreateWindowExW(WS_EX_CONTROLPARENT, className, L"EasySmartInput 設定",
            style, CW_USEDEFAULT, CW_USEDEFAULT, size.right-size.left, size.bottom-size.top,
            nullptr, nullptr, instance, this);
        if (!window) return 1;
        if (checkControls) {
            const bool loaded = ListView_GetItemCount(control(Packs)) == 21 &&
                SendMessageW(control(Library), CB_GETCOUNT, 0, 0) == 3;
            DestroyWindow(window);
            return loaded ? 0 : 2;
        }
        ShowWindow(window, show);
        MSG message{};
        while (GetMessageW(&message, nullptr, 0, 0) > 0) {
            if (!IsDialogMessageW(window, &message)) {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        return static_cast<int>(message.wParam);
    }
};
}

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, PWSTR arguments, int show) try {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
    winrt::init_apartment(winrt::apartment_type::single_threaded);
    INITCOMMONCONTROLSEX controls{sizeof(controls), ICC_LISTVIEW_CLASSES};
    InitCommonControlsEx(&controls);
    std::wstring path(32768, L'\0');
    const auto length = GetModuleFileNameW(nullptr, path.data(), static_cast<DWORD>(path.size()));
    if (!length || length == path.size()) return 1;
    path.resize(length);
    Settings settings(std::filesystem::path(path).parent_path() / L"resources");
    return settings.run(instance, show, std::wstring_view(arguments) == L"--check-controls");
} catch (...) {
    MessageBoxW(nullptr, L"無法載入 EasySmartInput 詞庫或個人資料。", L"EasySmartInput 設定", MB_ICONERROR);
    return 1;
}
