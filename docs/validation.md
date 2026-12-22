# EasySmartInput 開發版驗證

初次驗證：2026-11-08；修正後複核：2026-11-09（Asia/Taipei）。

## 2026-12-21 中英混打與解析優化（0.3.6）

- 已完成的注音和大寫英文或完整已知英文可合併成可編輯的組字。已知英文後至少兩個明確注音聲調時，可提出混打候選，並保留原文候選。快捷片語及完整已知英文優先，保留全英文模式與人工確認。
- 依短距離已確認詞語提示同音詞，例如「伺服器」後的「部署」。手動置頂及既有個人選字頻率優先，僅使用本機工作階段的上下文。
- 重用未變動的注音按鍵，候選選取或解析錯誤後重建 editor。最近 16 組解析結果用於重複輸入與刪改，選字頻率及置頂仍會重新排序。候選排序權重每項只計算一次。
- 原 0.3.5 的 3,800 鍵中文回放逐鍵組字與候選順序一致。新增混打、原文選擇、上下文與置頂、片語優先及增量解析對照測試。65 項 Rust 測試通過，Clippy 與格式檢查通過。
- Release benchmark p95 短句 0.055 ms、長句 0.502 ms（前版分別 0.061、0.641 ms）。含重複詞測試，快取可生效；未量測實際 IMK 跨 App 端到端時間。
- DMG 版本 0.3.6／build 11，映像與 SHA-256 驗證通過。

## 2026-11-16 輸入來源辨識修正（0.3.3）

- 使用者實際安裝及重啟後仍找不到輸入法。已確認原 0.3.2 的安裝位置、簽章、arm64 執行檔與無 quarantine 屬性均正常，但 TIS 的 318 個已安裝來源沒有 EasySmartInput。重新註冊雖回傳 noErr，仍無來源；單獨補 CFBundleSignature 也無效。
- 實際逐項驗證確認 bundle identifier 格式為根因：原 `dev.easysmartinput.inputmethod` 改為包含內部 `.inputmethod.` 名稱段的 `dev.easysmartinput.inputmethod.EasySmartInput`，同步 Mixed 模式 ID 後，系統即列出 parent 與 zh-Hant 模式。完整修正版再將 IMK server 改為讀取自身 bundle 的 ID／connection，避免程式仍引用舊名稱；connection 採同一 bundle namespace。沒有保留無效的 CFBundleSignature 實驗變更。
- 新增模式名稱的 en／zh-Hant InfoPlist.strings，系統查詢的名稱為 EasySmartInput。PayloadMetadata 會拒絕舊版不可辨識的 ID、錯誤的連線及不完整的模式資訊。圖形安裝程式在主執行緒註冊並確認實際模式存在，noErr 加空清單不視為成功；未辨識時顯示檔案已安裝但輸入來源待載入的警告。
- 19 項安裝／登錄檢查全部通過，包括舊識別碼拒絕、連線一致性、noErr／空清單、預期模式、錯誤模式及錯誤狀態／舊快取。先觀察 RED（7/19 通過），再修正至完整 GREEN（19/19）；另有 17/17 無實際 payload 的單元檢查。既有 42 項 Swift 檢查與 CLI 安裝備份 sandbox 檢查通過。Rust 引擎未變更，本次沒有重跑 Rust 套件。
- 在使用者已提出安裝故障修復的範圍內，保留原 App 與診斷版本備份，並以經驗證的 0.3.3／build 8 App 交易式更新實際使用者安裝。未讀取或修改 QuickInput 個人資料庫，也未呼叫 TISSelectInputSource／TISEnableInputSource。系統沿用原有 mode default state 將模式標為 enabled；最後快照確認 EasySmartInput 並未被選為目前來源。
- 修復後及 DMG 驗證後重新以獨立程序查詢，皆能列出名稱 EasySmartInput、語言 zh-Hant 的 Mixed 模式，共 320 個已安裝來源。這是系統 API 驗證，沒有宣稱已目視確認鍵盤設定畫面或完成跨 App 打字驗收；本回合無可用電腦操作工具，未改用其他 UI 自動化方式。
- `EasySmartInput-0.3.3-arm64-dev.dmg` 為 4,676,361 bytes，SHA-256：`aedf3171b5e161eb57a6fdd669f8daaba5f509b4880bc37cf9cc5864c5edd8ad`。映像、唯讀掛載、安裝程式／內嵌 App／實際安裝 App 簽章、版本、在地化資源、安裝說明一致性及已安裝與 DMG 執行檔／Info.plist 一致均通過，測試映像已卸載。目前仍為 ad hoc 開發簽署。
- 現場輸入來源查詢、備份位置、RED／GREEN 日誌與報告位於 `artifacts/easysmartinput-registration-fix-0.3.3/`。輸入法識別碼格式亦與 [第三方輸入法作者的安裝檢查](https://github.com/scholay/rimes/blob/main/build_install.sh) 及 [實作經驗紀錄](https://github.com/ptrinh/viettelex/blob/main/docs/MACOS_IME_NOTES.md) 一致；上述因果判定以本機實測為準。

## 2026-11-16 圖形化安裝（0.3.2）

- 新增獨立 SwiftUI／AppKit 安裝程式，內嵌完整輸入法 App，安裝至目前帳號的 `~/Library/Input Methods/EasySmartInput.app`。提供版本、目的地、進度、錯誤、舊版備份位置與鍵盤設定引導；不切換輸入來源、不強制結束輸入法、不登出，也不修改個人詞庫。
- 安裝核心先驗證來源，再於目的資料夾暫存複製並驗證；之後以唯一名稱備份舊版、換入新版並再次驗證。失敗時保留或還原舊版；若還原也失敗，提供保留檔案位置。以 advisory lock 防止同一目的地同時安裝，拒絕同名非資料夾／符號連結及來源目的地重疊。
- 13 項 InstallerChecks 先在 not-implemented 核心得到 0/13 的 RED，再實作至 13/13 GREEN，涵蓋中文及空白路徑、首次安裝、備份、個人資料保留、缺少／錯誤 bundle、複製失敗、暫存及換入後驗證失敗、符號連結、重疊路徑、並行安裝、實際簽署 App 的安裝及竄改拒絕。所有寫入皆使用暫存資料夾。
- 最終 13 項安裝檢查以 dist App 及唯讀 DMG 內嵌 App 各執行一次，全部通過。既有 42 項 Swift 檢查、59 項 Rust 測試與 CLI 安裝備份 sandbox 檢查通過；shell 語法、plist、README 連結／版本及 git diff 檢查通過。
- 版本 0.3.2／build 7。安裝程式的版本直接取自內嵌輸入法。`EasySmartInput-0.3.2-arm64-dev.dmg` 為 4,664,611 bytes，SHA-256：`48c4e3a0316b9aee1ce6288bd187d455bc6b76593349007cd30d08184026808e`。映像檢查、唯讀掛載、外層／內嵌簽章、arm64 架構、僅系統 framework／library、安裝說明來源一致及內嵌 App 與已簽署 dist binary 一致均通過。驗證後已卸載。
- CUA 成功開啟、讀取並截取實際安裝視窗。AX 按鈕、Esc、原生關閉及座標備援都回傳未改變的視窗，故未宣稱完成按鈕安裝、取消／關閉／退出或自動開啟設定的操作驗收。沒有透過其他技術繞過 UI 操作限制，也未將 App 安裝到使用者真正的 Input Methods。
- 獨立 reviewer 無 Critical／Important 發現，另重跑 13/13 安裝檢查。延後的小項目：並行測試未驗證第一個安裝工作的完成 timeout 與記錄的錯誤，因此第一個工作後續失敗仍可能讓該測試通過；這是測試覆蓋限制，沒有發現對應產品缺陷。
- 實際原生截圖、JSON 驗證報告及日誌位於 `artifacts/easysmartinput-installer-0.3.2/`。目前仍為 ad hoc 開發簽署，尚無 Developer ID／Apple 公證；圖形操作、Gatekeeper、首次輸入來源啟用及跨 App IMK 行為仍待實機驗收。

## 2026-11-10 關於頁（0.3.1）

- 設定側欄新增「關於」，內容包含軟體圖示、簡介、版本與組建編號。版本讀取目前 bundle 的 CFBundleShortVersionString／CFBundleVersion，不在 UI 寫死數字；缺少資料時顯示「未提供」。
- 版本 0.3.1／build 6。App 編譯、plist lint、shell 語法與 diff 檢查通過。此為可逆的顯示頁新增，未修改引擎或資料模型，未新增鏡像測試或重跑前次的 59 Rust／42 Swift 檢查。
- 以相同 AboutView 程式碼讀取實際 App bundle，產生原生視窗預覽並目視確認 0.3.1、組建 6、圖示與文字均完整。預覽在主要專案 artifacts/easysmartinput-about-0.3.1/about.png，為頁面內容渲染，並非桌面截圖。
- DMG EasySmartInput-0.3.1-arm64-dev.dmg（4,505,868 bytes）映像驗證、SHA-256、唯讀掛載、版本／身分／圖示、AboutView 編譯產物、與已簽章建置 App 執行檔一致，以及 App／Preview 簽章檢查通過；驗證後卸載。
- 驗證時未以最佳化後 binary 是否保留完整 key 字串判定版本 API，也未將已簽章 App 與簽章前的 SwiftPM binary 直接比較；最終使用 bundle metadata、原生渲染及已簽章建置產物核對。

## 2026-11-10 個人化與備份（0.3.0）

本次完成模式提示、IME 啟用期間的自訂快捷鍵、候選字個人化與置頂、JSON 備份與還原。使用者後續取消「選取文字建立片語」，沒有加入 AX、剪貼簿讀取或全域鍵盤監聽。版本 0.3.0／build 5，產品身分、圖示及既有資料路徑保留。

- Rust workspace：59 項通過（新增 12 項），fmt／clippy clean。涵蓋舊設定遷移、範圍／快捷鍵驗證、置頂不提交、水平／分頁導覽、各區段備份 round trip、未知格式／重複資料／16 MiB 上限、SQLite 還原失敗不部分覆蓋、記憶體 fallback 及活動 token 快照。
- Swift contract checks：42 項通過（原 33＋新增 9）。驗證舊 Codable 預設、實際 NSEvent 組合、repeat／inactive／原生快捷鍵、錄製已存在組合不觸發動作、有效模式通知、絕對分頁索引、實際 JSON 檔案匯出／匯入及置頂模型。
- 獨立最終審查發現一個活動 token 頻率快照問題，以及一個極大頻率值邊界。兩者各由新測試重現 RED，再於同一修正回合 GREEN；後者雖原標為 Minor，但合法備份會讓正常選字後無法再次匯出，因此按有效輸入的可還原性列入修正。沒有延後的小項目。
- 選字頻率改用 Arc 快照；還原不改變已開始的 token，下一 token 才採用新排序。學習頻率飽和於 i64::MAX，與資料庫及備份格式一致。整套 Rust／Swift 檢查於修正後重跑通過。
- Release 熱路徑 7600 samples：p95 **0.451 ms**、max **1.266 ms**，低於 10 ms 目標。資料集為既有暖機 trace、預設空白片語／置頂設定；不等同真實 IMK／SwiftUI 的端到端延遲。
- App 編譯沒有新增警告；安裝備份、shell 語法、plist lint 及 diff 檢查通過。
- `EasySmartInput-0.3.0-arm64-dev.dmg` **4,500,550 bytes**，映像驗證、SHA-256、唯讀掛載、arm64 執行檔、IMK 身分、圖示、目前安裝說明、僅系統 dylib 依賴與 App／Preview ad hoc 簽章均通過。驗證後已卸載映像。
- CUA 成功讀取 Preview 主視窗；點開設定後，SkyComputerUseService 再次發生 EXC_BREAKPOINT／native pipe closed，EasySmartInput 仍執行，沒有對應 App crash report。沒有更動測試設定資料。
- 改以隔離資料與實際 SwiftUI／AppKit 產生原生視窗渲染，目視檢查六頁設定、水平／垂直候選、星號／換頁按鈕與模式提示。NavigationSplitView 的材質無法完整 cache，故實際產品改用固定側欄按鈕後重新檢查，畫面完整。
- 渲染與說明位於主要專案 `artifacts/easysmartinput-personalization-0.3.0/`。這些不是桌面截圖，示例使用 20 pt／每頁 5 個／範例快捷鍵，正式預設為 15 pt／8 個／垂直／快捷鍵未設定。
- 真實 IMK 安裝啟用、跨 App、安全輸入、所有滑鼠操作、快捷鍵錄製與原生檔案面板、實體 Caps Lock、多螢幕行為仍待系統驗收；不以原生渲染或 contract checks 取代這些驗收。

## 2026-11-10 暖瓷朱紅圖示驗證

使用者選定「中／E」斜向構圖與配色 01。版本更新為 0.2.2／build 4，輸入邏輯、產品識別碼及資料路徑不變。

- 原生 Swift 繪圖來源產生 16／32／128／256／512 pt 的 1x／2x PNG，共 10 張，另有 1024 PNG、App PDF、18 pt 選單 PDF 及 18／36 px 選單 PNG。16／32 pt 版本放大字形。
- 檢查所有 iconset 檔案的實際像素尺寸與透明角落，1024 母版色彩資料為背景 #F4EFE6、朱紅中 #B3392F、墨灰 E #30343B。PDF media box 分別為 1024×1024 與 18×18 pt；選單 PNG 只有黑色與透明度。
- iconutil 封裝與反向匯出 iconset 通過；母版、小尺寸 App 圖示及選單圖示淺／深色合成預覽已目視檢查。深色預覽為手動 template 著色模擬，並非實際系統選單截圖。
- App／Preview 均設定 CFBundleIconFile=EasySmartInput.icns。輸入法及 mixed mode 設定 TISIconIsTemplate=true，保留 EasySmartInput.pdf 選單資源。此 template key 已對照本機 Apple 系統輸入法 bundle 的用法；實際系統呈現仍待安裝驗收。
- DMG `EasySmartInput-0.2.2-arm64-dev.dmg`（4,215,292 bytes）映像驗證、SHA-256、唯讀掛載通過。DMG 中的 App 與 Preview 圖示均與交付 ICNS 逐位元組一致，圖示資源、版本與既有產品身分符合設定，兩者 ad hoc 簽章通過；驗證後已卸載映像。
- `./scripts/test-install.sh`、shell 語法、plist lint 及 `git diff --check` 通過。沒有輸入邏輯變更，因此本次以圖示產物與打包驗證為主，未重跑前次已通過的 33 項 Swift 引擎檢查。
- 圖示交付資料夾：主要專案 `artifacts/icon-design/easysmartinput-warm-porcelain-v1/`，含可重現繪圖來源與所有輸出。
- 獨立程式碼審查未發現可操作問題；另確認輸出來源一致、App／Preview 內 ICNS 相同、PDF 差異僅生成時間／文件 ID，且預覽沒有裁切。
- 本次未安裝、註冊或啟用系統輸入來源，未宣稱已驗收 Finder 快取更新或實際輸入法選單列顯示。

## 2026-11-10 更名驗證

產品由 QuickInput 更名為 EasySmartInput，版本 0.2.1／build 3。以下舊驗證紀錄保留當時名稱與產物資訊。

- 更新 App／Preview 名稱、視窗與選單文案、輔助使用標籤、SPM executable product、bundle／input-source IDs、IMK connection 與 Objective-C controller 名稱。
- `./scripts/test-swift.sh`：33 項檢查通過。shell 語法、Info.plist lint 及 `git diff --check` 通過。
- `./scripts/build-dmg.sh`：產生主要專案 `dist/dmg/EasySmartInput-0.2.1-arm64-dev.dmg`（4,168,671 bytes）；映像核對碼與 SHA-256 通過。
- 實際唯讀掛載 DMG，確認僅含 EasySmartInput.app、安裝說明及第三方說明。App 執行檔、版本、IMK connection／controller、input-mode IDs、PDF 資源及 ad hoc 簽章均一致；已卸載驗證映像。
- 初次驗證腳本使用 `nm -gU`，未列出 release binary 中的 local Objective-C class symbol。確認完整 `nm` 及 `otool -ov` 均含 EasySmartInputController 後，修正驗證方式並通過，未修改產品程式來配合檢查。
- Preview bundle 身分、執行檔、移除輸入法註冊 metadata、LSUIElement=false 及簽章檢查通過。
- `./scripts/test-install.sh`：臨時目錄安裝、保留舊版備份、乾淨覆寫通過；另確認舊環境變數 QUICKINPUT_INSTALL_DIR 仍可使用，且不變動同目錄中無關的 QuickInput.app。
- 正式資料仍使用 `~/Library/Application Support/QuickInput/user.sqlite3`；Preview 仍使用原有臨時 QuickInputPreview 目錄。不搬移或刪除既有資料庫，設定與輸入控制器繼續讀取同一路徑。
- 獨立程式碼審查未發現可操作問題。實際 macOS IMK 註冊、新輸入來源啟用及跨 App 行為未在本次測試；不因打包成功宣稱已完成該驗收。

## 環境

- Apple Silicon arm64、macOS 26.2。
- Swift 6.2.1／Command Line Tools，Swift 5 language mode。
- Rust 1.99.1，chewing 0.13.1。
- 自動測試不安裝或啟用系統輸入來源。

## 已通過的驗證

| 項目 | 結果 |
|---|---|
| 真實注音字典與混打 trace | Rust 測試通過，包含「使用 Python 開發後端 API」 |
| 英文原樣保留、不補全 | Python/python、API/api、userId、getUserById、Pyt 等案例通過 |
| 個人詞庫 | 持久化、大小寫、下個 token 生效、背景寫入及不可寫 fallback 通過 |
| C ABI | Rust 合計 47 項測試通過，包含錯誤請求、NULL、範圍限制、panic 停用及 1,000 次生命週期通過 |
| Swift 橋接 | 33 項可執行檢查通過，包含真實 Rust round-trip、錯誤路徑釋放 buffer、UTF-16 與 client 隔離通過 |
| 設定與快捷片語 | SQLite 舊資料遷移、持久化／共享 fallback、中文標點／英文例外、精確代號／Tab、快照、過期提示、UTF-16／多行及設定欄位合併通過 |
| 半形鍵帽輸出 | 21 鍵 × Shift／Option／Option＋Shift 共 63 組映射通過，包含 Option 特殊字元、空 dead-key 文字、候選確認、選取範圍及快捷鍵優先序 |
| 全英文模式 | 逐字 ASCII、注音歧義原文、候選切換前確認、修飾鍵去重、Shift 大小寫、快捷鍵、模式保留及滑鼠確認通過 |
| callback 順序 | commit／deactivate 不同順序與重複呼叫均只送字一次 |
| 鍵盤 layout | 注音鍵盤提供注音 glyph 時，回復宣告的大千式 QWERTY 按鍵；其他 Unicode 仍交還 App |
| Rust 靜態檢查 | cargo fmt、clippy -D warnings 通過 |
| app bundle | release 建置、Info.plist 檢查與 ad hoc 簽章通過 |
| DMG 打包 | `QuickInput-0.2.0-arm64-dev.dmg`（4,164,406 bytes）建立、映像核對碼、唯讀掛載、App 簽章及 SHA-256 驗證通過；App 身分與安裝說明一致 |
| 執行期相依 | 僅系統 framework／library，沒有 Homebrew 或開發目錄 dylib |
| 延遲（設定與片語增補後） | 7,600 次 warm-up 後按鍵處理，p95 0.431 ms、最大 1.255 ms；只量測 Rust 核心與預設空片語清單，未涵蓋大型個人片語集合 |

## 本機 UI 驗證

已使用實際按鍵在 QuickInput Preview 原生 NSTextView 完成：

- 完整輸出 `使用 Python 開發後端 API`，沒有模式切換或額外換行。
- Down／Down／Enter 可選取原始半形 `g3m/4`，焦點仍在輸入文字欄位。
- 設定視窗新增英文辨識詞彙 `su` 後，下一 token 保留 `su` 原文。
- 設定視窗版面與原生文字輸入畫面已透過 UI 截圖檢查。
- 本機測試視窗的 Cmd+A／Backspace 已驗證，可全選並清除已確認文字。
- 2026-11-09 標點增補：以實際按鍵完成 `使用 Python[API] <Rust> (2026)`；完整 Shift、Option＋Shift 符號列及 Option 下排字元已核對。自動化工具的 `equal` 名稱額外帶入 Shift（原始事件為 keycode 24、shift=true），因此該工具無法代表 Option＋等號的實體按鍵；這一組已由合成 NSEvent→Rust→回應驗證為 `=`，實體鍵仍待人工確認。
- 2026-11-09 模式增補：在原生測試視窗用模式按鈕確認中文組字一次，英文模式輸出 `su3 Python[API]`，再切回混打輸出「使用」；模式指示與焦點均正確。工具的 `Caps_Lock` 實際送出兩個 keycode 57、flags=0 的 flagsChanged，沒有改變 Caps 狀態，因此未將此工具操作當成實體模式鍵驗證成功。合成 Caps 旗標轉換與重複事件的完整 Swift→Rust→NSTextView 路徑已通過；macOS 先處理輸入來源切換的設定與限制見 README。
- 安裝腳本已在隔離的暫存資料夾跑兩次，確認舊版完整備份、新版不混入舊檔，簽章維持有效；未安裝到系統輸入法目錄。

測試視窗使用實際 Rust 核心及 NSTextView，不能代表所有 App 的系統輸入法相容性。浮動候選視窗在視窗截圖中未被完整捕捉，已驗證鍵盤選字及幾何邊界；真實系統輸入法的多螢幕定位仍待人工確認。

## 待使用者啟用後驗證

下列項目尚未測試，不宣稱相容：

- TextEdit、Safari 文字欄位、VS Code 中的系統輸入法例句。
- 實體中／英鍵在關閉 macOS 的 Caps Lock 切換輸入來源設定後，切換 QuickInput 內部模式；目前只有合成 flagsChanged 路徑與模式按鈕 UI 驗證。
- 真實 App 間切換與實際 IMK callback 順序；目前只有 coordinator 回歸測試。
- 真實多螢幕／縮放設定的游標附近定位；目前只有幾何邊界測試。
- macOS 13 實機、其他 macOS 小版本、Intel。
- Developer ID／Apple 公證與公開發行安裝流程。

## 工程取捨

- 安裝的技能缺少內部工作流程相依腳本，使用同樣格式的本機 ledger、測試紀錄及獨立程式碼審閱；成本是手動維護紀錄。
- 上游字典編譯工具鎖檔缺少一項依賴；保留最小修正後的 compiler.Cargo.lock，供 --locked 建置使用。
- 組字以 128 個原始事件為界，限制逐鍵計算量；長 token 可能分成多次送字。
- 環境沒有 XCTest，採用可執行的 Swift checks；IDE 測試探索需後續接回 XCTest。
- 提供獨立本機測試 app 與 --preview 入口，方便在不改系統輸入來源的情況驗證；多維護一個開發用啟動入口。

## 2026-11-09 獨立程式碼審閱與修正

獨立審閱指出三項 Important 問題，沒有 Critical／Minor findings；三項均先建立失敗的回歸測試，再完成修正：

1. 空組字時不再對原 App 傳入空 marked text。使用真實 NSTextView 驗證 Left／Right／Tab、快捷鍵、commit、deactivate、cancel、activate 均保留原有選取文字；取消只清除本引擎擁有的組字。
2. 英文詞彙的前綴不再排除注音解讀，`g Space`、`t Space`、`n Space` 可正常形成第一聲中文候選，並保留原文候選。完整英文與 `Pyt` 不補全的既有測試仍通過。
3. 資料庫不可開啟時，依同一資料路徑共用記憶體詞庫；設定新增／刪除成功會更新列表，同時持續顯示無法持久化的警告。涵蓋父路徑不是資料夾、資料庫損壞兩種情況。

修正過程另驗證 SwiftPM 未自動追蹤外部 Rust staticlib：新增由 archive SHA-256 產生的 Swift 建置指紋，只有 Rust archive 改變時才讓 Swift 重編譯／重新連結。Swift 檢查指令會先建置 Rust，避免舊 binary 使跨語言測試或成品失真。成本是維護一個自動產生、未加入版本控制的 Swift 檔案。

審閱者無法在本環境判定的真實跨 App callback、失效遠端 client、系統候選定位、macOS 13，以及公開發行授權／公證，仍依上方清單保留為未驗證；沒有將測試視窗的成功當成系統相容性保證。

## 2026-11-09 半形標點增補

新增跨語言鍵帽測試先在 Shift＋1 無法立即送出 `!` 時失敗；Rust 的新 literal 鍵種也先驗證為不支援，再實作通過。組字確認、已選原文候選及不合法 literal 的回歸測試通過，未修飾的注音句點／斜線仍可形成中文。完整 Rust 33 項、Swift 21 項、fmt、clippy 與 release app 簽章驗證通過。此增補已另經唯讀獨立審閱，沒有 Critical／Important／Minor findings；實體 Option 事件路由以本機 UI 結果及上方等號限制記錄為準。

## 2026-11-09 中／英實體鍵與全英文模式

新增模式事件、Caps 鍵辨識、重複旗標、大小寫、滑鼠點擊確認與取消後模式指示的測試均先觀察失敗，再修正通過。Rust 新增 3 項模式測試；Swift 新增 5 項路徑檢查，包含真實 NSTextView 與 Rust。完整 Rust 36 項、Swift 26 項、fmt、clippy、release app 與 ad hoc 簽章通過。此增補經唯讀獨立審閱，沒有 Critical／Important／Minor findings；不同實體鍵盤事件、macOS 先切換輸入來源及真實 IMK 滑鼠遞送仍依上方驗收狀態保留，不宣稱已完成系統輸入法實測。

## 2026-11-09 DMG 開發測試映像

`scripts/build-dmg.sh` 重新建置 App 後，以 macOS 內建 `hdiutil` 產生 HFS+／UDZO 壓縮唯讀映像及可攜的 SHA-256 檢查碼。實際掛載確認內容為輸入法 App、繁體中文安裝說明及第三方元件說明；掛載後的 App 簽章、bundle ID、版本及說明原文均已核對，完成後卸載。打包沒有安裝輸入來源或修改系統設定，也未更改輸入核心；本次執行腳本語法、實際建置及成品驗證，沿用前次輸入核心測試紀錄。此映像仍屬 ad hoc 開發版，未執行 Apple 公證或公開發行授權交付。

2026-11-09 輸出位置修正：從獨立工作樹執行打包，確認 DMG 與 SHA-256 預設集中到主要專案的 `dist/dmg/`，本機即 `/Users/johnnymac/Desktop/Projects/QuickInput/dist/dmg/`。已重新建置、驗證映像與檢查碼，清除先前留在工作樹 `dist/` 的兩個舊交付檔。

## 2026-11-09 設定與快捷片語

新增三個原生 SwiftUI 設定分頁：標點符號、快捷片語與英文詞庫。Rust 新增 11 項測試，Swift 新增 7 項檢查；完整 Rust 47 項、Swift 33 項、fmt／clippy 與 release 建置通過。跨語言偏好編碼先觀察到 snake_case 不一致造成設定失效，再修正通過。

獨立審閱提出 3 項 Important（無 Critical／Minor），均修正並驗證 RED→GREEN：混打全形時 Shift 底線須保留英文識別字；同一 store 的多個設定 controller 需合併新鮮偏好，避免覆寫其他欄位；Preview 視窗與 App 失去焦點時須結束組字及提示。新增 WindowSessionLifecycle 觀察 AppKit 通知，維持非啟用提示按鈕不搶焦點的設計。

原生按鍵使用獨立測試程序（只修改測試 bundle ID 與臨時資料路徑，其他功能程式碼相同）確認：apiurl＋Tab 僅插入一次網址，Esc 保留代號，codeblock＋Tab 插入含換行／emoji 的原文，中文標點輸出 `，。「」（）`，全英文標點為 `,.[]`，英文模式也可 Tab 插入片語。結果截圖在主要專案 `artifacts/quickinput-settings-2026-11-09/input-verification.png`。浮動面板未被單視窗截圖捕捉，不以此宣稱視覺／滑鼠驗收完成。

設定視窗一開啟，自動化服務 SkyComputerUseService 在 Array.remove(at:) 發生 assertion crash；QuickInput 本身仍執行，沒有對應的 App crash report。重新連線／重設工具與獨立測試程序均無法完成設定頁的 UI 自動化讀取。因此設定資料 CRUD 已由真實 Rust＋SettingsModel 驗證，設定頁版面、滑鼠新增／編輯／刪除、提示按鈕點擊仍待人工驗收；沒有將工具失敗記為成功。其餘真實 IMK、跨 App、多螢幕、Caps Lock 攔截及 macOS 13 限制維持上方狀態。

額外邊界回歸：英文模式在沒有 marked text 時收到外部 commit（例如滑鼠點擊）或切換模式，亦需重新允許新的片語比對；english_probe_restarts_after_external_commit_or_mode_change 已觀察 RED→GREEN。最終完整 Rust 47 項、Swift 33 項、fmt／clippy 通過。

0.2.0 最終交付：DMG 位於主要專案 dist/dmg，已驗證映像核對碼、唯讀掛載、bundle ID／版本 0.2.0（build 2）、掛載 App 與最終 release executable 位元組一致、更新後安裝說明、App 簽章與 SHA-256。最終 warm latency：7,600 samples，p95 0.431 ms，max 1.255 ms。
