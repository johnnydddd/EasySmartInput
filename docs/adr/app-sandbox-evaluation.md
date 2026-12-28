# ADR：macOS App Sandbox 評估

**決策：分階段導入。** 先驗證 Developer ID、Hardened Runtime 和公證的發行流程。正式啟用沙箱前，先在隔離測試帳號驗證輸入來源登錄、資料移轉，以及沙箱後的模型推論。長期採用獨立管理 App 下載模型、輸入法進程離線運作的架構。

本文件依 v0.5.9 及本輪變更的程式碼與 Apple 文件評估。下表的阻斷等級是針對切換沙箱的工程估算。仍需以實際簽署、載入及跨 App 輸入測試確認相容性。

## 系統接觸點

| 元件與位置 | 目前行為 | 沙箱影響與阻斷等級 | 改造與驗證 |
|---|---|---|---|
| [資料路徑](../../macos/Sources/EasySmartInputBridge/EasySmartInputDataLocation.swift)及[資料庫](../../crates/easysmartinput-core/src/store.rs) | 在 `~/Library/Application Support/EasySmartInput/` 使用 `user.sqlite3`、WAL 和個人詞庫。首次啟動可搬移舊 QuickInput 目錄 | **高**。輸入法的容器路徑為 `~/Library/Containers/dev.easysmartinput.inputmethod.EasySmartInput/Data/Library/Application Support/EasySmartInput/`。舊目錄需要明確的移轉權限 | 先用 SQLite 備份 API 產生一致快照。以測試帳戶驗證 container migration manifest 和還原流程，保留原檔至確認新資料庫可讀且詞庫筆數相符。 |
| [預覽視窗](../../macos/Sources/EasySmartInputIME/PreviewController.swift)與[打包](../../scripts/build-app.sh) | Preview 使用獨立 bundle ID 和暫存資料路徑 | **中**。兩個 bundle ID 會得到各自的容器。加入共用群組會改變資料隔離 | Preview 繼續使用自己的測試資料與暫存路徑。用兩份詞庫確認互不覆寫。 |
| [推論程序](../../macos/Sources/EasySmartInputBridge/LocalAI/LocalAIWorker.swift)與 [Core ML 程式](../../macos/Sources/EasySmartInputCoreML/main.swift) | 以 `Process` 啟動子程序，模型路徑指向 `Models/ckip-coreml-v1/`，以管線做本機推論 | **高**。子程序需要模型讀取權。使用繼承模式時只有父程序的靜態權限，包含其中的網路權限 | 概念驗證先以 `app-sandbox`、`inherit` 測試從容器讀模型。分別驗證 CPU、Neural Engine、冷載入、Core ML／ANE 快取權限、取消與閒置卸載。正式方案將推論搬到有獨立權限的 XPC Service。 |
| [模型管理](../../macos/Sources/EasySmartInputBridge/LocalAI/LocalAIModelManager.swift) | 下載約 189 MB、驗證 SHA-256，使用 `/usr/bin/ditto` 解壓，再驗證及搬入 `Models` | **高**。下載端需要對外網路和暫存寫入權。系統 `ditto` 的實際程序權限與解壓結果需要在目標沙箱內測試 | 工作目錄設在管理 App 容器。若 `ditto` 受限，採用具明確授權的 ZIP 函式庫，例如 ZIPFoundation，檢查解壓大小與路徑。驗證完成後原子切換模型。 |
| [更新服務](../../macos/Sources/EasySmartInputBridge/UpdateService.swift)與[更新介面](../../macos/Sources/EasySmartInputIME/UpdateManager.swift) | 從 GitHub 讀版本、Release、資產與雜湊，顯示狀態並開啟下載頁 | **高**。用沙箱且省略 `network.client` 時，輸入法本身的 `URLSession` 無法執行更新檢查 | 把網路請求移到管理 App，輸入法只讀本機版本與模型狀態。保留在瀏覽器開啟發布頁的入口。 |
| [英文詞典](../../crates/easysmartinput-core/src/engine/segments.rs) | 讀取 `/usr/share/dict/words` 補充英文辨識 | **低**。此系統檔案通常可讀，仍需實測目標版本及檔案缺少時的分支 | 驗證有系統詞典及只使用隨附詞庫兩種情況，重播中英切換與英文後接注音。 |
| [編輯視窗資訊](../../macos/Sources/EasySmartInputIME/InputController.swift) | 在背景用 `CGWindowListCopyWindowInfo` 讀視窗 PID、層級與座標，搭配 InputMethodKit 插入點定位 | **中**。實際視窗欄位可受圖形工作階段和隱私限制影響 | 測試未授予螢幕錄製權限時的視窗座標，保留 InputMethodKit 的可信任游標錨點。驗證多螢幕、全螢幕及安全輸入。 |
| [備份介面](../../macos/Sources/EasySmartInputIME/PersonalizationSettings.swift)與 [Rust 備份](../../crates/easysmartinput-core/src/backup.rs) | 以 `NSOpenPanel`、`NSSavePanel` 取得 URL，權限存取範圍涵蓋同步 Rust 讀取與匯出 | **中**。沙箱需要 `com.apple.security.files.user-selected.read-write`；權限針對使用者選取的檔案 | 在存取權有效期間完成 Rust 讀檔與原子存檔。若日後移到背景或子程序，將檔案讀成資料後再傳遞，或在任務期間保有 security-scoped access。 |
| [安裝器](../../macos/Sources/InstallerCore/AppInstaller.swift)與[輸入來源登錄](../../macos/Sources/InstallerCore/InputSourceRegistrar.swift) | 在 `~/Library/Input Methods/` 暫存、替換並驗證簽章，再用 TIS 登錄 | **高**。輸入法安裝位置在安裝器的容器外，現有流程依賴直接寫入 | 安裝器維持獨立 Developer ID 簽署及公證，並以既有安全替換流程寫入使用者目錄。先在乾淨帳號確認 macOS 接受沙箱輸入法登錄及跨 App 輸入。 |

Apple 文件依據包括[沙箱設定與使用者選取檔案](https://developer.apple.com/documentation/xcode/configuring-the-macos-app-sandbox)、[子程序繼承規則](https://developer.apple.com/library/archive/documentation/Miscellaneous/Reference/EntitlementKeyReference/Chapters/EnablingAppSandbox.html)、[Core ML 模型檔案位置](https://developer.apple.com/documentation/coreml/downloading-and-compiling-a-model-on-the-user-s-device)及[視窗資訊與隱私限制](https://developer.apple.com/videos/play/wwdc2019/701/)。

### 移轉與程序邊界

- **舊使用者資料**　先測試 `container-migration.plist`，包含版本化路徑和快照。對模型可驗證檔案大小及模型標記後沿用，缺少時走管理 App 重新下載。若系統無法自動移轉，提供備份匯入，並保留可回退的原始檔。暫時例外 `com.apple.security.temporary-exception.files.home-relative-path.read-write` 雖能降低移轉阻力，也增加舊路徑寫入權與審查負擔。只在已驗證的短期移轉需求下評估，優先使用面板授權或遷移 manifest。 [容器移轉](https://developer.apple.com/documentation/security/migrating-your-app-s-files-to-its-app-sandbox-container) · [暫時例外權限](https://developer.apple.com/library/archive/documentation/Miscellaneous/Reference/EntitlementKeyReference/Chapters/AppSandboxTemporaryExceptionEntitlements.html)
- **XPC 推論**　以 `Contents/XPCServices/EasySmartInputAI.xpc` 佈署。請求只含候選及必要上下文，限制大小，保留修訂序號、取消與期限，處理服務重啟。XPC 隔離模型記憶體與崩潰，系統可按需啟動及結束。SwiftPM 加 shell 的建置需新增 service bundle、Info.plist、內層簽章及公證檢查。 [XPC Service 架構](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CreatingXPCServices.html)
- **簽章與 App Group**　本機 ad hoc 簽章可用來探測非受限 entitlement 的基本行為。跨程序授權及 distribution 驗證需用實際 Developer ID 團隊簽章，並依選定 group ID 格式使用相符的 provisioning profile 或團隊前綴。特別驗證 macOS 15 以後對群組容器的保護。對外發布以 Developer ID、Hardened Runtime、公證後 staple 驗證的成品為準。 [App Group 授權](https://developer.apple.com/documentation/xcode/accessing-app-group-containers) · [Apple 公證要求](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)

## 方案比較

下列工時以單人工作日估算，包含實作、打包和主要情境驗證。憑證用時及公證服務等待時間另計。

| 方案 | 收益 | 代價與驗收重點 | 工時估算 |
|---|---|---|---:|
| A．沙箱輸入法加 `network.client` | 最少改動，保留目前設定內下載和更新流程 | 輸入法和繼承式子程序都有連外權。需完成資料遷移、Core ML 快取及 IMK 相容性測試 | 4–7 日 |
| B．離線沙箱輸入法＋管理 App＋共用模型容器 | 輸入法與推論程序可省略網路權限。只有管理 App 負責下載與更新 | 要管理多個 bundle、App Group、模型替換和跨程序狀態。共用容器只放模型與版本資訊，個人詞庫保留於 IME 容器 | 10–16 日 |
| C．先完成 Developer ID、Hardened Runtime、公證 | 可先建立可重複的簽章、驗證和發行基線，便於比較沙箱前後行為 | 進程仍沿用現有檔案及網路權限。需要團隊憑證，驗證巢狀程式、安裝及 Gatekeeper | 2–4 日 |

## 建議的 Entitlements 草稿

方案 B 的 IME 草稿如下。管理 App 採同一 Group ID，另加 `com.apple.security.network.client = true`，以及自身檔案面板實際需要的選取權。XPC 推論服務只給 App Sandbox 和讀取已驗證模型所需的 App Group 權限。方案 A 則在 IME 加 `network.client`，繼承式推論子程序使用 `app-sandbox` 和 `inherit`。下列 Team ID 和群組名稱需按實際簽章資格替換。

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>com.apple.security.app-sandbox</key>
    <true/>
    <key>com.apple.security.files.user-selected.read-write</key>
    <true/>
    <key>com.apple.security.application-groups</key>
    <array>
        <string>TEAMID.dev.easysmartinput.models</string>
    </array>
</dict>
</plist>
```

## 分階段路線與門檻

1. **Go：發行基線。** 取得 Developer ID，驗證由內而外簽署 helper、輸入法、安裝器和 DMG，完成 Hardened Runtime、公證和 staple。保留可回退至上一版的安裝檔。
2. **Go：隔離概念驗證。** 使用新測試帳號與副本模型，驗證系統設定可登錄並載入沙箱 IME。測試舊資料含 WAL 的移轉、模型解壓與 Core ML 推論、備份匯出和匯入、Safari／終端機／全螢幕組字。量測 AI 冷啟動與候選定位，檢視 sandboxd 記錄。
3. **Phased：權限分離。** 在概念驗證通過後，實作管理 App 和 App Group。驗證管理 App 可換模型、輸入法離線仍可啟動，並模擬下載中斷、模型版本不相容及 XPC 重啟。
4. **No-Go：直接切換正式版。** 在輸入來源可用、資料移轉核對、模型推論及公證成品全部通過前，正式版保留現行打包方式。上述全部通過後再發布沙箱版。
