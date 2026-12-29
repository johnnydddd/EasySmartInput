# Windows TSF 原型

目前提供按鍵判斷與同步編輯介面。完整文字服務 DLL、COM 註冊及安裝器仍待實作。

[開發計畫與驗收條件](PLAN.md)

## Windows x64 建置驗證

在已安裝 Visual Studio 2022 C++ 工具、Windows SDK、Rust、Python 3 和 PowerShell 7.3 以上的 x64 開發者終端機，從儲存庫根目錄執行下列命令。先將同一提交的 GitHub Actions 產物 chewing-dictionaries 解壓到 resources/dictionaries/generated。

~~~powershell
pwsh -NoProfile -File scripts/windows/build.ps1
~~~

腳本會編譯兩個 TSF 測試程式、執行 Rust 工作區測試，接著將 C++ 測試程式連結至 Rust 靜態庫。在暫存目錄以中文及含空格的路徑驗證缺檔處理、注音、混打、偏好持久化與第 21 組詞庫。Rust 回傳的混打文字為「使用API」，平台層再套用中英間距。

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
