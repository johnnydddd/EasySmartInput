# Windows TSF 原型

M4 提供 Windows 11 x64 桌面程式的 MSI 測試包，包含繁體中文輸入法、候選窗、設定程式與 21 組詞庫。

## 安裝與實機驗收

在 Windows 11 x64 測試機安裝繁體中文（台灣）與 Visual C++ x64 執行階段。若曾用 M2 ZIP 試裝，先從原目錄用系統管理員身分執行 `./register.ps1 -Remove`。

1. 從成功的 GitHub Actions 工作下載 MSI 並核對 SHA-256。以系統管理員權限安裝。Windows 預覽包目前沒有發行簽章。
2. 到「設定 → 時間與語言 → 語言與地區 → 中文（繁體，台灣）→ 語言選項 → 新增鍵盤」，加入 EasySmartInput，再用 Win＋Space 切換。需要時登出再登入。
3. 在記事本輸入 `su3cl3`，確認「你好」只送出一次。選取既有文字後輸入再按 Esc，確認原文恢復。
4. 在 Edge 的一般欄位、密碼欄、VS Code、Word 與 Windows Terminal 檢查組字、候選和焦點切換。另用不同縮放的兩台螢幕檢查候選窗。這些桌面結果待實機驗收。

可從 Windows「已安裝的應用程式」解除安裝。升級後，重新開啟先前正在使用輸入法的程式以載入新版。如果安裝程式提示重新啟動，請儲存工作後依提示處理。個人資料存在 %LOCALAPPDATA%\EasySmartInput，可在設定程式內備份。

## 選字與設定

- 未確認文字按左鍵會選取最後一個字，繼續按方向鍵可移動。按 ↑ 或 ↓ 從第一頁開啟候選。
- 候選開啟後可使用 1–9 選擇目前欄、Page Up／Down 換頁，或按右鍵展開四欄。滑鼠可點候選詞或星號。
- 開啟開始選單的「EasySmartInput 設定」，可調整詞庫、標點、每欄候選數、快捷片語與個人中文詞庫，或移除置頂。偏好與置頂從下一次組字同步到其他程序。
- 匯出會寫入新的 JSON 檔案，還原前會確認是否取代目前的偏好和個人資料。沿用 macOS 的備份格式。備份會保留 macOS 的快捷鍵設定，Windows 原型使用本頁列出的按鍵。

## 本機智慧選字與標點

Windows 設定中的「啟用本機 AI」預設關閉。安裝 MSI 後，從相同提交的 CI 取得 `EasySmartInput-CKIP-ONNX-INT8` 內的模型 ZIP 和 SHA-256。使用一般使用者的 PowerShell 執行安裝目錄中 `resources/ai` 下的腳本，並將 SHA-256 檔內的 64 位十六進位字串傳給腳本。

~~~powershell
& 'C:\Program Files\EasySmartInput\0.5.24\resources\ai\install-ai-model.ps1' -Archive 'C:\Downloads\EasySmartInput-CKIP-ONNX-INT8.zip' -Sha256 '<模型校驗值>'
~~~

開啟「EasySmartInput 設定」，勾選「啟用本機 AI」並儲存。若要使用 AI 標點，標點選擇「智慧」。模型在停頓時背景處理，按 Enter 不等待推論。只有符合輸入引擎信心門檻的結果才會生效。模型未準備好時仍可輸入並使用原有規則，失焦、選字或取消後會丟棄過期結果。

預設使用 CPU。支援 DirectX 12 的測試機可加上 `-DirectML` 安裝模型，啟用失敗時工作程序會嘗試 CPU。Windows Server CI 會回報實際使用的供應器，GPU 效能和耗電需在 Windows 11 實機量測。關閉 AI 或長時間閒置後，工作程序會卸載。

模型以專案既有的 CKIP BERT checkpoint 與標點訓練語料產生。ZIP 內含模型來源與授權，未放入 MSI。需要自行重建模型時，可先執行 `scripts/ai/prepare-coreml-checkpoint.py`，再執行 `scripts/ai/build-onnx-model.py`。CI 流程列出 Python 與依賴版本，並測試 CPU、DirectML 啟用嘗試與原生 TSF 組字。

## Windows x64 建置驗證

在已安裝 Visual Studio 2022 C++ 工具、Windows SDK、Rust、Python 3 和 PowerShell 7.3 以上的 x64 開發者終端機，從儲存庫根目錄執行下列命令。先將同一提交的 GitHub Actions 產物 chewing-dictionaries 解壓到 resources/dictionaries/generated。

~~~powershell
pwsh -NoProfile -File scripts/windows/build.ps1
~~~

腳本會編譯兩個 TSF 測試程式、執行 Rust 工作區測試，接著將 C++ 測試程式連結至 Rust 靜態庫。在暫存目錄以中文及含空格的路徑驗證缺檔處理、注音、混打、偏好持久化與第 21 組詞庫。Rust 回傳的混打文字為「使用API」，平台層再套用中英間距。

## MSI 建置與驗證

完成 Windows x64 建置後，以 PowerShell 執行 `./scripts/windows/package.ps1`。腳本用固定版本 WiX 製作版本化 MSI，輸出至 target/windows-msi。若本機有發行憑證，傳入 `-SigningThumbprint` 並提供 Windows SDK 的 signtool.exe，腳本會簽署及驗證安裝包與執行檔。

CI 用同一套程式組裝基準版及故障注入包。測試安裝、注入失敗後復原、舊 DLL 仍載入時升級、拒絕降版、移除登錄及保留個人資料。測試宿主也記錄第一鍵延遲、暖機後按鍵 p50／p95 和程序工作集。實機的畫面更新、長時間使用及五種應用程式的資源占用需另外量測。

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
