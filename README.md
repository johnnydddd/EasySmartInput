# EasySmartInput

macOS 注音／英文混合輸入法。Rust 負責注音、英文辨識與個人詞庫；Swift 負責 InputMethodKit、候選視窗與設定。

英文使用半形、保留原始大小寫，不提供英文補全或自動改寫。第一版以程式開發敘述為主要情境，例如「使用 Python 開發後端 API」。

專案儲存庫：[johnnydddd/EasySmartInput](https://github.com/johnnydddd/EasySmartInput)。目前 App 版本為 **0.3.3／組建 8**，可在「設定 → 關於」查看實際安裝版本。

## 功能總覽

- 大千式注音與半形英文混合輸入，可用中／英（Caps Lock）鍵切換全英文模式。
- Shift／Option 依標準 QWERTY 鍵帽輸出符號，混打模式可選半形或全形中文標點。
- 自訂快捷片語：完整輸入代號後顯示提示，按 Tab 或點擊確認才插入。
- 個人英文詞庫、中文選字頻率與依讀音置頂候選詞。
- 候選字體、每頁數量、水平／垂直排列，以及模式切換提示設定。
- 四種自訂快捷鍵動作，僅在 EasySmartInput 啟用時生效。
- 以 JSON 備份與還原個人資料及設定；一般輸入在本機處理，不需要網路。
- 原生 SwiftUI 設定介面、可直接開啟的本機測試 App，以及 DMG 內的圖形化安裝程式。

## 先試用

建置後開啟 `dist/EasySmartInput Preview.app`，可直接在本機測試視窗輸入；它不會安裝或切換系統輸入來源。這個視窗使用真實 Rust 核心及原生 NSTextView，不能取代其他 App 的系統輸入法相容性驗收。

## 建置

需求：Apple Silicon Mac、Command Line Tools／Swift 6.2、Rust。此次實際建置環境為 macOS 26.2、Swift 6.2.1、Rust 1.99.1。程式設定最低 macOS 13，但尚未在 macOS 13 實機驗證。

```sh
git clone https://github.com/johnnydddd/EasySmartInput.git
cd EasySmartInput
./scripts/build-app.sh
```

若已複製專案，在專案根目錄執行 `./scripts/build-app.sh` 即可。

產出：

- `dist/EasySmartInput.app`：系統輸入法，安裝後使用。
- `dist/EasySmartInput Preview.app`：直接開啟的本機測試工具。

初次建置會下載固定版本、經 SHA-256 驗證的官方酷音原始碼及詞庫，並使用官方工具編譯字典。一般打字不需要網路或 Homebrew，app 內已包含執行期字典。建置產生的 App 都只有本機開發用的 ad hoc 簽署，尚未完成 Apple 公證。

App 圖示採「中／E」斜向構圖與暖瓷朱紅配色（米白 #F4EFE6、朱紅 #B3392F、墨灰 #30343B）。建置時會產生完整 10 張 iconset PNG 並封裝為 ICNS；16／32 pt 版本放大字形。輸入法選單使用 18 pt 透明單色向量 PDF，設定為系統 template 圖示以配合淺／深色外觀。可執行 `swift scripts/make-icons.swift 輸出資料夾` 另行匯出 iconset、1024 PNG、App／選單 PDF 及 18／36 px 選單 PNG。

## 製作 DMG

```sh
./scripts/build-dmg.sh
```

腳本會建置輸入法與圖形化安裝程式，再於主要專案的 `dist/dmg/` 產生 `EasySmartInput-<版本>-<架構>-dev.dmg` 與 `.sha256` 檢查碼。DMG 內包含「安裝 EasySmartInput.app」、繁體中文安裝說明及第三方元件說明。輸入法 App 內嵌在安裝程式中，安裝時不需要另外下載，也不依賴 DMG 旁的其他檔案。

若只需要建置安裝程式，可執行 `./scripts/build-installer.sh`，產物為 `dist/安裝 EasySmartInput.app`。安裝程式與內嵌 App 均驗證簽章，DMG 以壓縮唯讀格式封裝並經 `hdiutil verify` 驗證。目前仍為 ad hoc 簽署的開發測試版，尚未完成 Developer ID 簽署與 Apple 公證。

## 安裝系統輸入法

1. 先將目前輸入來源切換為 ABC。
2. 開啟 DMG，雙擊「安裝 EasySmartInput」。
3. 確認版本與安裝位置，按「安裝」。程式會建立資料夾、驗證安裝檔，並先備份舊版再安裝新版。
4. 安裝完成後會登錄輸入法並確認 macOS 能列出實際輸入模式，再自動開啟鍵盤設定。到「文字輸入 → 編輯 → ＋」，搜尋 EasySmartInput，或在「繁體中文」下尋找並加入。
5. 從螢幕右上角輸入法選單選擇 EasySmartInput，之後即可退出 DMG。

0.3.3 修正 0.3.2 在重啟後仍無法出現的識別碼格式問題。已安裝 0.3.2 的使用者可直接執行新版安裝程式更新；個人詞庫與設定沿用原有資料。

安裝位置為 `~/Library/Input Methods/EasySmartInput.app`，只安裝至目前帳號，不變更系統預設輸入來源或個人詞庫。首次加入若清單尚未顯示，請先儲存工作，再登出 macOS 並重新登入。系統輸入法不能像一般 App 一樣靠雙擊開始在所有軟體輸入。

更新同樣使用圖形化安裝程式。舊版會保留在帶時間戳的 `EasySmartInput.app.backup-*` 資料夾，成功頁提供「在 Finder 顯示備份」。安裝先在同一目的資料夾的隱藏暫存位置完成複製與驗證；若替換失敗，會嘗試還原舊版，並顯示錯誤。安裝期間無法關閉或結束安裝程式，以免中斷作業；程式不會強制結束正在執行的輸入法，也不會自行登出。

若更新後仍使用舊程式，請登出再登入。還原時先切到 ABC，移開新版，再將備份改回 `EasySmartInput.app`。移除時先在系統設定移除輸入來源，再用 Finder 將已安裝 App 移到垃圾桶。個人詞庫不會隨 App 被刪除。

開發者也可在已建置的專案根目錄執行：

```sh
./scripts/install-dev.sh
```

這個命令列方式同樣會複製 App 並備份舊版，之後需自行開啟鍵盤設定加入輸入來源。

由 QuickInput 0.2.0 升級：新版名稱為 EasySmartInput，系統識別碼也已更新。先切到 ABC，再安裝並加入 EasySmartInput；確認可用後，移除舊的 QuickInput 輸入來源並備份舊 App。既有資料目錄沿用原路徑，英文詞庫、快捷片語與標點偏好可繼續使用，不需搬移資料庫。內部 Rust／Swift 模組名稱保留舊名，與 App 的對外名稱分開管理。

## 操作

| 操作 | 行為 |
|---|---|
| 大千式注音按鍵 | 注音組字、中文候選 |
| 英文或程式識別字 | 原樣保留半形與大小寫 |
| 中／英（Caps Lock）實體鍵 | 在中英混打與全英文模式之間切換，先確認目前組字 |
| 注音尚缺聲調時按 Space | 第一聲 |
| 完整中文或英文 token 按 Space | 確認文字並加入一個半形空白 |
| 有組字時按 Enter | 確認目前解讀，不加換行 |
| Down／Up | 開啟或移動候選 |
| 快捷片語提示出現時按 Tab | 將目前完整代號替換為自訂內容 |
| 候選開啟時按 Escape | 關閉候選，保留組字 |
| 再按 Escape | 清除尚未確認的組字 |
| Backspace | 回退一個原始按鍵並重新辨識 |
| 有組字時按 Left／Right／Tab 或未設定的快捷鍵 | 先確認目前文字，再交還原 App；水平候選開啟時左右鍵改為選字 |

沒有組字時，空白、Enter、Tab、方向鍵與刪除鍵都交還原 App。第一版不使用數字鍵選字，以免和注音聲調衝突。
快捷片語精確吻合時，Tab 優先插入片語；Shift＋Tab 保留導覽語意，Enter／Space 不展開片語。

### 全英文模式

按一次鍵盤的「中／英／Caps Lock」鍵切到全英文，再按一次回到混打。全英文模式每個半形字元立即送出，不產生注音組字或候選、不補全；例如 `su3` 直接輸出 `su3`。大寫使用 Shift，中／英鍵只切換模式。Shift／Option 的鍵帽符號規則在兩種模式都相同。

切換前會確認目前解讀或已選候選，避免遺失或重複組字。清除組字與同一 session 再啟用會保留模式；新的文字輸入 session 及重新啟動預設為混打。測試視窗的「中／英：混打／英文」按鈕可查看與切換模式，正式輸入法選單也提供切換項目。

macOS 也提供用中／英鍵切換非拉丁與 ABC 等拉丁輸入來源的設定。若系統先處理按鍵並切到 ABC，便由 ABC 輸入；若要固定留在 EasySmartInput 使用內部模式，請在「系統設定 → 鍵盤 → 文字輸入 → 編輯」手動關閉「使用大寫鎖定鍵來切換…」。EasySmartInput 僅處理送到自己的事件，不修改這項系統設定。設定說明見 [Apple 支援](https://support.apple.com/zh-tw/guide/mac-help/mchl84525d76/mac)。

### 標點與數字

預設依標準 QWERTY 鍵帽輸出半形字元：Shift 送出上排符號，Option 強制送出下排字元，Option＋Shift 送出上排符號。有組字時先確認目前解讀或已選候選，再立即接上字元，不需另外按 Enter。以下為預設半形模式的對照表。

「設定 → 標點符號」可切換混打模式使用中文標點，例如 Option＋句點輸出 `。`、Option＋方括號輸出 `「」`、Shift＋方括號輸出 `『』`、Shift＋逗號／句點輸出 `〈〉`。其他標點使用對應全形字元。數字與全英文模式仍固定半形。英文識別字內的 Shift 底線及原本組字內的 `main.py` 等符號保留原文；Option 明確送出的標點則依設定轉換。

| 按鍵 | Shift | Option | Option＋Shift |
|---|---|---|---|
| `1` | `!` | `1` | `!` |
| `2` | `@` | `2` | `@` |
| `3` | `#` | `3` | `#` |
| `4` | `$` | `4` | `$` |
| `5` | `%` | `5` | `%` |
| `6` | `^` | `6` | `^` |
| `7` | `&` | `7` | `&` |
| `8` | `*` | `8` | `*` |
| `9` | `(` | `9` | `(` |
| `0` | `)` | `0` | `)` |
| `-` | `_` | `-` | `_` |
| `=` | `+` | `=` | `+` |
| `[` | `{` | `[` | `{` |
| `]` | `}` | `]` | `}` |
| `\` | `\|` | `\` | `\|` |
| `;` | `:` | `;` | `:` |
| `'` | `"` | `'` | `"` |
| `,` | `<` | `,` | `<` |
| `.` | `>` | `.` | `>` |
| `/` | `?` | `/` | `?` |
| `` ` `` | `~` | `` ` `` | `~` |

沒有修飾鍵的注音鍵仍用於組字，例如 `, . / ; -`。要直接輸入這些標點可搭配 Option。Option＋字母、Option＋方向鍵，以及含 Command／Control 的組合鍵，先確認組字後交還原 App 處理。

例句可重播如下，`␠` 表示 Space：

1. `g3m/4` → 使用 → Enter → ␠
2. `Python` → ␠
3. `d9␠z8␠` → 開發 → Enter
4. `c.42j0␠` → 後端 → Enter → ␠
5. `API` → Enter

結果：`使用 Python 開發後端 API`，不含中英模式切換。

## 個人詞庫與資料

從輸入法選單開啟「EasySmartInput 設定…」，或在 Preview 點「設定…」。設定視窗提供「一般與快捷鍵、候選字、標點符號、快捷片語、英文詞庫、備份與還原、關於 EasySmartInput」七個側欄頁面。關於頁顯示軟體圖示、介紹、版本與組建編號，版本資訊直接讀取目前 App 的 Info.plist。英文詞彙比對忽略大小寫，但送出文字仍維持原始輸入；詞庫、片語、標點與置頂排序從下一段組字生效，候選外觀可立即更新。

快捷片語可新增、編輯內容、刪除及開關提示。代號區分大小寫，限 1–64 個字元，以英文字母開頭，後續可含英數、底線與連字號；內容可為網址、中文、emoji 或多行程式片段，最多 8192 UTF-8 bytes。例：新增 `apiurl` → `https://api.example.com/`，在新組字／空白後完整輸入 `apiurl`，游標附近出現提示，按 Tab 或點「Tab 插入」才替換。

只有完整代號吻合才顯示片語，不補全代號前綴、不自動展開、不從已送出的宿主文字回刪。Esc 關閉提示並保留原本輸入；一般快捷鍵、Enter、Space 與模式切換不插入片語。全英文模式遇到可能形成代號的前綴時，暫時保留組字供確認替換，不吻合就照原文送出。片語內容始終照儲存原文插入，不套用中文標點轉換。

### 模式提示與快捷鍵

切換中英或標點全半形時，螢幕下方會短暫顯示有效模式；全英文一律顯示半形。提示預設開啟 1.2 秒，可關閉或設為 0.5–3 秒，不會搶焦點，失焦後自動隱藏。

可自訂「切換中英模式、切換標點全半形、開啟設定、開關快捷片語提示」四種動作。快捷鍵預設全部未設定，原有 Caps Lock 保留。在設定頁按「錄製快捷鍵…」，使用 Control＋Option 或 Command＋Option 搭配 QWERTY 英數／符號鍵，可再加 Shift；按 Esc 取消，按「清除」解除綁定。重複組合與保留的非字元鍵不接受，按住按鍵不會連續切換。錄製時不執行既有自訂動作。

快捷鍵只在 EasySmartInput 啟用且收到事件時生效；系統或宿主 App 已攔截的組合可能無法使用。沒有全域鍵盤監聽或新增權限，也沒有選取文字／剪貼簿建立片語功能。

### 候選字個人化

可調字體 12–32 pt、每頁 3–12 個、水平／垂直排列；預設為 15 pt、每頁 8 個、垂直排列。上下鍵導覽，Page Up／Page Down 或面板按鈕換頁；水平排列也可用左右鍵。點候選確認文字，點旁邊的星號只置頂／取消置頂，不提交或搶焦點。長詞提供 tooltip，面板會配合可用螢幕範圍捲動。

置頂依讀音儲存，優先於既有選字頻率，同讀音可有多個置頂詞；原文候選不提供置頂。設定頁可查看注音與取消置頂。其他工作階段的詞庫或備份變更不改寫目前 token；在目前面板明確按星號則可立即重排並保留原選取詞。

### 備份與還原

在「備份與還原」匯出 JSON，包含個人英文詞庫、快捷片語、置頂詞、選字頻率，以及標點、模式提示、候選外觀與快捷鍵設定。不包含內建字典、臨時組字或逐鍵歷史。匯出採 atomic write；記憶體 fallback 可匯出目前資料，儲存警告仍會顯示。

匯入上限 16 MiB，先顯示資料數量，再確認「匯入並取代」。此操作會取代目前個人資料，建議先匯出備份；取消、無效格式／版本、重複資料或寫入失敗均不部分覆蓋原資料。還原會在單一資料庫交易成功後才更新共用快取。第一版備份格式為 EasySmartInputBackup／version 1；不包含多台 Mac 自動同步。

- 正式輸入法資料：`~/Library/Application Support/QuickInput/user.sqlite3`。
- 本機測試資料：系統暫存目錄下的 `QuickInputPreview/user.sqlite3`。
- 上述舊名稱目錄為更名相容性保留；請勿手動改名，避免建立新的空白詞庫。
- 儲存內容：標點／片語／模式提示／候選字／快捷鍵偏好、自訂快捷片語、置頂詞、個人英文詞彙與中文選字頻率，不記錄逐鍵紀錄或整段輸入歷史。
- SQLite 寫入由背景 writer 執行；無法儲存時仍可在記憶體模式輸入，錯誤狀態可在設定中查看。

## 程式碼結構與技術棧

| 路徑 | 用途與技術 |
|---|---|
| `crates/quickinput-core/` | Rust 輸入引擎、酷音注音處理、個人詞庫與 SQLite 儲存 |
| `crates/quickinput-ffi/` | Rust 對 Swift 提供的 C ABI 介面 |
| `macos/Sources/QuickInputBridge/` | Swift 與 Rust 溝通、輸入事件及工作階段狀態 |
| `macos/Sources/QuickInputIME/` | InputMethodKit 系統輸入法、AppKit 候選視窗與 SwiftUI 設定頁 |
| `macos/Sources/InstallerCore/` | 安裝檔驗證、暫存複製、舊版備份與失敗還原 |
| `macos/Sources/EasySmartInputInstaller/` | 原生圖形化安裝介面與鍵盤設定引導 |
| `macos/Resources/` | App 版本、輸入來源設定及 DMG 安裝說明 |
| `resources/` | 內建英文詞彙、酷音字典來源及版本鎖定資料 |
| `scripts/` | 字典準備、建置、測試、圖示產生及 DMG 打包腳本 |
| `docs/` | 設計、實作計畫與驗證紀錄 |

`dist/`、`artifacts/`、`target/`、`macos/.build/`、`.cache/` 與 `.superpowers/` 是本機產物或工作紀錄，不納入 Git。正式 App 名稱為 EasySmartInput；內部的 `quickinput-*` crate、Swift 模組及相容性資料目錄保留舊名。

## 驗證

```sh
~/.cargo/bin/cargo test --workspace
~/.cargo/bin/cargo fmt --check
~/.cargo/bin/cargo clippy --workspace --all-targets -- -D warnings
./scripts/test-swift.sh
./scripts/test-installer.sh
~/.cargo/bin/cargo test -p quickinput-core --release --test latency -- --ignored --nocapture
```

Swift 驗證採可執行的 contract checks，因此只有 Command Line Tools 也可執行，不需要先安裝完整 Xcode／XCTest。

實測結果及尚未驗證的項目見 [docs/validation.md](docs/validation.md)。

## 第一版限制

- 只提供 Apple Silicon 建置；Intel 與其他平台尚未支援。
- 以空白、聲調與 Enter 等邊界辨識。任意不分隔的中英字串仍可能有歧義。
- 未知英文若也像合法注音，可能需要選取原始半形候選，或加入個人英文辨識詞庫。
- 第一版只支援組字尾端輸入／刪除，單段組字最多保留 128 個按鍵事件；更長內容分段確認。
- 目前尚未透過已啟用的系統輸入來源，在 TextEdit、Safari、VS Code 完成人工相容性驗收。
- 公開發行前，仍需完成 Developer ID、公證、第三方授權交付與不同 macOS 版本測試。

第三方來源與授權見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)，設計與實作計畫位於 `docs/superpowers/`。
