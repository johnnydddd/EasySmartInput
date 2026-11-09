# QuickInput：macOS 注音／英文混合輸入設計

日期：2026-11-08（Asia/Taipei）

狀態：使用者已同意功能範圍；以下工程選擇由實作者提出，供實作計畫審閱。

## 已確認的需求

- 產品是 macOS 系統輸入法，專案名稱 QuickInput。
- 採 Rust 混合 Swift：Rust 處理輸入引擎；Swift 處理 macOS 整合與介面。
- 主要情境是程式開發相關的中文敘述，例如「使用 Python 開發後端 API」。
- 中文使用注音組字，提供中文候選字；中英混打的目標是不必切換輸入模式。
- 英文固定半形，保留原始大小寫，不補全、不展開、不自動改寫。
- 英文詞庫只輔助辨識，不產生英文補全候選。

## 第一版交付物

可在開發者自己的 Mac 建置及安裝的 `QuickInput.app` 輸入法，含真實注音字詞轉換、混打判斷、候選視窗、小型個人詞庫與最小設定視窗。必須能在 TextEdit、Safari 文字欄位及 VS Code 驗證已確認的例句；未實際測試的 App 不宣稱相容。

開發安裝另由使用者執行安裝指令、在系統設定加入輸入來源。建置與測試不自行啟用輸入法、不更換預設鍵盤、不終止其他輸入法程序。

## 實作者提出的第一版界線

- 先支援 Apple Silicon，最低 macOS 13.0；Intel 與通用二進位留待後續。
- 使用標準大千式／QWERTY 注音排列，支援聲調與一般候選選字。
- 以空白、Enter 等明確邊界處理英文詞彙與中文詞組；不承諾任意無分隔字串都能完美分出語言。
- 未知詞仍可能有歧義。保留完整的原始半形候選作為修正出口，並允許加入個人英文辨識詞庫。
- 不加入英文補全、拼字自動修正、翻譯、AI 服務、同步、全域框選工具或自動更新。
- 不攔截全域鍵盤來模擬輸入法；一般組字透過 InputMethodKit 完成。
- 公開發行的憑證、公證與正式安裝套件不屬於第一個可用版本。

## 架構與責任

| 部分 | 技術 | 責任 |
|---|---|---|
| `quickinput-core` | Rust | 原始按鍵緩衝、注音轉換、英文辨識、候選與組字狀態、個人詞庫 |
| 注音解碼後端 | `chewing` 0.13.1 | 真實注音字詞轉換與中文字典；用自有 adapter 隔離第三方 API |
| 個人資料 | `rusqlite` | 英文辨識詞彙、中文選字頻率；不記錄整段輸入內容 |
| `quickinput-ffi` | Rust staticlib、C ABI、JSON | 有界的請求與回應、明確的記憶體釋放規則 |
| `QuickInputBridge` | Swift | 擁有 Rust session、解碼回應、將字串範圍統一為 UTF-16 |
| `QuickInputIME` | Swift、InputMethodKit | 每個輸入工作階段一個引擎、設定 marked text、commit text、鍵盤事件路由 |
| 候選視窗 | Swift、AppKit `NSPanel` | 不搶走文字欄位焦點，顯示中文與必要的原始英文候選 |
| 設定 | SwiftUI | 管理英文辨識詞彙；不提供補全開關或雲端功能 |

Swift 使用現有 Swift 6.2 工具鏈，以 Swift 5 language mode 建置原生 host，降低舊 Objective-C framework 的隔離註記整合成本；AppKit 操作限定主執行緒。Rust 最低版本先以依賴文件的 1.88 為基準，實作時記錄實際通過的工具鏈版本並固定依賴。

## 混打決策

Rust 持有原始 ASCII 按鍵，不以目前顯示的中文字反推輸入。每次事件都重新產生可修正的組字狀態；尚未確認的解讀不得直接寫入其他 App。

1. 使用者輸入可能同時符合注音與英文；引擎保留兩種解讀，不提前把部分英文字母送出。
2. 內建技術詞彙包含 `Python`、`API`、`Rust`、`Swift`、`FastAPI`、`PostgreSQL`、`Docker`、`GitHub`、`npm`、`pip`、`if`、`else`、`return`。比對可忽略大小寫，輸出一律使用原始按鍵內容。
3. 可使用詞彙「前綴」延後判斷，但只顯示使用者已輸入的文字；例如 `Pyt` 永遠不能顯示或送出尚未輸入的 `hon`。
4. 在詞彙邊界，完整英文命中或明確的英文／程式 token 優先保留原文。`userId`、`getUserById`、`main.py`、`/api/users`、`v1.2.3` 是驗收案例。
5. 其餘能形成合法注音音節的按鍵由注音解碼器處理，明確聲調優先當聲調。例如 `su3` 是「你」的注音，不得變成英數字串。
6. 檔名、路徑等規則必須判斷整個 token；不得因逗號、句點、斜線出現就排除注音，因為這些也是大千式的注音按鍵。
7. 無法自動確定的內容提供原始半形候選；原始英文候選只能是已輸入字串，不得有補全或大小寫修正。

優先驗證已知技術詞、完整注音音節與明確的程式 token；泛用語言模型與任意英文的辨識率改善留待累積資料後進行。不承諾僅靠規則即可消除所有中英歧義。

## 操作約定

- 英文 token 遇 Space：送出原始英文與一個半形空白；Enter：送出原始英文，不附加換行。
- 注音尚缺聲調時，Space 表示第一聲；已有完整音節且無待輸入聲調時，Space 確認目前中文候選並加一個半形空白。若需要明確分段，可用 Enter 確認中文詞組，再輸入空白。
- 有組字時，Enter 確認目前候選並結束組字；沒有組字時，Space、Enter、Tab、方向鍵原樣交還原 App。
- Backspace 依原始事件歷史重建組字，支援從英文解讀退回注音解讀；空組字時交還原 App。
- Escape 清除尚未送出的組字，不修改已送出的文字。
- Down 開啟候選；候選開啟後 Up／Down 選取、Enter 確認；第一版不使用數字鍵選字，避免和注音聲調衝突。
- 候選開啟時 Escape 只關閉候選，保留組字；再次 Escape 才清除組字。
- 有組字時 Left／Right、Tab 先確認目前解讀，再交還原 App；第一版只在組字尾端輸入與刪除，不提供組字內游標編輯。Tab 沒有補全行為。
- Command／Control 組合鍵先確認目前組字，再原樣交還快捷鍵。Option＋字母、方向鍵等其他按鍵也依此處理。
- 2026-11-09 使用者確認「按照鍵帽輸出」：標準 QWERTY 的 21 個數字／符號鍵，Shift 送上排 ASCII 字元，Option 強制送下排 ASCII 字元，Option＋Shift 送上排 ASCII 字元；有組字先確認目前解讀或已選候選，再立即接上字元。`Shift+,`／`Shift+.` 分別為 `<`／`>`。未修飾的注音按鍵保持原有行為；Shift＋字母保留大小寫。完整鍵位表見 README。
- 2026-11-09 使用者新增並確認鍵盤中／英／Caps Lock 實體鍵切換全英文：切換先確認目前候選，再於混打與全英文模式間切換。英文模式逐字送出單一 ASCII 可列印字元，不做注音或補全；Space／Enter／刪除與導覽交還 App。Shift 控制大小寫，Caps Lock 作為模式鍵，不啟用全大寫。Option／Shift 的鍵帽規則不變。
- 工程選擇：模式屬於同一輸入 session 的執行期狀態，清除組字與再啟用不重設；新 session／重新啟動預設混打。測試視窗顯示模式按鈕，輸入法選單提供切換。僅接收自己的 Caps Lock flagsChanged 事件，依旗標狀態去重；含 Command／Control／Option／Shift 的組合不切換。啟用時同步目前旗標，避免其他 App 的修飾鍵狀態改變造成誤判。
- IMK 訂閱 keyDown／flagsChanged／leftMouseDown；因增加事件遮罩會取消 IMK 預設滑鼠確認，左鍵點擊會先確認組字再交還 App。macOS 若先用中／英鍵切換系統輸入來源，遵循系統行為，不攔截全域事件或改寫系統偏好設定；固定使用內部模式的設定方式見 README。
- `commitComposition` 只把目前 session 的文字送回同一個 client。`deactivateServer` 若仍有組字，先確認目前候選並送回該 controller 原本持有的舊 client，再清除 session 與候選視窗。不得以全域焦點查詢取得新的 client；兩個 callback 不論順序或重複次數都只確認一次。若舊 client 已失效，不把文字送給別的 App；記錄不含輸入內容的錯誤，交由原 App 處理已失效的文字欄位。
- 貼上或非 ASCII 文字不走英文改寫；先處理現有組字，再交還原 App。
- 系統限制輸入法或進入安全文字情境時，不強行繞過限制、不進行個人化學習。

## Rust 與 Swift 的界面契約

每個 session 只接受循序事件，Swift 從主執行緒呼叫；不共享跨 App 的活動組字。個人詞庫可共享，但活動狀態必須隔離。

鍵帽輸出使用 `key: "literal"` 事件，由 Swift 依實體鍵碼與修飾鍵產生，避免 macOS Option 特殊字元或 dead key 進入注音辨識。Rust 僅接受單一 ASCII 數字或標點，Command／Control 優先交還 App。這是隨 app 一同發布的 version 1 JSON 協定新增鍵種，C ABI 記憶體所有權不變。

模式切換新增 `type: "toggle_input_mode"`，每次回應的 `input_mode` 為 `mixed` 或 `english`。模式保留在 Rust engine，`reset` 僅清除組字；Swift coordinator 的模式顯示須與 engine 一致。

Rust 模型：

```text
Engine::new(config: EngineConfig) -> Result<Engine, EngineError>
Engine::handle(event: InputEvent) -> EngineResponse
ZhuyinBackend::decode(raw: &[KeyStroke]) -> Result<ZhuyinResult, EngineError>
UserStore::open(path: &Path) -> Result<UserStore, StoreError>
UserStore::record_choice(reading: &str, text: &str) -> Result<(), StoreError>
UserStore::add_english_term(term: &str) -> Result<(), StoreError>
UserStore::remove_english_term(term: &str) -> Result<(), StoreError>
UserStore::english_terms() -> Result<Vec<String>, StoreError>
UserStore::flush() -> Result<(), StoreError>
```

請求封裝為 `EventRequest { version: 1, event: InputEvent }`；`InputEvent` 為 JSON tagged enum：`key`、`select_candidate`、`commit`、`reset`、`add_english_term`、`remove_english_term`、`list_english_terms`。`key` 包含 `key` 名稱、原始 `text` 與修飾鍵；Space、Enter、Backspace、Escape、Tab、方向鍵使用穩定名稱，不跨語言傳遞 macOS keyCode。

`EngineResponse` 的固定欄位：`version: 1`、`handled: bool`、`commit_text: string | null`、`preedit: string`、`selection_utf16: {location, length}`、`candidates: [{text, kind}]`、`candidates_visible: bool`、`selected_index: number | null`、`english_terms: string[] | null`、`error: string | null`。候選順序只在下一個事件前有效；`kind` 為 `chinese` 或 `raw`。候選關閉時 candidates_visible 為 false、selected_index 為 null；Enter 仍確認引擎保留的預設解讀。每個候選 text 必須是目前整個組字 token 的確認結果；第三方後端若只傳回某音節的候選，adapter 必須合成完整 token，不能遺漏其餘文字。

詞庫新增／刪除成功時也會在 english_terms 回傳確認後的列表；即使 error 同時含持久化警告，記憶體操作仍已完成。驗證或操作失敗則不回傳列表，介面保留輸入與原列表並顯示錯誤。

`commit_text` 每個事件最多一段，Swift 必須先送出 commit，再套用新的 preedit，最後依 `handled` 決定是否將原按鍵交還 App。`selection_utf16` 一律以 UTF-16 code unit 計數，不能使用 Rust UTF-8 byte offset；第一版游標位於組字尾端，length 為 0。回應不得包含正在組字以外的原 App 內容。

C ABI：

```c
typedef struct QiEngine QiEngine;
typedef struct { unsigned char *data; size_t len; } QiBuffer;
QiEngine *qi_engine_create(const char *resource_dir,
                          const char *user_data_dir,
                          QiBuffer *error_out);
QiBuffer qi_engine_handle_event(QiEngine *engine,
                               const unsigned char *json, size_t len);
void qi_buffer_free(QiBuffer buffer);
void qi_engine_destroy(QiEngine *engine);
```

- 輸入由呼叫端擁有，只在函式呼叫期間借用；Rust 不保留外部指標。
- 輸出 JSON 為 UTF-8 bytes，沒有 NUL 結尾保證；Swift 複製後呼叫 `qi_buffer_free`，不可用 Swift 或 C 的 free 釋放。
- 空 buffer 為 `{NULL, 0}`；`qi_buffer_free` 對空 buffer 安全。`error_out` 必須有效，呼叫前清零。
- create 失敗回傳 NULL 與錯誤 JSON，error_out 的 JSON 使用同一 EngineResponse 格式並填入 error；成功時 error_out 為空 buffer。不允許缺中文字典時假裝輸入法可用。
- 錯誤 JSON、NULL、越界候選索引必須變成可處理錯誤，Rust panic 不得跨越 C ABI；panic 後該 engine 進入停用狀態，等待重建。
- Swift 擁有 handle，生命週期結束時 destroy 一次；destroy(NULL) 安全，已釋放指標再次使用屬於呼叫端違約。

## 資料與效能

中文字典隨 app resources 攜帶，執行時不依賴 Homebrew、全域 `/usr/share` 或網路下載。resource_dir 一律指向資源根目錄：開發時為專案的 resources，包裝後為 Contents/Resources；字典固定讀取其下 `dictionaries/generated/`，英文詞表為其下 `english-terms.txt`，兩種環境保留相同相對結構。資料來源、版本、checksum 與授權保留在 `resources/dictionaries/manifest.json` 及 `THIRD_PARTY_NOTICES.md`。`chewing` 原始碼授權為 LGPL-2.1-or-later；第三方詞典與相依元件各自記錄，不直接複製其他 macOS 輸入法的程式碼。

個人資料預設路徑為 `~/Library/Application Support/QuickInput/user.sqlite3`。SQLite 記錄 `english_terms(term, normalized)` 與 `choices(reading, text, count, last_used)`，以 `normalized` 及 `(reading, text)` 唯一化。同一程序內 UserStore::open 對相同正規化資料路徑共用底層 cache 與單一 writer，但不共用組字狀態；設定視窗與其他 session 因此能立即看見詞庫更新。活動 token 使用開始時的詞庫快照，英文詞彙新增不變更任何正在輸入的字串，從下一個 token 生效。活動按鍵路徑不得等待資料庫寫入，寫入由單一背景 writer 執行。資料庫不可寫時退回記憶體模式，仍能輸入並顯示本機錯誤狀態。

Rust 的事件處理目標為字典預載後 p95 < 10 ms；這是待量測目標，不能預先宣稱達成。Swift 不在每個按鍵中載入字典、操作網路或重建資料庫。不記錄逐鍵文字或整句內容。候選視窗依 caret 位置定位，並限制在可見螢幕範圍。

## 驗收

1. 使用真實中文字典，從標準注音按鍵得到「使用」、「開發」、「後端」，不能用只認得幾個示範詞的硬編碼字表代替。
2. 同一 session 的可重播按鍵 trace 得到完全相同的 `使用 Python 開發後端 API`；過程沒有模式切換事件。
3. `Python`、`python`、`API`、`api`、`userId`、`getUserById` 原樣送出。`Pyt` 不得出現 `Python` 補全候選。
4. `su3`、`c.4`、`m/4`、`2j0 ` 等真實注音 trace，不被數字、檔名或路徑規則誤攔。
5. 驗證空白與第一聲、刪除、取消、候選切換、快捷鍵、不完整英文及非 ASCII 字元；游標位置無 UTF-8／UTF-16 混淆。
6. 兩個 client 切換、重複 commit/deactivate、FFI 錯誤與反覆建立銷毀，不漏字、不重複送字、不共享組字。
7. 建置產出完整 `.app`，可在本機手動安裝；逐一記錄 TextEdit、Safari、VS Code 的實測結果。

## 設計審閱結果

已由獨立 builder check 審閱；唯一提出的關鍵缺口是 deactivate 先清空造成未確認文字遺失。已採用「向原 client 確認一次後再清空」的工程決定，並要求實作 commit／deactivate 兩種順序及重複 callback 的測試。沒有需要使用者另行決定的產品範圍問題。

## 環境盤點

2026-11-08 檢查：專案資料夾為空，尚非 Git repository；主機為 arm64、macOS 26.2，已有 Swift 6.2.1 與 Command Line Tools，SDK 包含 InputMethodKit／AppKit；尚未安裝 Rust／Cargo，未找到完整 Xcode。計畫優先採 Swift Package Manager＋app bundle 腳本，先驗證現有工具能否完成建置；不因缺少完整 Xcode 就預設無法開發。

## 主要參考

- [Apple InputMethodKit / IMKInputController](https://developer.apple.com/documentation/inputmethodkit/imkinputcontroller?language=objc)
- [chewing 0.13.1](https://docs.rs/chewing/0.13.1/chewing/)
- [chewing 專案與授權](https://docs.rs/crate/chewing/0.13.1)
- [Rust staticlib](https://doc.rust-lang.org/reference/linkage.html)
- [rusqlite](https://docs.rs/rusqlite/latest/rusqlite/)
- [Apple Developer ID 與公證](https://developer.apple.com/developer-id/)
