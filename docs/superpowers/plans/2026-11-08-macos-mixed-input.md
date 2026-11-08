# QuickInput macOS Mixed Input Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** 建立可在 Apple Silicon Mac 安裝使用的注音／英文混打輸入法，英文維持半形及原始大小寫，不提供英文補全。

**Architecture:** Rust 擁有組字、注音轉換、英文辨識與個人詞庫；Swift 以 InputMethodKit 整合 macOS，AppKit 顯示候選，SwiftUI 管理英文辨識詞彙。兩者透過 Rust staticlib、C ABI 與版本化 JSON 傳遞事件及結果，每個輸入工作階段各自擁有引擎。

**Tech Stack:** Rust stable（MSRV 1.88、edition 2021）、chewing 0.13.1、serde／serde_json、rusqlite、Swift 6.2 工具鏈／Swift 5 language mode、Swift Package Manager、InputMethodKit、AppKit、SwiftUI。

**Spec:** `docs/superpowers/specs/2026-11-08-macos-mixed-input-design.md`。實作前完整閱讀，尤其是操作約定、FFI 所有權及 session 生命週期。

## Global Constraints

- 先支援 Apple Silicon，最低 macOS 13.0；Intel 與通用二進位留待後續。
- 使用標準大千式／QWERTY 注音排列，支援聲調與一般候選選字。
- 英文固定半形，保留原始大小寫，不補全、不展開、不自動改寫。
- 英文詞庫只輔助辨識，不產生英文補全候選。
- 每個候選 text 必須是目前整個組字 token 的確認結果。
- `selection_utf16` 一律以 UTF-16 code unit 計數；第一版游標位於組字尾端，length 為 0。
- 建置與測試不自行啟用輸入法、不更換預設鍵盤、不終止其他輸入法程序。
- 中文字典隨 app resources 攜帶，執行時不依賴 Homebrew、全域 `/usr/share` 或網路下載。
- 個人資料預設路徑為 `~/Library/Application Support/QuickInput/user.sqlite3`。
- 活動按鍵路徑不得等待資料庫寫入，寫入由單一背景 writer 執行。
- 不加入英文補全、拼字自動修正、翻譯、AI 服務、同步、全域框選工具或自動更新。
- 公開發行的憑證、公證與正式安裝套件不屬於第一個可用版本。
- 每個 task 遵循先測試再實作；只對真實輸入行為、資源、FFI 或整合風險寫測試，不測套件樣板本身。

## Review Focus

1. 詞彙前綴 `Pyt`、大小寫變體及未知識別字，不能偷偷變成英文補全；Task 2 驗證。
2. 注音中的數字、逗號、句點、斜線，不能被英數字或路徑規則截走；Task 1／2 驗證。
3. Escape、空白聲調與 Command／Control／Option 快捷鍵，不能重複插入或吞掉原 App 按鍵；Task 2／5 驗證。
4. commit／deactivate 不同順序、兩個 client 與失效 client，不能重複送字或送到另一個 App；Task 5 驗證。
5. 字典缺失、SQLite 不可寫、錯誤 FFI JSON 與 UTF-16 範圍，不能當正常空結果掩蓋問題或造成崩潰；Task 1／3／4／5 驗證。

## 檔案責任

```text
Cargo.toml / Cargo.lock / rust-toolchain.toml   Rust workspace 與可重現的工具鏈
crates/quickinput-core/src/model.rs            跨語言事件與結果契約
crates/quickinput-core/src/zhuyin.rs            自有注音後端介面與 chewing adapter
crates/quickinput-core/src/recognizer.rs        英文及程式 token 的辨識規則
crates/quickinput-core/src/engine.rs            原始按鍵歷史、組字與候選狀態
crates/quickinput-core/src/store.rs             SQLite 與背景 writer
crates/quickinput-core/tests/                  真實字典、混打、持久化與效能驗證
crates/quickinput-ffi/src/lib.rs               C ABI 邊界與 buffer 所有權
crates/quickinput-ffi/include/quickinput.h      唯一對外 C header
resources/english-terms.txt                    只用來辨識的內建詞彙
resources/dictionaries/manifest.json           字典來源、版本、hash、授權與輸出清單
resources/dictionaries/generated/              官方工具生成的執行期字典（不手改）
macos/Package.swift                            Swift library／executable／test targets
macos/Sources/CQuickInput/                     匯入同一 C header 的 module map
macos/Sources/QuickInputBridge/                FFI 擁有權、Codable models、client adapter
macos/Sources/QuickInputIME/                   IMKServer、controller、候選視窗、設定
macos/Resources/Info.plist                     輸入法 app bundle 註冊資料
macos/Tests/                                  Swift bridge 與 client/session 測試
scripts/prepare-dictionaries.sh                固定來源、驗證 hash、生成字典
scripts/build-core.sh / build-app.sh           CLI 建置與 .app 包裝
scripts/install-dev.sh                        使用者自行執行的本機安裝
docs/validation.md                            真實 App 驗收與未驗證項目
THIRD_PARTY_NOTICES.md / README.md             相依來源、建置、安裝與限制
```

第一版不建立額外 IPC service、前端 WebView 或伺服器。SPM 直接連結 Rust staticlib；只有 settings 使用 SwiftUI，候選視窗用原生 AppKit。

---

### Task 1: 真實注音後端與可攜字典

**Files:** 建立 workspace 設定、`crates/quickinput-core/{Cargo.toml,src/lib.rs,src/model.rs,src/zhuyin.rs}`、`crates/quickinput-core/tests/zhuyin_backend.rs`、`resources/dictionaries/manifest.json`、`scripts/prepare-dictionaries.sh`、`THIRD_PARTY_NOTICES.md`、`.gitignore`。

**Interfaces:**
- 產生 `KeyStroke { key: Key, text: String, modifiers: Modifiers }`；`Key` 的名稱為 `character`、`space`、`enter`、`backspace`、`escape`、`tab`、`left`、`right`、`up`、`down`。
- 產生 `Modifiers { shift: bool, command: bool, control: bool, option: bool }`。
- 產生 `trait ZhuyinBackend { fn decode(&mut self, raw: &[KeyStroke]) -> Result<ZhuyinResult, EngineError>; }`。
- 產生 `ChewingBackend::open(resource_dir: &Path, user_data_dir: &Path) -> Result<ChewingBackend, EngineError>`。
- `ZhuyinResult { preedit: String, candidates: Vec<String>, syllable_pending: bool }`；每個候選都是完整 token。adapter 自行處理第三方只返回部分音節候選的情況。

- [x] **Step 1: 準備 Rust 建置環境並記錄版本。** 目前主機沒有 Rust；使用官方 rustup 的 minimal stable 工具鏈，不變更使用者 shell 設定。將實際通過版本寫入 `rust-toolchain.toml`；Cargo.toml 使用 edition 2021、rust-version 1.88，固定 chewing 為 0.13.1 並提交 Cargo.lock。
- [x] **Step 2: 先新增真實字典驗收測試。** `decodes_real_zhuyin` 斷言 `su3` 的完整候選包含「你」、`g3m/4` 包含「使用」、`d9 z8 ` 包含「開發」、`c.42j0 ` 包含「後端」；空白在這些 trace 中代表實際 Space 事件。`rejects_missing_dictionary` 斷言不存在的字典路徑回傳明確錯誤，不能回傳假候選或跳過測試。
- [x] **Step 3: 執行測試確認尚未實作。** `cargo test -p quickinput-core --test zhuyin_backend`；預期因缺少 backend 或資源失敗，記錄失敗原因。
- [x] **Step 4: 建立字典準備腳本及 adapter。** 使用 chewing 0.13.1 對應的官方資料與字典編譯工具，將固定來源 URL、版本、實際 SHA-256、授權及生成命令寫入 manifest。只在腳本準備階段下載，先驗證來源 hash；生成 `tsi.dat`、`word.dat`、`swkb.dat`、`symbols.dat` 至 generated。實作 open／decode，明確指定隨 app 攜帶的資料路徑，不讀全域字典。
- [x] **Step 5: 驗證真實轉換及注音鍵。** `./scripts/prepare-dictionaries.sh` 後執行上述測試；必須全部 PASS。若實際發行版的資料／API 與文件有落差，先解決並更新 manifest、backend 封裝與本計畫，不能以硬編碼中文替代。確認 `c.4`、`m/4`、`2j0 ` 仍可轉換成合法中文候選。
- [x] **Step 6: 提交本 task。** `git add Cargo.toml Cargo.lock rust-toolchain.toml crates/quickinput-core resources/dictionaries scripts/prepare-dictionaries.sh THIRD_PARTY_NOTICES.md .gitignore`，`git commit -m "feat: add real zhuyin decoder and bundled dictionary pipeline"`。

### Task 2: 不補全的中英混打狀態機

**Files:** 建立 `crates/quickinput-core/src/{recognizer.rs,engine.rs}`、`resources/english-terms.txt`、`crates/quickinput-core/tests/{mixed_input.rs,editing.rs}`；修改 `model.rs`、`lib.rs`。

**Interfaces:**
- 使用 Task 1 的 `KeyStroke` 與 `ZhuyinBackend`。
- 產生 `EngineConfig { resource_dir: PathBuf, user_data_dir: PathBuf }`、`Engine::new(config: EngineConfig) -> Result<Engine, EngineError>`、`Engine::handle(&mut self, event: InputEvent) -> EngineResponse`。
- 產生 `EventRequest { version: u32, event: InputEvent }`；`InputEvent` 為 serde tagged enum：`Key(KeyStroke)`、`SelectCandidate { index: usize }`、`Commit`、`Reset`、`AddEnglishTerm { term: String }`、`RemoveEnglishTerm { term: String }`、`ListEnglishTerms`，JSON tag 為 spec 的 snake_case 名稱。
- 產生 `EngineResponse`、`SelectionUtf16`、`Candidate`、`CandidateKind`，欄位完全依 spec，固定 version 1。候選關閉時 candidates_visible=false、selected_index=null，Enter 仍使用引擎的預設解讀；組字游標在結尾且 selection length 為 0。
- 產生 `recognize(raw: &str, terms: &HashSet<String>) -> Interpretation`，回傳 `English`、`Zhuyin` 或 `Ambiguous`。英文字典只用於辨識，完整輸出維持原文。

- [x] **Step 1: 新增資料驅動驗收。** `preserves_english_exactly` 逐字送入 `Python`、`python`、`API`、`api`、`userId`、`getUserById`、`main.py`、`/api/users`、`v1.2.3`，Enter 後 commit_text 完全相同。`never_completes_prefix` 逐步輸入 `Pyt`，每個回應都不得包含尚未輸入的 `hon`，所有 raw 候選只能等於當下的原始文字。
- [x] **Step 2: 新增混打與操作 trace。** `replays_developer_sentence` 使用真實 backend，依序輸入 `g3m/4`、選取「使用」、Space、`Python`、Space、`d9 z8 `、選取「開發」、`c.42j0 `、選取「後端」、Space、`API`、Enter，合計得到 `使用 Python 開發後端 API`，trace 不含模式切換。選取 helper 必須在真實候選中找出文字，不能繞過引擎注入中文字。
- [x] **Step 3: 先鎖定編輯與邊界。** `backspace_reclassifies_without_duplicating`、`escape_closes_then_clears`、`first_tone_space_is_not_literal`、`empty_navigation_passes_through`、`shortcut_commits_once_then_passes_through`、`phonetic_punctuation_keeps_zhuyin` 分別斷言 spec 的 Backspace／Escape／Space／快捷鍵行為；有組字時 Left／Right／Tab 先 commit 且 handled=false。
- [x] **Step 4: 執行測試確認失敗。** `cargo test -p quickinput-core --test mixed_input --test editing`；預期缺少狀態機或結果不符。
- [x] **Step 5: 實作模型、辨識器與 engine。** 每個 session 保存原始事件，Backspace 從事件歷史重算；只在明確邊界確認。依 spec 保留注音、英文雙解讀與 raw fallback；候選排序採合法性、完整技術詞命中、字典詞頻，Task 3 再疊加個人選字次數。dictionary 前綴不產生後綴。管理詞彙事件在本 task 先回報 unsupported，Task 3 實作其行為。
- [x] **Step 6: 驗證。** 上述兩個 test targets 全部 PASS，再跑 `cargo test -p quickinput-core` 確認真實注音測試仍通過。加入 UTF-16 斷言：若 preedit 為 `你API`，selection 為 `{location: 4, length: 0}`，不得使用 UTF-8 長度 6。
- [x] **Step 7: 提交本 task。** `git add crates/quickinput-core resources/english-terms.txt`，`git commit -m "feat: implement mixed zhuyin and literal English input"`。

### Task 3: 個人詞庫與非阻塞持久化

**Files:** 建立 `crates/quickinput-core/src/store.rs`、`crates/quickinput-core/tests/user_store.rs`；修改 core Cargo.toml、`engine.rs`、`lib.rs`。

**Interfaces:**
- 產生 `UserStore::open(&Path)`、`record_choice(&str, &str)`、`add_english_term(&str)`、`remove_english_term(&str)`、`english_terms()`、`flush()`，Result 型別依 spec。
- 增加 `choice_count(&self, reading: &str, text: &str) -> u64`，只讀記憶體快取。`flush()` 等待先前排入 writer 的操作完成，供測試與關閉使用，不在逐鍵路徑呼叫。
- 完成 InputEvent 的三個英文詞彙管理事件；list 回填 english_terms，add／remove 從下一個 token 生效。

- [x] **Step 1: 寫持久化測試。** `persists_terms_after_reopen` 加入 `MyBackend`、flush、關閉重開後仍存在；`normalizes_matching_without_changing_output` 加入 Python 後輸入 python 仍得到 python；`learns_choices` 選過的中文候選提高相同 reading 的排序；`unwritable_store_keeps_typing` 斷言資料庫不能建立時仍可輸入，回應含明確錯誤狀態。
- [x] **Step 2: 加入寫入與驗證邊界。** 空白 term、含空格 term 與超過 128 ASCII 字元的 term 回報錯誤；允許 `C++`、`Node.js`、`user_id`。SQL 使用參數綁定。`queued_writes_do_not_block_key_path` 用受控 writer barrier 證明 handle(key) 在 writer 暫停時仍返回，避免只靠時間測試。`shared_terms_apply_on_next_token` 以兩個 Engine 共用同一資料路徑：A 新增詞彙後，B 的既有 token 不變，下一 token 使用新詞彙。
- [x] **Step 3: 跑 `cargo test -p quickinput-core --test user_store` 確認失敗。**
- [x] **Step 4: 實作兩張表、記憶體快取與單一背景 writer。** `english_terms(term TEXT NOT NULL, normalized TEXT PRIMARY KEY)`、`choices(reading TEXT NOT NULL, text TEXT NOT NULL, count INTEGER NOT NULL, last_used INTEGER NOT NULL, PRIMARY KEY(reading,text))`。同程序內以正規化資料路徑共用底層 Arc store，所有 engine／settings 共用詞庫 cache 與 writer，每個 token 開始時取得詞庫快照。開啟失敗時保持記憶體模式，不刪除或覆寫損壞資料；只在確認中文候選時記錄字詞選擇，不儲存整句。
- [x] **Step 5: 驗證。** user_store tests 及 `cargo test -p quickinput-core` 全部 PASS。檢查排序只影響候選，不改寫已確認文字。
- [x] **Step 6: 提交本 task。** `git add crates/quickinput-core Cargo.lock`，`git commit -m "feat: add local dictionary and background persistence"`。

### Task 4: 可被 Swift 安全呼叫的 C ABI

**Files:** 建立 `crates/quickinput-ffi/{Cargo.toml,src/lib.rs,include/quickinput.h}`、`crates/quickinput-ffi/tests/ffi_contract.rs`、`scripts/build-core.sh`；修改 workspace Cargo.toml。

**Interfaces:**
- 使用 Task 2／3 的 Engine、EventRequest、EngineResponse。
- staticlib 名稱 `quickinput_ffi`。C header 僅公開 spec 的 `QiEngine`、`QiBuffer` 與 create／handle_event／buffer_free／destroy 四個函式，加入 `stdint.h`、`stddef.h`、C++ extern C guard。
- `scripts/build-core.sh` 建置 host arm64 release，固定輸出 `target/release/libquickinput_ffi.a`；Swift 由此連結，不能假設 Rust dylib ABI 穩定。

- [x] **Step 1: 新增 ABI round-trip 測試。** create 使用真實 resource_dir 與暫存 user_data_dir；送 version 1 JSON、讀取 response、free buffer、destroy engine。`ffi_malformed_requests_are_errors` 覆蓋未知 version、壞 JSON、錯誤候選 index、NULL engine、NULL bytes 但 len 非 0；error_out 和空 buffer 依 spec 處理。
- [x] **Step 2: 新增生命週期與字串測試。** 反覆 1,000 次 create／handle／free／destroy；UTF-8 中文與包含 JSON escape 的字串能完整解碼；測試專用注入點造成 panic 後，ABI 回報錯誤且 engine 停用，後續請求不繼續使用部分更新狀態。
- [x] **Step 3: 跑 `cargo test -p quickinput-ffi --test ffi_contract`，確認未實作時失敗。**
- [x] **Step 4: 實作 ABI。** 每個入口檢查允許的 NULL／len 組合與有界輸入（請求最多 64 KiB）；有效 pointer／len 是呼叫端前提，無法驗證任意野指標。catch_unwind 不跨 ABI，回傳 Rust 擁有的 byte buffer；只用 qi_buffer_free 歸還。建立失敗不可返回看似有效的空引擎。
- [x] **Step 5: 驗證。** `cargo test --workspace`、`./scripts/build-core.sh` 全部成功；用 `nm -gU target/release/libquickinput_ffi.a` 確認四個 qi_ symbols 存在。列出 Rust 所需 native link libraries，讓 SPM 連結時明確設定；不直接猜測整份連結旗標。
- [x] **Step 6: 提交本 task。** `git add Cargo.toml Cargo.lock crates/quickinput-ffi scripts/build-core.sh`，`git commit -m "feat: expose mixed input engine through owned C ABI"`。

### Task 5: Swift bridge 與 InputMethodKit 工作階段

**Files:** 建立 `macos/Package.swift`、`macos/Sources/CQuickInput/{module.modulemap,include/quickinput.h}`、`macos/Sources/QuickInputBridge/{EngineSession.swift,EngineModels.swift,TextClient.swift,SessionCoordinator.swift}`、`macos/Sources/QuickInputIME/{main.swift,InputController.swift}`、`macos/Tests/QuickInputBridgeTests/{EngineSessionTests.swift,SessionCoordinatorTests.swift}`。

**Interfaces:**
- CQuickInput header 使用相對 include 引用 Task 4 的唯一 header，不維護兩份定義。
- `EngineSession.init(resourceDirectory: URL, userDataDirectory: URL) throws`、`handle(_ event: InputEvent) throws -> EngineResponse`；deinit 只 destroy 一次，每次 handle 用 defer free response buffer。
- `@MainActor protocol TextClient: AnyObject { func insertText(_ text: String); func setMarkedText(_ text: String, selection: NSRange); }`。
- `@MainActor final class SessionCoordinator`：`init(engine: EngineSession, client: any TextClient)`、`handle(_ event: InputEvent) -> Bool`、`commitComposition()`、`deactivate()`；擁有原 client，不查詢全域目前焦點。
- `@objc(QuickInputController)` 的 InputController 整合 IMK，初始化一個 coordinator。native IMK callback 若沒有 actor annotation，以明確主執行緒 adapter 轉交，不把 Rust handle 標成任意 Sendable。

- [x] **Step 1: 建立 bridge 整合測試。** `testRealRustRoundTrip` 呼叫真正 staticlib 完成 Python 原樣輸入；`testFFIBuffersAreReleasedOnDecodeFailure` 用受控 ABI fixture 證明錯誤路徑也 free；`testMarkedRangeUsesUTF16` 驗證中文及非 BMP 字元的範圍。
- [x] **Step 2: 寫 coordinator 測試。** fake TextClient 記錄所有 commit／marked 操作；`testCommitThenDeactivateCommitsOnce`、`testDeactivateThenCommitCommitsOnce`、`testRepeatedDeactivateCommitsOnce`、`testTwoClientsNeverShareComposition`、`testInvalidClientNeverReceivesAnotherClientsText` 覆蓋 spec 的生命週期。`testShortcutReturnsFalseAfterCommit` 斷言先送字、清 marked text，再交還快捷鍵。
- [x] **Step 3: 執行 `swift test --package-path macos`，確認缺少 bridge／coordinator 的測試失敗。** SPM 的 executable target 只包含 IME 啟動程式；library／tests 不啟動 IMKServer，避免測試期間註冊輸入法。
- [x] **Step 4: 實作 Codable bridge、coordinator 與 native adapter。** 新增文字只從 event.characters 取得，保留 Shift 大小寫；修飾鍵及控制鍵依 spec 正規化。每個回應先 insert commit，再 setMarkedText，再處理 handled。開啟 `IMKServer` 所用連線名稱、bundle ID 與 controller runtime name 必須和 Task 7 的 Info.plist 一致。字典載入失敗顯示可辨識錯誤，不假裝成功啟動。
- [x] **Step 5: 驗證。** `./scripts/build-core.sh` 後 `swift test --package-path macos`、`swift build --package-path macos -c release` 成功。若 CLT 缺少特定 XCTest／SDK 功能，記錄實際錯誤再補所需工具，不先要求安裝完整 Xcode。
- [x] **Step 6: 提交本 task。** `git add macos/Package.swift macos/Sources macos/Tests`，`git commit -m "feat: integrate Rust engine with Swift InputMethodKit host"`。

### Task 6: 原生候選與最小詞庫設定

**Files:** 建立 `macos/Sources/QuickInputIME/{CandidatePanel.swift,SettingsView.swift,SettingsController.swift}`、`macos/Tests/QuickInputBridgeTests/CandidatePresentationTests.swift`；修改 InputController、SessionCoordinator、EngineModels。

**Interfaces:**
- `CandidatePanel.update(candidates: [Candidate], selectedIndex: Int?, caretRect: NSRect, visibleFrame: NSRect)`、`hide()`、`onSelect: ((Int) -> Void)?`。
- `SettingsController.show()`，使用獨立 EngineSession 執行 list／add／remove 英文辨識詞彙，不借用活動組字 session。
- coordinator 增加唯讀 `presentation` 與 `onPresentationChange`，讓候選視窗只呈現 Rust 回應，不另做中英判斷。

- [x] **Step 1: 新增候選資料與幾何測試。** `testOnlyTypedEnglishIsPresented` 斷言 raw 候選只有已輸入內容；`testPanelFitsVisibleFrame` 覆蓋螢幕右下角與多螢幕負座標；`testClosingCandidatesKeepsPreedit` 確認第一次 Escape 不清除組字。
- [x] **Step 2: 跑 `swift test --package-path macos --filter CandidatePresentationTests` 確認尚未實作時失敗。**
- [x] **Step 3: 實作 NSPanel 與設定。** panel 使用 nonactivating 樣式，不啟用 app、不搶主文字欄位焦點；由 candidates_visible 決定是否顯示，候選變化只更新必要內容。SwiftUI 設定只呈現「英文辨識詞彙」列表及新增／刪除，顯示本機儲存錯誤，不出現英文補全功能或開關。幾何計算抽成可測的純函式，鍵盤行為維持由 Rust 決定。
- [x] **Step 4: 驗證。** Swift tests 全通過；實際啟動開發 app 驗證候選操作不改變輸入焦點、關閉設定不終止 IME。尚未安裝輸入來源前，只檢查可安全獨立顯示的 UI，真正 IMK 操作留到 Task 7。
- [x] **Step 5: 提交本 task。** `git add macos/Sources macos/Tests`，`git commit -m "feat: add native candidates and English recognition settings"`。

### Task 7: 開發 app bundle、安裝指令與實際驗收

**Files:** 建立 `macos/Resources/Info.plist`、`scripts/{build-app.sh,install-dev.sh}`、`docs/validation.md`、`README.md`、`crates/quickinput-core/tests/latency.rs`；修改 notices 與 .gitignore。

**Interfaces:**
- `./scripts/build-app.sh` 準備已驗證資源、建置 Rust／Swift，產出 `dist/QuickInput.app`；不註冊或啟用系統輸入來源。
- bundle ID `dev.quickinput.inputmethod`、executable `QuickInputIME`、InputMethodConnectionName `QuickInput_Connection`、InputMethodServerControllerClass `QuickInputController`、LSUIElement=true、NSPrincipalClass=NSApplication、最低系統 13.0；語言設定為 zh-Hant，字元支援 Hant／Latn。
- `./scripts/install-dev.sh` 僅在使用者明確執行時安裝至 `~/Library/Input Methods/QuickInput.app`；不改預設、不自動切換、不 kill 程序；若已有安裝先保留帶時間戳備份。升級若需要登出登入，清楚列在 README。

- [x] **Step 1: 實作 bundle 腳本與開發安裝腳本。** bundle 包含 executable、Info.plist、編譯字典、英文詞表、notices；Contents/Resources 保留與專案 resources 相同結構，字典放在其下 dictionaries/generated、英文詞表放在其下 english-terms.txt。本機開發採 ad hoc 簽署；不要聲稱已通過 Developer ID 公證或可直接公開發行。C ABI staticlib 的連結不能依賴工作資料夾的絕對路徑。
- [x] **Step 2: 驗證產物本身。** 執行 `./scripts/build-app.sh`、`plutil -lint dist/QuickInput.app/Contents/Info.plist`、`codesign --verify --deep --strict dist/QuickInput.app`、`otool -L dist/QuickInput.app/Contents/MacOS/QuickInputIME`；確認沒有 `/opt/homebrew`、工作目錄或 target 下 dylib 的執行期依賴。
- [x] **Step 3: 跑完整且必要的自動檢查。** `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`swift test --package-path macos`。新增 ignored release latency test，在字典 warm-up 後量測固定 trace：`cargo test -p quickinput-core --release --test latency -- --ignored --nocapture`，記錄樣本數、p95 與環境；目標 p95 < 10 ms，未達成如實記錄並定位瓶頸。
- [ ] **Step 4: 完成本機啟用與真實 App 驗收。** 安裝及輸入來源切換由使用者明確執行，不在 build/test 中附帶操作。取得使用者啟用後，在 TextEdit、Safari 文字欄位與 VS Code，輸入完整例句，測試英文大小寫、第一聲空白、選字、Backspace、Escape、Cmd+C／Cmd+V、Tab、切換 App、候選視窗邊緣定位。逐項記錄 PASS／FAIL／未測試與版本；未獲得系統 UI 操作或實際啟用時，保留該項為未測試，不宣稱完整驗收。
- [x] **Step 5: 寫使用說明及限制。** README 說明建置、資料來源、安裝、加入輸入來源、還原備份與移除；公開發行還需 Developer ID、公證及第三方授權交付。列出未分隔的中英歧義、未知英文 fallback 與首版不支援項目，不用示範硬編碼掩蓋限制。
- [x] **Step 6: 提交本 task。** `git add macos/Resources scripts docs/validation.md README.md THIRD_PARTY_NOTICES.md crates/quickinput-core/tests/latency.rs .gitignore`，`git commit -m "build: package development input method and document validation"`。

## 計畫自我檢查

- spec 的每項需求都對應 Task 1–7；沒有把真實字典、安裝流程或 App 驗證當作已完成。
- Review Focus 的五類風險已指派到具名測試；文字處理、FFI、持久化與 session 隔離各有責任邊界。
- Rust event／response 與 Swift Codable 欄位只用 spec 的 version 1 契約；C header 唯一來源。
- 活動組字不跨 session，settings 不借用 IME 的活動引擎，callback 順序在獨立 coordinator 測試中驗證。
- 安裝 Rust 是實作環境步驟；本次寫計畫沒有安裝工具、建立產品程式碼或啟用輸入來源。
- 較適合在本次對話由同一位實作者依序完成，因為七個 task 共享組字狀態、FFI 模型與 native 生命週期，接口調整需要連續掌握。

## 執行交接

設計已完成一次獨立 builder check，缺口已修正；計畫已按 spec 自我檢查。使用者已於同日以「開發」授權本對話依序實作；開發與自動檢查已執行，系統輸入來源的手動啟用與真實 App 驗收仍待使用者操作。
