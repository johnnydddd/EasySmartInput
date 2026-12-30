# Windows TSF 原型

M2 針對 Windows 11 x64 桌面程式提供繁體中文 TSF 文字服務、注音、中英混打、候選窗與設定程式。

## 隔離環境試裝

使用可還原的 Windows 測試機，先安裝繁體中文（台灣）語言及 Visual C++ x64 執行階段。將成功工作產生的 EasySmartInput-Windows-x64-M2 解壓至受管理員保護的固定目錄，例如 Program Files 下的 EasySmartInput。保留 DLL 旁的 resources 目錄。此開發版登錄系統層級 COM 類別。

在該目錄以系統管理員身分開啟 64 位元 PowerShell，執行 `./register.ps1`。在「設定 → 時間與語言 → 語言與地區 → 中文（繁體，台灣）→ 語言選項 → 新增鍵盤」確認 EasySmartInput，使用 Win＋Space 切換。若清單尚未更新，先登出再登入。

1. 在記事本鍵入 `su3cl3`，確認「你好」只送出一次。選取既有文字後輸入再按 Esc，確認原文恢復。
2. 在 Edge 的一般輸入欄依次鍵入 `g3m/4`、Shift＋A、Shift＋P、Shift＋I，確認「使用 API」。切到第二個輸入框後檢查沒有殘留組字。
3. 使用空白測試密碼欄，確認按鍵交由宿主處理。測試 Ctrl＋C、Alt＋Tab、長按、第一聲及 Shift 標點。
4. 移除時先切換至其他鍵盤、關閉使用中的應用程式，從原目錄執行 `./register.ps1 -Remove`。重新登入確認已移除後即可刪除程式目錄。個人資料位於 %LOCALAPPDATA%\EasySmartInput。

[開發計畫與驗收條件](PLAN.md)

## 選字與設定

- 未確認文字按左鍵會選取最後一個字，繼續按方向鍵可移動。按 ↑ 或 ↓ 從第一頁開啟候選。
- 候選開啟後可使用 1–9 選擇目前欄、Page Up／Down 換頁，或按右鍵展開四欄。滑鼠可點候選詞或星號。
- 開啟同目錄的 EasySmartInputSettings.exe，可調整詞庫、標點、每欄候選數、快捷片語與個人中文詞庫，或移除置頂。偏好與置頂從下一次組字同步到其他程序。
- 匯出會寫入新的 JSON 檔案，還原前會確認是否取代目前的偏好和個人資料。沿用 macOS 的備份格式。備份會保留 macOS 的快捷鍵設定，Windows 原型使用本頁列出的按鍵。

## Windows x64 建置驗證

在已安裝 Visual Studio 2022 C++ 工具、Windows SDK、Rust、Python 3 和 PowerShell 7.3 以上的 x64 開發者終端機，從儲存庫根目錄執行下列命令。先將同一提交的 GitHub Actions 產物 chewing-dictionaries 解壓到 resources/dictionaries/generated。

~~~powershell
pwsh -NoProfile -File scripts/windows/build.ps1
~~~

腳本會編譯兩個 TSF 測試程式、執行 Rust 工作區測試，接著將 C++ 測試程式連結至 Rust 靜態庫。在暫存目錄以中文及含空格的路徑驗證缺檔處理、注音、混打、偏好持久化與第 21 組詞庫。Rust 回傳的混打文字為「使用API」，平台層再套用中英間距。

## 測試範圍

CI 在乾淨的 Windows Server VM 註冊 DLL，透過 ServiceSmoke.exe --headless 建立記憶體文字儲存區，使用系統 ITfDocumentMgr、ITfContext、編輯鎖與組字物件。KeyboardHost 接收鍵盤訂閱，直接呼叫輸入法按鍵介面。執行後解除註冊。這個環境曾在切換前景設定檔時回傳 0x80004005，桌面切換仍列為獨立的驗收項目。

在已設定繁中鍵盤的 Windows 11 測試機，先註冊，再從原始碼建置目錄執行 `target/windows/Release/ServiceSmoke.exe`，預設經由系統 ActivateProfile 與 ITfKeystrokeMgr 測試。測試程式會使用目前帳號的本機詞庫，請使用獨立測試帳號。

## 接入文字服務

1. 每個 TSF 服務執行緒持有一個 InputGate。切換文件、停用、外部終止組字或輸入範圍改變時先呼叫 blur，收起候選並清理舊組字。在讀取鎖內對目前選取範圍呼叫 FieldAccess.h 的 inspectField，核對焦點後才呼叫 focus(field)。密碼、唯讀及無法辨識的欄位應略過引擎、學習和 AI。
2. OnTestKeyDown 只呼叫 test。OnKeyDown 再確認焦點與上下文，使用相同分類呼叫 KeyEditSession::dispatch。保留 Ctrl、Alt、Win、AltGr 和未知組合鍵給宿主。只有組字期間才接管普通編輯鍵。候選翻頁鍵限候選窗顯示時使用。
3. ApplyKey 只在取得寫入鎖後執行。使用當次 TfEditCookie，任何可能重入的呼叫後先檢查 edit.current()。失焦就停止回寫。寫入成功後立即回報已消耗，避免後續 UI 失敗導致重送。引擎已更新但宿主拒絕寫入時重設該次組字並清理候選。
4. dispatch 回傳供內部診斷。正常無法取得同步鎖或唯讀時，OnKeyDown 回傳 S_OK 並讓宿主處理未消耗的按鍵。避免把同一按鍵再次排入非同步編輯。若宿主頻繁拒絕同步鎖，須另行驗證序列化佇列。COM 邊界亦需攔截建立回呼時的例外。

## 驗收

- Windows x64 開發者命令提示字元執行下列命令，包含 Windows SDK 回呼測試。

~~~bat
cl /std:c++17 /EHsc /W4 /WX /utf-8 windows\tests\InputGateTests.cpp ole32.lib uuid.lib
InputGateTests.exe
~~~

- 實機接入後，在記事本、Edge、VS Code、Word 及 Windows Terminal 驗證長按、切換兩個輸入框、密碼欄、外部取消、唯讀及同步鎖失敗。確認沒有重複輸入、跨文件寫入或遺失按鍵。
- 發行前驗證高 DPI 跨螢幕候選定位、宿主自行繪製候選、SQLite 跨程序同步、DLL 卸載與版本更新。分開測試 x64、x86 與 ARM64 宿主。

參考 [OnTestKeyDown](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfkeyeventsink-ontestkeydown) 與 [RequestEditSession](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-requesteditsession)。
