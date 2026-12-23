<div align="center">

# EasySmartInput

**為 macOS 開發者與日常中英混打使用者設計的繁體中文注音輸入法。**

原生 macOS 介面 · Rust 輸入引擎 · 可選的本機 AI 智慧選字

[![Version](https://img.shields.io/badge/version-v0.4.13-2563eb)](version.json)
[![Platform](https://img.shields.io/badge/macOS-Apple%20Silicon-555)](#系統需求)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

[主要功能](#主要功能) · [效能](#效能) · [安裝](#安裝) · [使用方式](#使用方式) · [開發與建置](#開發與建置) · [授權](#授權)

</div>

EasySmartInput 是一款以台灣繁體中文與半形英文混合輸入為核心的開源輸入法。適合撰寫程式開發文件、技術討論、日常訊息，以及經常在中文、英文術語與數字之間切換的情境。

例如，可以連續輸入「使用 Python 開發後端 API」、「減少error發生」、「共3項」，保留英文大小寫與數字格式，並在確認整句前自由調整中文候選字詞。

## 主要功能

| 功能 | 說明 |
|---|---|
| **繁體中文注音** | 大千式鍵盤配置，使用酷音詞庫與繁體字詞過濾。 |
| **中英混合輸入** | 連續輸入中文、英文識別字、數字和小數，英文維持原始大小寫及半形。 |
| **本機 AI 智慧選字** | 使用前後文分析同音字詞，優先判斷最新輸入，再補查前文。 |
| **局部選字** | 句中移動游標、以粗底線標記選字範圍，可反覆選擇單字或詞語，最後確認整句。 |
| **個人化選字** | 學習選字頻率、依讀音置頂候選詞、加入個人英文詞彙。 |
| **快捷片語** | 自訂代號與內容，可插入常用網址、多行程式碼及其他文字。 |
| **中文／英文模式** | 使用中／英（Caps Lock）鍵切換全英文與混打模式。 |
| **標點全半形** | Shift、Option 依 QWERTY 鍵帽輸出符號，混打模式可選中文全形標點。 |
| **原生設定介面** | SwiftUI 設定、候選字體大小、排列方向、每頁數量及自訂快捷鍵。 |
| **備份與還原** | 以 JSON 匯出及還原個人詞庫、快捷片語、置頂與設定。 |

### 智慧選字

透過 Rust 原生推論程序（依 EdgeJev 的 choice 輸入格式）與 Laya Multilingual INT8，從既有注音候選中使用 `choice` 進行語意判斷，提示詞要求依台灣繁體中文上下文選擇常用字詞，避免生僻字。

- 完成注音字後立即檢查句尾，再於短暫停頓後評估前面的歧義字詞。
- 使用最多 6 個候選選項，支援單字及最多三字的詞語。
- 單字自動改選需 90% 的模型機率，詞語需 85%，以及相對於原首選至少 25 個百分點的差距。只有前文時採更保守的門檻。
- 保留使用者手動確認、置頂及個人化選字優先順序，AI 自動改選僅使用出現在多字詞庫中的字，並保護已辨識的開發用詞。
- 顯示 AI 就緒、判斷中、選字、確認或保留原字的提示，判斷結果約顯示 0.5 秒。
- 模型在 CPU 上離線運行，首次啟用時下載約 252 MB 的權重，之後可隨時停用或移除。

智慧選字目前為可選的實驗功能，預設停用。模型的語意正確率仍需要更廣泛的繁體中文驗收語料。

### 開發專用詞庫

內建 [295 個開發用詞](resources/dictionaries/developer.csv)及 [393 個英文辨識詞彙](resources/english-terms.txt)，涵蓋前端開發、後端服務、資料庫、程式語言、框架及常用工具。使用者也可擴充個人英文詞庫。中英交界另使用 macOS 本機英文詞典辨識一般英文單字，以支援第一聲及其他聲調的注音接續。

## 效能

EasySmartInput 使用 Rust 處理主要按鍵事件、詞庫搜尋與候選排序，Swift 負責 macOS 輸入法和非同步 AI 推論。模型推論在背景程序執行，按鍵處理及整句提交無需等待模型完成。

以下為 v0.4.6 在 **Apple M4、macOS 26.2** 的實測結果。

### Rust 基礎輸入引擎

| 測試項目 | 樣本數 | P95 | 最大耗時 |
|---|---:|---:|---:|
| 短組字按鍵處理 | 7,600 | **0.108 ms** | 0.167 ms |
| 長組字按鍵處理 | 5,000 | **0.386 ms** | 0.974 ms |

- 初次載入酷音字典約 3.893 ms。
- 共用字典後建立工作階段的中位數約 0.099 ms。

測試使用 Release 模式暖機後的按鍵重播，量測範圍為 Rust 輸入核心，AI 停用。實際跨 App 的系統輸入法、IPC 和畫面更新延遲另受宿主程式影響。

### AI 語意判斷

在同一部 Apple M4 Mac 上，使用相同的 100 筆暖機後 Laya INT8 `choice` 請求比較舊 Python 程序與 v0.4.12 原生 Rust 程序。兩者皆採 CPUExecutionProvider。

| 指標 | 舊 Python 程序（2 執行緒） | Rust / ort（4 執行緒） |
|---|---:|---:|
| 平均 | 22.00 ms | 61.74 ms |
| P50（中位數） | 22.34 ms | 62.55 ms |
| P95 | 26.90 ms | 75.85 ms |
| 最大 | 27.39 ms | 78.47 ms |

原生版本使用同一個 Laya 模型，無需封裝 Python、NumPy 與 PyInstaller。CPU 原生函式庫的計算結果可能與 Python 套件有所差異，現行採單字 90%、詞語 85% 的自動改選門檻。在 28 筆候選測試中，最終有 25 筆正確、無原本正確首選遭誤改的案例。這是小型測試，尚需擴大語料驗證。

數據包含本機推論程序的請求往返，未包含組字事件排程及視窗繪製。單次後台判斷期限為 100 ms，逾時或信心不足時保留原首選，程式啟動時先以固定測試句暖機。

### 安裝體積

| 項目 | 大小 |
|---|---:|
| 開發版 arm64 DMG（Rust） | 約 20 MiB |
| 先前 Python 版本 DMG | 約 56 MiB |
| 選用 AI 模型下載 | 約 252 MB |

安裝包包含本機推論程序及字典。AI 權重於使用者首次啟用智慧選字時下載，下載檔及解壓檔皆進行 SHA-256 驗證。

## 系統需求

- Apple Silicon Mac（arm64）。
- App 設定最低 macOS 13，AI 原生 ONNX Runtime 需 macOS 14 以上。
- 目前於 macOS 26.2 完成實測，其他 macOS 版本及 Intel Mac 仍待驗證。

## 安裝

可到 [GitHub Releases](https://github.com/johnnydddd/EasySmartInput/releases) 查看已發行的安裝包，或依[建置說明](#開發與建置)自行產生 DMG。

1. 先將系統輸入法切換為 ABC。
2. 開啟 DMG，雙擊「安裝 EasySmartInput」，按下安裝。
3. 前往「系統設定 → 鍵盤 → 文字輸入 → 編輯 → ＋」。
4. 在繁體中文輸入來源中加入 EasySmartInput。
5. 從選單列切換至 EasySmartInput 開始輸入。

如果首次安裝仍未出現輸入來源，請在儲存工作後登出 macOS 並重新登入。目前 DMG 為 ad hoc 簽署的開發版本，尚未完成 Developer ID 簽署與 Apple 公證。

更新時使用相同安裝器。在設定的「關於」可啟用自動檢查更新、手動檢查與前往 GitHub Release 下載。發現已發布的新版本時可顯示 macOS 更新通知（須允許通知）。個人詞庫及設定沿用原資料。移除時先從系統鍵盤設定移除輸入來源，再移除 `~/Library/Input Methods/EasySmartInput.app`。

## 使用方式

| 按鍵 | 行為 |
|---|---|
| 中／英（Caps Lock） | 切換中英混打／全英文 |
| ↑／↓ | 開啟或瀏覽候選字詞 |
| ←／→ | 在完整中文組字中移動選字位置，水平候選開啟時可導覽候選 |
| 1–9／滑鼠點擊 | 候選開啟時確認當前字詞 |
| Enter | 候選開啟時局部確認，候選關閉時確認整句 |
| Space | 第一聲注音；候選開啟時選字，完整組字時送出並加入半形空白 |
| Backspace | 刪除已完成的單個漢字，或未完成的一個注音鍵 |
| Esc | 關閉候選或片語提示，再按 Esc 可取消組字 |
| Tab | 確認完整代號對應的快捷片語 |
| Shift／Option | 輸出對應 QWERTY 鍵帽的符號 |

全英文模式直接輸出半形英文。若 macOS 先攔截 Caps Lock 切換系統輸入來源，可至系統鍵盤設定調整該選項。

### 設定

從選單列的 EasySmartInput 開啟設定，或在本機測試視窗中點擊設定。

| 分頁 | 可調整內容 |
|---|---|
| 一般與快捷鍵 | 模式切換、提示時間、自訂快捷鍵 |
| 候選字 | 字體大小、每頁候選數、垂直或水平排列、管理置頂候選 |
| 智慧選字 | AI 開關、下載狀態、模型移除 |
| 標點符號 | 半形及中文全形 |
| 快捷片語 | 新增、編輯與移除代號 |
| 英文詞庫 | 新增與管理個人英文識別詞 |
| 備份與還原 | 匯出及匯入 JSON 個人資料 |
| 關於 | 版本及組建資訊 |

快捷片語需完整輸入代號，再按 Tab 或點擊確認插入。代號可含英文字母、數字、底線及連字號，內容可為網址、多行程式碼或一般文字。

<details>
<summary>進階標點符號與快捷鍵</summary>

預設 Shift 輸出上排鍵帽、Option 輸出下排鍵帽、Option＋Shift 輸出上排鍵帽。混打時可在設定中使用全形中文標點，例如 Option＋句點輸出「。」，Option＋方括號輸出「「」」，Shift＋方括號輸出「『』」。

全英文模式與數字固定使用半形。無修飾鍵的注音標點鍵仍用於注音組字。

可自訂四種快捷鍵：切換中英模式、切換標點全半形、開啟設定、開關快捷片語提示。支援 Control＋Option 或 Command＋Option 搭配 QWERTY 英數、符號鍵，可再加 Shift。快捷鍵僅在 EasySmartInput 啟用且收到事件時生效。

</details>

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
    E --> F[EdgeJev / Laya INT8]
    F --> C
    C --> G[AppKit 候選與 AI 提示]
    B --> H[SwiftUI 設定]
```

| 技術 | 職責 |
|---|---|
| Rust / libchewing | 注音解析、中英混合辨識、候選排序 |
| Swift / InputMethodKit | 原生 macOS 輸入法整合 |
| SwiftUI / AppKit | 設定與候選、AI 提示視窗 |
| Rust ort / Laya Multilingual | 依 EdgeJev choice 格式進行本機語意決策 |
| ONNX Runtime | CPU INT8 推論 |
| SQLite | 個人詞庫及設定 |

### 從原始碼建置

需求：Apple Silicon、Xcode Command Line Tools、Swift 6.2、Rust 1.92 以上。uv 僅供開發者選擇性匯出模型使用。

```sh
git clone https://github.com/johnnydddd/EasySmartInput.git
cd EasySmartInput
./scripts/build-app.sh
```

建置後可開啟 `dist/EasySmartInput Preview.app` 在本機試用，或執行：

```sh
./scripts/build-dmg.sh
```

DMG 位於 `dist/dmg/`，映像內含單一圖形化安裝 App，檔案旁附有 SHA-256 檢查碼。初次建置會下載並核驗固定版本的詞庫與推論相依。若只需基礎輸入法版本，可透過 `EASYSMARTINPUT_BUILD_AI=0 ./scripts/build-dmg.sh` 略過 AI runtime 建置。

### 版本管理

[version.json](version.json) 是 App 及組建號的建置來源。建置流程自動同步至 App、安裝器和 DMG 檔名，輸入法會讀取 GitHub 上的版本檔及實際已發布的 Release 以判斷是否有更新。

```json
{
  "version": "0.4.13",
  "build": 40
}
```

### 測試

```sh
cargo test --workspace --locked
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
./scripts/test-swift.sh
./scripts/test-installer.sh
cargo test -p easysmartinput-core --release --test latency -- --ignored --nocapture
```

v0.4.12 已通過 97 項 Rust 測試、49 項 Swift contract checks 和 19 項安裝器測試；v0.4.6 的 3 項 Release 效能基準測試亦已通過。

## 參與開發

歡迎在 [GitHub Issues](https://github.com/johnnydddd/EasySmartInput/issues) 提供使用情境、問題重現步驟、建議詞彙及效能回報。

程式碼主要分布於 `crates/easysmartinput-core/`、`crates/easysmartinput-ffi/`、`macos/Sources/` 和 `scripts/`。

## 授權

EasySmartInput 自行開發的程式碼採用 [MIT License](LICENSE)。

第三方元件保留各自授權。libchewing 與 libchewing-data 為 LGPL-2.1-or-later，EdgeJev、Laya Multilingual 與 OpenCC 為 Apache-2.0。詳見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
