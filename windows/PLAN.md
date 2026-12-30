# EasySmartInput Windows 支援實作計畫

**目標**　在 Windows 11 x64 的繁體中文桌面環境，透過 Win＋Space 切換輸入法，完成注音、中英混打、句中改字及跨程式置頂。先交付可在記事本試打的原型，再決定公開測試日期。

**架構**　以 C++、Windows SDK、MSVC 和 CMake 建置 TSF 文字服務 DLL，連結現有 Rust easysmartinput-ffi 靜態庫。每個輸入上下文獨立建立引擎，沿用現有事件、回應與 UTF-16 選取範圍。第一版先驗證一般權限的 x64 桌面程式。32 位元應用程式、ARM64、受限容器與 Windows AI 分別安排後續驗證。

## 目前進度與交付順序

以 macOS v0.5.22 為行為基準。共用 Rust 與詞庫，平台差異集中在按鍵轉換、組字、視窗及安裝。每階段以可重現的測試結果決定是否繼續。

| 里程碑 | 可交付成果 | 驗收條件 |
|---|---|---|
| M0 原生驗證 | Windows x64 測試程式與 CI 記錄 | MSVC 通過回呼測試，Rust 靜態庫成功連結並讀取字典 |
| M1 試打 | 可註冊、可移除的 TSF DLL | 記事本與 Edge 可連續混打，切換焦點無重複送字 |
| M2 日常輸入 | 候選窗、設定、備份及跨程式同步 | 同一套按鍵案例在兩平台得到一致文字，兩個程序可讀回置頂 |
| M3 封閉測試 | 可升級與解除安裝的 x64 MSI | 通過相容性矩陣、升級回復及 macOS 回歸測試 |

### M0 優先處理 TSF 風險

[Windows x64 驗證記錄](https://github.com/johnnydddd/EasySmartInput/actions/runs/52563918429) 使用 Rust 1.99.1 與 SDK 10.0.26100.0，通過 149 項 Rust 測試及 C++ 介面測試。

- [x] 已在本機建立 windows/tsf/InputGate.h、KeyEditSession.h 和 windows/tests/InputGateTests.cpp。可攜部分通過 macOS Clang 的 ASan 與 UBSan 測試。
- [x] 在 Windows 執行現有 .github/workflows/windows-tsf.yml，確認 _WIN32 分支、Windows SDK 和 WRL 實際編譯及執行。保存編譯器版本、SDK 版本與測試結果。
- [x] 在 windows/tests/EditSessionTests.cpp 模擬請求失敗、唯讀、同步鎖拒絕、重入及失焦。分別驗證 RequestEditSession 的回傳值與工作階段結果。未取得鎖時引擎呼叫次數為零。已寫入的按鍵不得再交給宿主。
- [ ] 將 InputGate 接入實際焦點與欄位偵測。以測試密碼框及一般輸入框反覆切換，確認密碼不進入候選、SQLite、AI 或診斷紀錄。遇到無法辨識的欄位先放行，記錄受影響的應用程式及版本。
- [ ] 第一版僅允許同步寫入。在仍有組字時測試拒鎖後下一鍵、焦點移轉與取消。若有漏字或舊字殘留，先阻擋該宿主進入支援清單，再評估單一有序佇列與失焦取消機制。

## 第一階段　可試打原型

### 1. 先驗證 Windows 引擎與詞庫

- [x] 擴充 .github/workflows/windows-tsf.yml，將觸發路徑涵蓋 crates、詞庫、Cargo 設定及建置腳本。新增 scripts/windows/build.ps1，取得下列字典後在乾淨的 Windows runner 跑 cargo test --workspace --locked。
- [x] 依 scripts/prepare-dictionaries.sh 的來源版本和校驗碼準備酷音資料。先在既有建置環境產出字典並傳給 Windows 工作，驗證跨平台讀取。由 Windows Cargo 建置 domains.bin，連同 domains.json、英文詞庫、字典及授權文件一併打包。
- [x] 以 cargo build --release --locked -p easysmartinput-ffi --target x86_64-pc-windows-msvc 產出靜態庫。新增 windows/tests/EngineSmoke.cpp，直接呼叫既有 C ABI，驗證中文及含空格路徑、事件解碼、錯誤回傳和緩衝區釋放。
- [x] 驗收 su3cl3 → 你好、混打使用 API、開啟第 21 組後無糖去冰可排第一。確認缺少詞庫時能正常結束測試程式並回報錯誤。提交建置與測試。

### 2. 讓記事本接受組字

- [ ] 建立 windows/CMakeLists.txt、windows/tsf/Server.cpp、TextService.cpp，接入現有 KeyEditSession.h 與測試用註冊及解除註冊腳本。在可還原的 Windows VM 驗證 COM 類別、繁體中文語言設定檔、鍵盤類別與 Win＋Space 清單。
- [ ] 以 ITfTextInputProcessorEx 管理啟用與停用，ITfKeyEventSink 接收按鍵。OnTestKeyDown 僅判斷是否接手，OnKeyDown 才送事件。測試單次按鍵只進引擎一次，Ctrl＋C、Alt＋Tab 能正常使用。
- [ ] 在 ITfEditSession 內更新 composition。回寫前核對上下文與 InputGate::Edit::current()。焦點移轉、外部結束組字、停用時釋放訂閱與引擎。禁止例外跨越 COM 邊界。
- [ ] 在記事本驗證 Enter 只送出一次、Esc 取消、切換兩個視窗不串字、密碼欄位停用學習與候選。測試空白、長按、注音第一聲及 Shift 標點。提交原型。

**繼續條件**　先通過記事本輸入與安全卸載，再投入完整 UI。若 DLL 載入或卸載會卡住宿主，先量測字典初始化與 SQLite 執行緒生命週期，評估改由每使用者背景程序管理引擎。

## 第二階段　可日常使用的測試版

### 3. 候選窗與句中編輯

M2 實作位於 windows/ui、windows/tsf 和 windows/settings。CI 使用原生 TSF 文件並模擬宿主接管候選。Windows 11 桌面的 Win＋Space、候選外觀和跨螢幕縮放需留在實機驗收清單。

- [ ] 建立 windows/ui/CandidateWindow.cpp 和 windows/tests/Editing.cpp。對照 macos/Sources/EasySmartInputBridge/SessionCoordinator.swift 的鍵盤路由、英文空格與選取位置換算，抽出跨平台測試資料。
- [ ] 實作不搶焦點的候選窗，依文字範圍定位，處理無座標、跨螢幕與縮放。支援上下鍵、數字鍵、四欄展開、滑鼠選字及置頂。宿主要求自行繪製時提供 TSF 候選 UI 元素。
- [ ] 驗收「應該是最後一個字」第一次按左鍵標示「字」，上下鍵均從第一頁開窗。Backspace 刪除標示左側的字。按星號只置頂，重開程式、換句子仍顯示。提交候選窗。

### 4. 個人資料與設定

- [ ] 新增 windows/settings 和 windows/tests/ProfileSync.cpp。個人資料放在 %LOCALAPPDATA% 下的 EasySmartInput 目錄，安裝資源由 DLL 位置解析。設定程式透過既有引擎事件操作 21 組詞庫、片語、偏好及 JSON 備份。
- [ ] 先以兩個獨立程序重現快取同步問題。在 crates/easysmartinput-core/src/store.rs 評估 SQLite data_version，於新組字前偵測外部提交，避免每鍵讀取資料庫。驗證並行寫入、暫時鎖定、還原失敗與重啟。
- [ ] 用測試帳號完成 macOS 匯出 → Windows 匯入 → 再匯出比對。平台專屬快捷鍵與模型路徑分開處理。確認資料庫不可用時仍可基本輸入，置頂失敗明確提示。提交設定與資料同步。

## 第三階段　安裝、升級與發行

- [ ] 新增 windows/installer 和 scripts/windows/package.ps1。使用 WiX 建立 MSI，採版本化目錄，登錄 TSF 並提供失敗回復。測試 DLL 被宿主占用時的更新，必要時提示重開相關程式或重新登入。
- [ ] 在乾淨 VM 測試首次安裝、升級、失敗回復、解除安裝及保留個人資料。分別記錄 OS、宿主版本與架構。測試記事本、Edge、VS Code、Word 和 Windows Terminal 的組字、候選位置及焦點切換。
- [ ] 量測冷啟動、按鍵延遲 p50／p95、五個宿主的記憶體和長時間輸入穩定性。暫定暖機後引擎處理 p95 低於 10 ms，另記錄實際畫面更新延遲。遇到宿主崩潰、重複送字或資料遺失即暫停發行。
- [ ] 更新 README 平台支援表及下載說明，核對簽章、SHA-256、授權與版本。確認 macOS 更新器能從同一個 Release 正確挑選 DMG，再發布 Windows 測試版。

## M3 相容性矩陣

每次以同一版 MSI 測試，記錄 Windows 組建、應用程式版本、位元架構、縮放比例、實際結果及重現步驟。診斷紀錄僅含事件類型、錯誤碼與耗時。

| 場景 | 必測項目 |
|---|---|
| 記事本 | 長按、第一聲、混打、選取文字後取消、連續切換輸入法 |
| Edge | 一般表單、網頁編輯器、密碼欄、切換分頁 |
| VS Code | 編輯區與整合終端機切換、快捷鍵、中文路徑 |
| Word | 文件切換、撤銷、格式及選取範圍 |
| Windows Terminal | 快捷鍵、快速連打、組字中切換分頁 |
| 雙螢幕 | 100% 與 150% 縮放、負座標、游標位置暫時不可用 |
| 安裝維護 | 舊 DLL 仍在執行時升級、重開程式、回復、移除後重新登入 |

任一場景發生宿主崩潰、跨文件寫入、密碼遭記錄或使用者資料損失，暫停發布。完成修正後重跑相關案例及共用引擎回歸測試。

## 後續工作與估時

以一位全職工程師、有 Windows 測試機與 SDK 為前提，原型估 1–2 週，候選窗與資料同步 2–3 週，安裝及相容性驗證 1–2 週。原型完成後依實測修正，簽章申請與外部測試等待時間另計。

- 32 位元宿主另建 x86 DLL 並測試註冊及共用資料，ARM64 另建原生版本並驗證模擬環境。
- Windows AI 先查核可用模型來源及授權，再以 ONNX Runtime CPU 建立基準，評估 DirectML。共用排序與智慧標點測例，量測準確率、耗電及延遲。基本輸入可獨立使用。
- Windows 10、遠端桌面及受限容器的支援依實機測試結果公布。

## Microsoft 技術依據

- [Windows 輸入法整合](https://learn.microsoft.com/en-us/windows/apps/develop/input/input-method-editors)
- [TSF 文字服務](https://learn.microsoft.com/en-us/windows/win32/tsf/text-services)
- [64 位元與跨架構注意事項](https://learn.microsoft.com/en-us/windows/win32/tsf/64-bit-platform-considerations)
