<div align="center">

# EasySmartInput

**為 macOS 開發者與日常中英混打使用者設計的繁體中文注音輸入法。**

原生 macOS 介面 · Rust 輸入引擎 · 可選的本機 AI 智慧選字

[![原始碼版本 v0.5.20](https://img.shields.io/badge/source-v0.5.20-2563eb)](version.json)
[![Platform](https://img.shields.io/badge/macOS-Apple%20Silicon-555)](#系統需求)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

**[下載 v0.5.12 安裝檔（12.1 MiB）](https://github.com/johnnydddd/EasySmartInput/releases/download/v0.5.12/EasySmartInput-0.5.12-arm64-dev.dmg)** · [版本說明與校驗檔](https://github.com/johnnydddd/EasySmartInput/releases/tag/v0.5.12)

[安裝](#安裝) · [使用方式](#使用方式) · [專業詞庫](#專業詞庫) · [智慧選字](#智慧選字) · [資料與隱私](#資料與隱私) · [開發與建置](#開發與建置)

</div>

EasySmartInput 使用大千式注音鍵盤。你可以在同一段組字裡輸入「使用 Python 開發後端 API」或「共 12.5 公斤」，按方向鍵回頭改字，最後按 Enter 送出整句。英文保留原始大小寫，接在中文後方時會自動補上空格。

## v0.5.20 更新重點

- **模型下載體驗一致化**　「標準版 102M」與「進階版 325M」在設定頁皆採相同的「下載模型／移除模型」操作流程，切換等級時不會強制啟動下載，點選「下載模型」後再開始下載並驗證 SHA-256。

## v0.5.19 更新重點

- **進階版 325M 雙任務 INT8 模型下載與驗證**　完成 `MacBERT-Large-CoreML-v1.zip`（約 292 MB，INT8 量化＋6 類標點分類頭）建置與校驗設定；設定頁「進階版 325M」支援一鍵下載與離線 `.zip` 匯入，實機 Apple Silicon M4 選字延遲 P50 約 21 ms。

## v0.5.18 更新重點

- **分級本機 AI 模型（標準版 102M／進階版 325M）**　在「智慧選字」可切換「標準版 102M」（CKIP BERT FP16）與「進階版 325M」（MacBERT Large INT8 雙任務模型，支援透過 `./scripts/build-ai.sh --tier advanced` 建置或從設定頁匯入 `.zip` 模型包）。各等級模型獨立儲存，切換時不需重新下載另一等級。
- **選字＋智慧標點雙任務升級**　在「標點符號 → 智慧」模式下，靜態規則先以微秒級處理明確句型（並補齊「檔案在哪裡」與 `UTF-8` 連字號識別字支援）；若同時啟用 AI，組字停頓時會由本機 Core ML 模型預判一般日常語句與無連接詞複句標點（例如「我今天很忙晚點再回你」送出「我今天很忙，晚點再回你。」），並嚴格驗證零字元竄改。

## v0.5.17 更新重點

- **跨句置頂**　新點選的星號依候選字詞與讀音儲存，重新輸入同音的字詞時也能看見星號。

## v0.5.16 更新重點

- **星號置頂**　修正句中候選的置頂排序與星號狀態，點擊後顯示儲存結果。

## v0.5.15 更新重點

- **方向鍵選字**　未確認文字第一次按 ← 會標示最後一個字。無論直接按 ↑ 或 ↓，或先用 ← 標示字詞，候選窗都從第一頁第一項開始。

## v0.5.13 更新重點

- **句中刪除**　用方向鍵標示未確認的字詞後，按 Delete（⌫）會刪除標示範圍左側的一個字，並保留原先標示的字。

## v0.5.12 更新重點

- **DMG 安裝器自動重新載入**　更新時，安裝器會在驗證新版後正常結束正在執行的舊版。如果目前使用 EasySmartInput，安裝器會暫切鍵盤配置、載入新版並恢復原輸入來源。

## v0.5.11 更新重點

- **專業詞庫索引瘦身與防禦強化**　建置時將 `domains.bin` 讀音編碼為單一位元組抽象注音符號（`domains.tsv` 維持標準 UTF-8 注音），專業詞庫索引檔由約 40.3 MiB 縮減至 24.9 MiB，並強化損壞檔案與控制字元檢查。
- **DMG 壓縮格式**　安裝映像改用 macOS 原生 `ULMO`（LZMA）壓縮，下載大小由 19.2 MiB 降至 12.1 MiB。

## v0.5.10 更新重點

- **個人中文詞庫**　在「中文詞庫」新增 1–10 個漢字及對應注音，也可搜尋、編輯和刪除。新增後從下次組字生效，個人置頂優先於自訂詞。JSON 備份會包含中文詞庫。
- **專業詞庫多音字**　「角色」「酵素」「調變」等術語支援多組注音讀音。詞庫使用與鍵盤配置無關的注音格式。
- **依 App 記憶模式**　預設在本次輸入法執行期間，為每個 App 記住上次使用的混打或全英文。可在「一般與快捷鍵」關閉。
- **智慧標點**　擴充常見問句、職場陳述與複句，例如「如果測試通過我就合併」會送出「如果測試通過，我就合併。」
- **安全輸入提示**　若能辨識背景 App 持有安全輸入，會在選單顯示來源及排除方式。正常的密碼輸入不會彈出警告。

## 系統需求

- Apple Silicon Mac（arm64），macOS 13 以上。選用的 Core ML 智慧選字需 macOS 14 以上。
- 目前提供 ad hoc 簽署的開發版，尚未經 Apple 公證。實測環境為 Apple M4、macOS 26.2。

## 安裝

1. 從 [GitHub Releases](https://github.com/johnnydddd/EasySmartInput/releases/latest) 下載檔名以 **`arm64-dev.dmg`** 結尾的安裝檔。一般輸入、20 套專業詞庫和 Emoji 快選都包含在內。
2. 開啟 DMG，雙擊「安裝 EasySmartInput」，再按「安裝」。使用 v0.5.11 或更早的安裝包時，請先切換至 ABC。
3. 首次安裝時，前往「系統設定 → 鍵盤 → 文字輸入 → 編輯 → ＋」，在「繁體中文」下加入 EasySmartInput。
4. 從選單列切換至 EasySmartInput。開啟「文字編輯」，依序按 `su3cl3` 和 Enter，試打「你好」。

若清單中找不到 EasySmartInput，請先儲存工作，再登出 macOS 並重新登入。

**更新**　從「EasySmartInput 設定 → 關於」檢查更新，下載新版 DMG 後依第 2 步安裝。個人詞庫、快捷片語與設定會沿用。從內建模型版升級且已啟用 AI 時，首次使用會自動下載獨立模型。

自 v0.5.12 起，安裝器會協助重新載入 EasySmartInput。若安裝器提示重新載入失敗且「關於」仍顯示舊版，請儲存工作後登出再登入。

**移除**　切換至 ABC，在鍵盤設定移除 EasySmartInput 輸入來源，再移除 `~/Library/Input Methods/EasySmartInput.app`。若也想釋放模型空間，請先在「智慧選字」按「移除模型」。

## 使用方式

### 四欄選字與句中編輯

輸入注音後按 **↓** 開啟候選窗。直式候選超過一頁時，按 **→** 展開四欄。預設每欄 8 個，一次最多看到 32 個候選。數字只對應目前欄，滑鼠可以點選任一欄。點候選旁的星號可依讀音置頂，儲存失敗時會顯示重試提示。

| 按鍵 | 行為 |
|---|---|
| 中／英（Caps Lock） | 切換中英混打／全英文 |
| ↑／↓ | 直接按 ↑ 或 ↓，或先用 ← 標示字詞，都從第一頁開啟候選窗。開窗後按 ↑ 或 ↓ 逐項瀏覽 |
| ←／→ | 第一次按 ← 標示最後一個字，再按方向鍵移動。可在標示字詞後插入；水平候選開啟時可導覽候選 |
| 直式候選框 → | 有更多候選時向右展開為四欄，←／→ 換欄，首欄按 ← 收合。Page Up／Page Down 每次翻四欄 |
| 1–9／滑鼠點擊 | 數字選擇目前欄的字詞，滑鼠可直接選擇任一欄，支援數字鍵盤；空號會保留目前組字 |
| Enter | 選取中文候選後可繼續編輯，再按一次送出整句。選取 Emoji 或原文候選會直接送出 |
| Space | 完成第一聲注音、確認中文候選，或在已完成的組字中加入半形空格 |
| Home／End | 在已完成的中文或混合組字中移到句首／句尾 |
| Fn＋Delete（向前刪除） | 刪除組字游標右側的一個字，句尾保留原文 |
| Delete（⌫） | 句中刪除標示範圍左側的一個字，句尾刪除最後一個字，未完成注音時刪除一個注音鍵 |
| Esc | 關閉候選或片語提示，再按 Esc 可取消組字 |
| Tab | 確認完整代號對應的快捷片語 |
| Shift／Option | 輸出對應 QWERTY 鍵帽的符號 |

全英文模式直接輸出半形英文。若 macOS 先攔截 Caps Lock 切換系統輸入來源，可至系統鍵盤設定調整該選項。

### Emoji 快選

在混打模式輸入「開心」「謝謝」「生日快樂」等關鍵詞，按 ↓ 展開候選。原文字排在第一個，按 **2** 可選第一個 Emoji。例如「我開心」會變成「我😊」。**選取 Emoji 會替換句尾關鍵詞並送出整句**。想保留文字，按 Esc 關閉候選窗即可。

### 智慧標點

到「設定 → 標點符號」選擇「智慧」。按 Enter 確認中文組字時，輸入法會依本機句型規則補上句號、問號、驚嘆號，或在明確的分句間加逗號。例如「你好嗎」會送出「你好嗎？」。「會議紀錄」等詞組會原樣送出。按 Shift＋Enter 可直接送出原文。

用 Shift 或 Option 手動輸入標點時，中文後用全形，英文與數字後用半形。右括號會沿用左括號的寬度，例如「使用（API）」。

### 快捷片語

在「設定 → 快捷片語」新增代號 `apiurl`，將內容設為 `https://api.example.com/`。在新組字或空格後完整輸入 `apiurl`，按 Tab 或點選提示即可插入網址。代號區分大小寫，也可用來插入多行程式碼。

### 設定

從選單列的 EasySmartInput 開啟設定，或在本機測試視窗中點擊設定。

| 分頁 | 可調整內容 |
|---|---|
| 一般與快捷鍵 | 每個 App 的中英文模式記憶、提示時間、自訂快捷鍵 |
| 候選字 | 字體大小、每頁候選數、垂直或水平排列、Emoji 快選、管理置頂候選 |
| 智慧選字 | AI 開關、模型下載進度、移除與 Core ML 運算狀態 |
| 標點符號 | 半形、全形或智慧補標點 |
| 專業詞庫 | 搜尋領域與範例詞，分別啟用各套詞庫 |
| 快捷片語 | 新增、編輯與移除代號 |
| 中文詞庫 | 新增、搜尋與編輯帶有注音的個人中文詞彙 |
| 英文詞庫 | 新增與管理個人英文識別詞 |
| 備份與還原 | 匯出及匯入 JSON 個人資料 |
| 關於 | 版本及組建資訊 |

<details>
<summary>進階標點符號與快捷鍵</summary>

預設 Shift 輸出上排鍵帽、Option 輸出下排鍵帽、Option＋Shift 輸出上排鍵帽。混打時可在設定中使用全形中文標點，例如 Option＋句點輸出「。」，Option＋方括號輸出 `「」`，Shift＋方括號輸出 `『』`。

全英文模式與數字固定使用半形。無修飾鍵的注音標點鍵仍用於注音組字。

可自訂四種快捷鍵：切換中英模式、切換標點全半形、開啟設定、開關快捷片語提示。支援 Control＋Option 或 Command＋Option 搭配 QWERTY 英數、符號鍵，可再加 Shift。快捷鍵僅在 EasySmartInput 啟用且收到事件時生效。

</details>

## 專業詞庫

在「設定 → 專業詞庫」搜尋領域或範例詞，可同時開啟多套，從下次組字生效。單獨輸入完整讀音時，符合的術語會優先顯示。遇到句中同音詞，引擎會保留上下文的首選，並把術語放到候選前排。個人置頂和選字紀錄優先。

20 套詞庫合計 **571,418 個不重複詞條**。跨領域用語會分別計入各套數量。讀音採用標準注音，一詞可收錄多種讀音。[詞庫來源與授權](THIRD_PARTY_NOTICES.md#professional-dictionaries)

<details>
<summary>查看 20 套詞庫的詞條數與範例</summary>

| 領域 | 詞條數 | 範例 |
|---|---:|---|
| 軟體開發 | 120,993 | 部署、快取、執行緒 |
| 金融投資 | 7,162 | 股利、殖利率、本益比 |
| 醫療 | 35,015 | 病歷、心率、胰島素 |
| 法律與行政 | 3,941 | 權利、契約、損害賠償 |
| 會計 | 3,876 | 折舊、應收帳款 |
| 企業管理與行銷 | 13,466 | 市場區隔、品牌權益 |
| 電子工程 | 101,281 | 半導體、積體電路 |
| 電機工程 | 170,199 | 變壓器、電動機 |
| 通訊工程 | 9,989 | 頻寬、調變 |
| 機械與航太 | 127,675 | 齒輪、渦輪機 |
| 土木工程 | 26,596 | 混凝土、橋梁 |
| 數學 | 15,807 | 矩陣、微分 |
| 統計學 | 11,054 | 標準差、信賴區間 |
| 物理學 | 19,462 | 量子力學、光子 |
| 化學 | 24,657 | 催化劑、化學反應 |
| 生命科學與生態 | 12,182 | 細胞、生態系 |
| 藥學 | 4,748 | 藥物動力學、生體可用率 |
| 心理學 | 11,520 | 認知失調、古典制約 |
| 教育學 | 3,216 | 課程設計、形成性評量 |
| 新聞傳播 | 13,855 | 議題設定、媒體識讀 |

</details>

## 智慧選字

在「設定 → 智慧選字」開啟 **啟用 AI 智慧選字與標點輔助**，並可選擇 **標準版 102M**（約 189 MB，CKIP BERT FP16）或 **進階版 325M**（約 292 MB，MacBERT Large INT8 雙任務模型，可線上下載、由 `./scripts/build-ai.sh --tier advanced --install` 本機建置或匯入 `.zip` 模型包）。此功能預設關閉。首次啟用時，App 會下載對應模型壓縮檔，驗證 SHA-256 後安裝。看到「已就緒」即可離線使用。

- **模型分級**　標準版 102M 與進階版 325M 的模型檔案獨立保存，切換等級時不需移除已安裝的另一組模型，並支援從本機匯入經 SHA-256 清單驗證的 `.zip` 模型包。
- **下載中**　可查看進度或取消。若下載失敗，按「重新下載」即可重試。
- **已安裝**　閒置兩分鐘或系統發出記憶體壓力通知時，會卸載推論程序。再次輸入時會在背景載入。停用 AI 會保留模型。再次啟用或更新 App 時，會重用相同版本的模型。
- **移除此等級模型**　刪除目前選取等級的本機模型並停用 AI。
- **顯示 AI 提示視窗**　可單獨關閉提示，讓智慧選字與標點繼續在背景運作。

Core ML 模型同時負責兩項本機任務：一是在既有候選中依前後文判斷「在／再」等同音字詞（完成音節後先檢查句尾，停頓約 60 ms 後複查前文並逐字回查前 16 個位置，例如將「輸入中衛確認的文字」修正為「輸入中未確認的文字」）；二是在「標點符號 → 智慧」模式下，於靜態規則未命中時為日常語句與無連接詞複句自動補上逗號及句末標點，並保證不竄改任何原文字元。單次判斷期限為 100 ms，打字和送出文字時都能繼續操作。

## 效能

在 Apple M4、macOS 26.2 上，以 Release 模式重播相同的 210 字中文段落，兩組都送出相同文字。下表量測 Rust 輸入引擎，AI 已關閉。實際按鍵到畫面顯示的時間還包含宿主 App 與 macOS 的處理時間。

| 專業詞庫 | 逐鍵延遲中位數 | 逐鍵延遲 P95 |
|---|---:|---:|
| 全部關閉 | 0.024 ms | 4.40 ms |
| 20 套全開 | 0.026 ms | 4.52 ms |

可使用 [all_professional_packs_latency](crates/easysmartinput-core/tests/latency.rs) 重跑這組測試。

## 資料與隱私

一般輸入、詞庫搜尋、選字學習與 AI 推論都在本機執行。使用者手動選定的字詞及已送出的文字可提供上下文，但 AI 只修改尚未確認的組字。模型不需雲端 API 或 API 金鑰。

- 個人資料：`~/Library/Application Support/EasySmartInput/user.sqlite3`
- AI 模型：`~/Library/Application Support/EasySmartInput/Models/`
- 備份：JSON，包含個人詞庫、選字頻率、置頂詞、片語及設定。
- 備份匯入需確認取代，匯入上限 16 MiB。舊版個人資料於新版首次啟動時自動遷移至 EasySmartInput 資料目錄。
- 不持久化逐鍵紀錄或完整輸入歷史。安全輸入模式會跳過 AI 判斷。

## 開發與建置

### 技術架構

```mermaid
flowchart LR
    A[macOS InputMethodKit] --> B[Swift / C ABI]
    B --> C[Rust 輸入引擎]
    C --> D[酷音詞庫與 SQLite]
    C --> E[候選與短上下文]
    E --> F[Core ML / CKIP BERT MLM]
    F --> C
    C --> G[AppKit 候選與 AI 提示]
    B --> H[SwiftUI 設定]
```

| 技術 | 職責 |
|---|---|
| Rust / libchewing | 注音解析、中英混合辨識、候選排序 |
| Swift / InputMethodKit | 原生 macOS 輸入法整合 |
| SwiftUI / AppKit | 設定與候選、AI 提示視窗 |
| Core ML / CKIP BERT | 本機 FP16 語境推論，允許 CPU 與 Neural Engine |
| SQLite | 個人詞庫及設定 |

### 從原始碼建置

需求：Apple Silicon、Xcode Command Line Tools、Swift 6.2、rustup 與 [專案指定的 Rust 工具鏈](rust-toolchain.toml)。一般建置只編譯推論程式。重新製作模型時需安裝 `uv` 並執行 `./scripts/build-ai.sh`，發布新模型時同步更新下載網址、大小與 SHA-256。

```sh
git clone https://github.com/johnnydddd/EasySmartInput.git
cd EasySmartInput
./scripts/build-app.sh
```

建置後可開啟 `dist/EasySmartInput Preview.app` 在本機試用，或執行：

```sh
./scripts/build-dmg.sh
```

DMG 位於 `dist/dmg/`，映像內含單一圖形化安裝 App，檔案旁附有 SHA-256 檢查碼。初次建置會下載並核驗固定版本的酷音詞庫與建置相依項目。若只需基礎輸入法版本，可透過 `EASYSMARTINPUT_BUILD_AI=0 ./scripts/build-dmg.sh` 略過 AI runtime 建置。

### 維護詞庫與推論後端

可用 `python3 scripts/dictionaries/migrate-domains.py --check` 驗證抽象注音、同詞領域遮罩與詞庫目錄。多音字修正規則收錄在 `resources/dictionaries/polyphone-overrides.tsv`。

App Sandbox 的相容性與移轉方案已記錄於架構決策文件。 [App Sandbox ADR](docs/adr/app-sandbox-evaluation.md)

- [詞庫目錄](resources/dictionaries/domains.json) 的 `id` 對應 `domains.tsv` 的位元位置，範圍為 0–63。新增詞庫請使用新的 ID，保留舊 ID，並更新範例和詞數。目錄順序只影響設定頁的顯示順序。
- [Rust 引擎](crates/easysmartinput-core/src/engine/) 分別管理按鍵、組字、句中編輯、分段、候選、智慧標點、詞庫快照和 AI 排序。
- 舊版 Candle／Metal 程式是獨立的[對照測試](scripts/ai/coreml-comparison/README.md)，有自己的 Cargo.lock，主工作區只建置輸入引擎和 FFI。

### 版本管理

[version.json](version.json) 是 App 及組建號的建置來源。建置流程自動同步至 App、安裝器和 DMG 檔名，輸入法會讀取 GitHub 上的版本檔及實際已發布的 Release 以判斷是否有更新。

```json
{
  "version": "0.5.20",
  "build": 80
}
```

### 測試

先執行 `./scripts/prepare-dictionaries.sh` 準備詞庫。`./scripts/test-swift.sh` 會重建 Rust 靜態庫並呼叫 SwiftPM 的 `swift test`，包含輸入、安裝、Core ML 分詞與詞庫測試。在只有 Command Line Tools 的環境，腳本也會設定 Swift Testing 所需的框架路徑。安裝器的簽章測試需先建置 App。

```sh
cargo test --workspace --locked
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
./scripts/test-swift.sh
./scripts/test-installer.sh
cargo test -p easysmartinput-core --release --locked --test latency -- --ignored --nocapture --test-threads=1
```

已下載模型時，可執行 `EASYSMARTINPUT_VERIFY_AI=1 ./scripts/build-app.sh`，在打包時驗證實際 Core ML 推論。

## 參與開發

歡迎在 [GitHub Issues](https://github.com/johnnydddd/EasySmartInput/issues) 提供使用情境、問題重現步驟、建議詞彙及效能回報。

程式碼主要分布於 `crates/easysmartinput-core/`、`crates/easysmartinput-ffi/`、`macos/Sources/` 和 `scripts/`。

## 授權

EasySmartInput 自行開發的程式碼採用 [MIT License](LICENSE)。

第三方元件保留各自授權。libchewing 與 libchewing-data 為 LGPL-2.1-or-later，OpenCC 與 MacBERT Large 模型為 Apache-2.0，CKIP BERT 模型為 GPL-3.0。詳見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
