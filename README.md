# EasySmartInput

macOS 注音／英文混合輸入法。Rust 負責注音、英文辨識與個人詞庫；Swift 負責 InputMethodKit、候選視窗與設定。

英文使用半形、保留原始大小寫，不提供英文補全或自動改寫。第一版以程式開發敘述為主要情境，例如「使用 Python 開發後端 API」。

## 先試用

建置後開啟 `dist/EasySmartInput Preview.app`，可直接在本機測試視窗輸入；它不會安裝或切換系統輸入來源。這個視窗使用真實 Rust 核心及原生 NSTextView，不能取代其他 App 的系統輸入法相容性驗收。

## 建置

需求：Apple Silicon Mac、Command Line Tools／Swift 6.2、Rust。此次實際建置環境為 macOS 26.2、Swift 6.2.1、Rust 1.99.1。程式設定最低 macOS 13，但尚未在 macOS 13 實機驗證。

```sh
./scripts/build-app.sh
```

產出：

- `dist/EasySmartInput.app`：系統輸入法，安裝後使用。
- `dist/EasySmartInput Preview.app`：直接開啟的本機測試工具。

初次建置會下載固定版本、經 SHA-256 驗證的官方酷音原始碼及詞庫，並使用官方工具編譯字典。一般打字不需要網路或 Homebrew，app 內已包含執行期字典。兩個 app 都只有本機開發用的 ad hoc 簽署，尚未完成 Apple 公證。

App 圖示採「中／E」斜向構圖與暖瓷朱紅配色（米白 #F4EFE6、朱紅 #B3392F、墨灰 #30343B）。建置時會產生完整 10 張 iconset PNG 並封裝為 ICNS；16／32 pt 版本放大字形。輸入法選單使用 18 pt 透明單色向量 PDF，設定為系統 template 圖示以配合淺／深色外觀。可執行 `swift scripts/make-icons.swift 輸出資料夾` 另行匯出 iconset、1024 PNG、App／選單 PDF 及 18／36 px 選單 PNG。

## 製作 DMG

```sh
./scripts/build-dmg.sh
```

腳本會先建置最新 App，再於主要專案資料夾的 `dist/dmg/` 產生 `EasySmartInput-<版本>-<架構>-dev.dmg` 與對應 `.sha256` 檢查碼。即使從獨立 Git 工作樹打包，交付檔也會集中到主要專案；App 與打包暫存檔仍位於目前工作樹的 `dist/`。DMG 內包含 `EasySmartInput.app`、繁體中文安裝說明及第三方元件說明；複製 App 時保留其簽章，映像使用壓縮唯讀格式並經 `hdiutil verify` 驗證。

開啟 DMG 後，依內附說明把 App 複製至 `~/Library/Input Methods/`，再到系統設定加入輸入來源。此流程建立開發測試用映像，不執行 Developer ID 簽署或 Apple 公證。公開發行的簽署、公證與第三方授權交付仍依第一版限制處理。

## 安裝系統輸入法

確認要安裝後，在專案目錄自行執行：

```sh
./scripts/install-dev.sh
```

它會複製至 `~/Library/Input Methods/EasySmartInput.app`，遇到舊版先備份；不切換輸入來源、不變更預設鍵盤、不終止現有輸入法程序。

接著到「系統設定 → 鍵盤 → 文字輸入 → 編輯 → ＋」尋找 EasySmartInput／繁體中文。若尚未出現，登出再登入後重試。系統輸入法不能像一般 App 一樣靠雙擊開始在所有軟體輸入。

升級時先切到其他輸入來源，再執行安裝。若仍使用舊程式，登出再登入。還原時移開新版，再將帶時間戳的備份改回 EasySmartInput.app；移除時先移除系統設定中的輸入來源，再用 Finder 將已安裝 app 移到垃圾桶。個人詞庫不會隨 app 被刪除。

由 QuickInput 0.2.0 升級：新版名稱為 EasySmartInput，系統識別碼也已更新。先切到 ABC，再安裝並加入 EasySmartInput 輸入來源；確認可用後，移除舊的 QuickInput 輸入來源並備份舊 App。既有資料目錄沿用原路徑，英文詞庫、快捷片語與標點偏好可繼續使用，不需搬移資料庫。專案資料夾及內部 Rust／Swift 模組名稱保留，與 App 的對外名稱分開管理。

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
| 有組字時按 Left／Right／Tab 或快捷鍵 | 先確認目前文字，再交還原 App |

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

從輸入法選單開啟「EasySmartInput 設定…」，或在 Preview 點「設定…」。設定頁提供標點符號、快捷片語及英文詞庫三個分頁。英文詞彙比對忽略大小寫，但送出文字仍維持原始輸入；新增詞彙及其他設定從下一段組字生效。

快捷片語可新增、編輯內容、刪除及開關提示。代號區分大小寫，限 1–64 個字元，以英文字母開頭，後續可含英數、底線與連字號；內容可為網址、中文、emoji 或多行程式片段，最多 8192 UTF-8 bytes。例：新增 `apiurl` → `https://api.example.com/`，在新組字／空白後完整輸入 `apiurl`，游標附近出現提示，按 Tab 或點「Tab 插入」才替換。

只有完整代號吻合才顯示片語，不補全代號前綴、不自動展開、不從已送出的宿主文字回刪。Esc 關閉提示並保留原本輸入；一般快捷鍵、Enter、Space 與模式切換不插入片語。全英文模式遇到可能形成代號的前綴時，暫時保留組字供確認替換，不吻合就照原文送出。片語內容始終照儲存原文插入，不套用中文標點轉換。

- 正式輸入法資料：`~/Library/Application Support/QuickInput/user.sqlite3`。
- 本機測試資料：系統暫存目錄下的 `QuickInputPreview/user.sqlite3`。
- 上述舊名稱目錄為更名相容性保留；請勿手動改名，避免建立新的空白詞庫。
- 儲存內容：標點／片語偏好、自訂快捷片語、個人英文詞彙與中文選字頻率，不記錄逐鍵紀錄或整段輸入歷史。
- SQLite 寫入由背景 writer 執行；無法儲存時仍可在記憶體模式輸入，錯誤狀態可在設定中查看。

## 驗證

```sh
~/.cargo/bin/cargo test --workspace
~/.cargo/bin/cargo fmt --check
~/.cargo/bin/cargo clippy --workspace --all-targets -- -D warnings
./scripts/test-swift.sh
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
