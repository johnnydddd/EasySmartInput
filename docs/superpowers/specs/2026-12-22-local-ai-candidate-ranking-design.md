# EasySmartInput 本機 AI 選字輔助設計與開發計畫

狀態：待確認的設計提案。基準版本 0.3.21，macOS 13 以上，現行 Swift / Rust 架構。以下預設為設計者建議，使用者已指定 EdgeJev、Laya multilingual、設定內的開關，純 CPU 推論，使用者輸入的前後文判斷當下字詞（例如「在／再」），以及同一句話可以連續多次局部選字。

## 1. 功能目標與體驗

繁體注音混合英文時，以尚未確認的完整組字句子為判斷範圍，利用目標字詞左右兩側的語意提高同音字及詞語的首選命中率。例如輸入「使用 Python 開發後端 API」，將符合語意的「後端」排前。先處理現有詞庫的候選排序，模型不生成文字。英文大小寫、半形英文、數字、標點依原設定保留，快捷片語仍以 Tab 確認。原始按鍵、聲調、候選中的手動選擇、固定候選、句中選字、反白、刪除行為仍由 Rust 控制。

建議第一版採候選重排模式。只在尚未確認的組字內，模型可高信心調整自動首選；候選視窗開啟或使用者已選字後凍結該次候選順序，避免按數字選到錯字。使用者可連續按左右、上下鍵移動位置及局部選字，整句維持組字狀態，最後按 Enter 確認整句。輸入「減少error發生」、「共3項」時，英文、數字與已確認中文字完整保留。模型未找到合適詞時，保留現有候選。任意注音拼錯、漏字、生成文字、英文拼字修正、已送到其他 App 的文字重寫不在第一版範圍。

### 使用者指定的功能行為

AI 對目標字詞使用已經輸入的前文與後文，理解該字詞在這句話中的意義。目標可能位在句首、句中或句尾，並隨使用者繼續輸入而更新。輸入「ㄗㄞˋ」時先顯示現有首選；當後續文字提供足夠語意線索時，可在未確認的組字範圍內重新判斷先前的「在／再」。例如：

| 前文 | 目標候選 | 後文 | 預期首選 |
|---|---|---|---|
| 我 | 在、再 | 寫程式 | 在 |
| 我 | 在、再 | 試一次 | 再 |
| 我 | 在、再 | 部署前先測試 | 在 |
| 請 | 在、再 | 執行一次 Python | 再 |
| 等測試完成 | 在、再 | 部署 API | 再 |
| 服務 | 部暑、部署 | 到 production | 部署 |
| 她說 | 他、她 | 已經完成了 | 資訊不足時保留現有結果 |

上述案例是品質目標，需以實際模型及候選資料驗證。只會替換尚未確認、音讀相容、未經使用者手動鎖定的目標字詞。使用者繼續輸入時，前面 AI 自動選定的未確認字詞可以因新後文而更新；使用者明確選字、固定詞與已提交文字優先且保留。句中移動選字時可用左右文評估候選，但候選視窗開啟後次序固定，手動選擇保持最高優先。語意不明、缺乏後文時先使用 Rust 預設，待後續完整音節再重新評估。

### 同一句話可以選字多次

手動選字與整句送出為兩個動作，適用於智慧選字開啟及關閉的混合輸入模式，也涵蓋句尾第一次選字和後續句中選字。所有注音候選的確認入口統一套用目標字詞所在音節區段。

| 按鍵或操作 | 預期行為 |
|---|---|
| ←、→ | 移動目前選字位置，反白當下字或詞 |
| ↑、↓ | 開啟/瀏覽該位置候選，維持組字 |
| 候選視窗開啟時 Enter / Space / 數字鍵 / 滑鼠點選 | 只套用選中的字或詞，關閉候選視窗，保留整句與選字位置 |
| 再按 ←、→、↑、↓ | 移動或重新開啟任一位置候選；可重複選字，包含先前已手動選過的字 |
| 候選視窗開啟時 Esc | 關閉此次候選，保留已做的其他修改 |
| 候選視窗關閉後繼續輸入注音 | 回到句尾繼續組字，保留前面手動確認的字詞 |
| 未開啟候選視窗時 Enter | 確認並送出整句 |

沒有選字次數上限。按下候選視窗的確認鍵後，引擎回傳 commit_text = None，保留 preedit、原始注音、局部選擇/鎖定及有效 selection_utf16。手動字詞選擇可由使用者再次修改，新的選擇取代同區段原鎖定。使用 Backspace 時依現行單字刪除行為維持其他仍有效的選擇。AI 推論不得變更任何手動鎖定區段，也不得為了選字而將整句提前提交。選字完成後持續輸入的內容可成為 AI 的右文；明確結束組字、正常焦點離開、切換輸入模式及既有限制觸發的送出仍沿用既有策略。

案例（以可辨識的同音候選為例）：
- 目前組字「我在試一次，在次檢查API」。
- 使用者移到第一個「在」，選「再」→「我再試一次，在次檢查API」，整句仍反白/可編輯。
- 移到第二個「在」，再選「再」→「我再試一次，再次檢查API」，仍未送出。
- 可以移回第一個字重新選擇，也可以繼續輸入。
- 候選視窗關閉後按 Enter，才將當下完整組字一次送到 App。

現況 engine.rs 的正常 SelectCandidate 路徑會直接 commit(false, true)，只有 editing_cursor 已存在的選字走 select_middle_candidate，且新 Character 在 editing_cursor 模式會先送出整句。這些路徑需一起調整：一般候選也進入局部選字，Enter/Space/數字鍵及 UI 點選使用同一套局部選擇事件，選字後繼續輸入應保留組字並返回句尾。Swift SessionCoordinator 依引擎回傳的 commit_text 和 preedit 更新宿主，不自行送出整句。

未選定既定候選的語意錯誤與一般拼寫錯誤不同：Laya 能從提供的答案中判斷語境，但候選缺失時需要擴充詞庫或其他獨立的錯字候選產生器。先對照現有引擎量測候選涵蓋率，再決定是否進下一階段。

## 2. 技術評估

| 層級 | 選擇與責任 |
|---|---|
| 上游模型 | convaiinnovations/laya-multilingual，mmBERT-base，322M 參數 |
| 轉換與基準 | EdgeJev build，ONNX INT8，Python 開發環境（僅建置與原型需要 Torch） |
| 原型推論 | EdgeJev Python Agent，先確定模型品質與 macOS 效能 |
| 正式推論 | 獨立本機 helper，使用 ONNX Runtime CPUExecutionProvider + tokenizer；第一版可封裝 EdgeJev Python runtime，避免系統 Python / uv 相依；原生 Rust helper 作為經過協議對拍後的瘦身選項 |
| 傳輸 | 預設子程序 stdin/stdout 長度上限的 JSON 訊息，一次一個推論，不公開網路服務 |
| 輸入決策 | Rust 引擎產生 candidate snapshot、檢查版本、套用排序，維持單一真實選字來源 |
| 設定與時序 | SwiftUI、Swift SessionCoordinator、非同步工作和模型生命週期 |
| 安裝 | 現有圖形化 DMG 安裝器；模型為可選本機資源 |

Laya 產生的是有限選項決策，適合 choice 問題。EdgeJev 將模型轉至 ONNX 並提供校準與讀出流程；不能直接以任意普通分類器的輸出取代該流程。上游報告 INT8 權重約 324 MB，特定 Xeon 單題基準約 15.6 ms，其數據不代表 Mac 上繁體中文排序延遲與準確率。模型、tokenizer、設定與 helper 的實際磁碟體積及常駐記憶體需實測。EdgeJev 與所選權重採 Apache-2.0，打包前仍須核對 tokenizer、ONNX runtime 及其他相依授權。

參考 [EdgeJev 原始專案](https://github.com/yzfly/edgejev)、[Laya Multilingual 模型卡](https://huggingface.co/convaiinnovations/laya-multilingual)、[Laya 本機推論](https://laya.tools/guides/run-laya-locally)。

### 純 CPU 執行約束

- 開發原型及最終產品都明確指定 CPU。EdgeJev CLI 使用 `--provider cpu`（或 `EDGEJEV_PROVIDER=cpu`），原生 ONNX Runtime session 只註冊 `CPUExecutionProvider`；不得依平台自動選用 Core ML、GPU 或 Apple Neural Engine。
- 以 INT8 為正式候選精度，比對 FP32 純 CPU 基準。Apple Silicon 採用 ONNX Runtime CPU 的 ARM64 最佳化，Intel 版本使用對應 x86_64 CPU 實作。
- 初始設定為 ONNX Runtime intra-op 2 threads、inter-op 1 thread、sequential execution，單 worker，停用執行緒空轉等待。比較 intra-op 1/2/4 threads 的 P50/P95/P99、每次推論 CPU time、記憶體、持續輸入 CPU 占用及能耗，再以符合互動延遲的最低資源占用設定出貨。
- 閒置時停止排程，關閉功能時釋放 worker。純 CPU 在設定頁僅顯示資訊，無其他硬體推論模式。打包版啟動時驗證實際 provider，若無法使用 CPU 即回退原詞庫候選。
- 上述執行緒數量與效能門檻是待目標 Mac 驗證的初始值，避免模型搶占鍵盤事件處理資源。

## 3. 方案選擇

| 方案 | 優點 | 代價 |
|---|---|---|
| 完成的注音候選進行 choice 重排（推薦） | 原字音限制、低誤改、既有選字介面 | 候選中需要包含正確文字 |
| 額外顯示疑似錯字提示，使用者確認替換 | 可明確發現錯誤 | 需要候選生成機制、提示 UI 與避免打斷輸入的時機 |
| 自動修改已提交文字 | 較廣泛的語法修正 | 跨 App 選取控制、權限、可能誤改程式碼及人名 |

第一階段採第一項。上游 INT8 可能降低部份任務準確率，因此在固定語料比較 FP32 與 INT8，INT8 無明顯退化才作為正式版本。若未達品質線，先評估針對繁體中文語料的溫度校準或微調，延後釋出該功能。

## 4. SwiftUI 設定

設定側欄新增「智慧選字」頁面，包含：

- 開關「啟用 AI 智慧選字」，預設關閉。
- 說明「依輸入句子的前後文判斷同音字詞，例如「在」與「再」。模型在本機 CPU 執行。」
- 狀態：未下載、下載中（進度與取消）、驗證中、載入中、就緒、已停用、發生錯誤。
- 顯示模型名稱、實際版本/精度、推論裝置（CPU）、實際下載大小與磁碟用量。
- 首次開啟取得確認後下載模型。已下載時啟用直接載入，關閉即取消推論並釋放程序及模型記憶體，保留磁碟資源。提供「移除模型」控制，移除時先關閉、取消工作，之後可重新下載。
- 失敗顯示重試按鈕與原因，既有輸入法持續可用。偏好與模型狀態分開，舊資料缺少開關時用 false。偏好跟隨既有備份格式，還原不自動下載權重。

預設採選擇性下載，安裝器維持目前單 App。離線預先配置模型可透過匯入同一份經簽章/雜湊驗證的資源包處理。若規格決定隨 DMG 提供，則由同一 ModelManager 探測內建資源。

## 5. 資料流與輸入時序

```mermaid
flowchart TD
  A[鍵盤事件] --> B[Rust 注音、英文辨識]
  B --> C[立即回傳現有 preedit 與候選]
  C --> D[Swift 顯示組字]
  C --> E{AI 開啟、模型就緒、完整注音且有歧義}
  E -- 否 --> F[維持現有排序]
  E -- 是 --> G[非同步擷取目標同音字詞及左右文]
  G --> H[本機 EdgeJev / ONNX helper]
  H --> I{結果有效且未發生新輸入}
  I -- 否 --> F
  I -- 是 --> J[Rust 驗證、重新排序候選]
  J --> D
```

### 雙向上下文與同音候選

Engine 從目前未確認組字的注音音節、原始按鍵與中文字對應中取得可替換字詞區段。重用既有 middle_candidates、character_spans 和 backend.decode 的音讀/字元區段能力，另提供純讀取候選產生路徑，避免為了推論改動正在使用的候選 UI。候選保留與目標相同音讀且同區段的文字，包含 Rust 原首選；若詞語替換影響音節數或無可靠映射，先跳過。候選只允許改變目標區段。英文、英數識別、標點、手動確認字詞與固定詞形成不可替換區段。

snapshot 包含 session 與 composition revision、目標原始音節範圍、UTF-16 範圍、當前文字及候選 ID、左文、右文、模型 revision，以及原首選 ID。目標左右各最多 48 個 Unicode 字元，總未確認組字最多 64 個字元，候選最多 6 個外加保留原結果；依完整音節邊界裁切，無法可靠保留目標則跳過。左文可補入同一有效 session 最近由引擎確認的 48 個字元，右文取自已進入組字且尚未提交的內容。模型需以完整替換句比較每個候選，禁止只送末尾顯示標籤。

當新音節完成時，已取得新右文且尚未手動鎖定的歧義區段可再次進入評估；優先處理本次新完成音節涉及的目標，再回頭處理本句中獲得新右文的歧義目標。第一版同一個 revision 只評估一個最優先的目標，每次輸入停頓至多一個推論，無歧義、未完成注音或同一目標左右文未變更則跳過，避免 CPU 重複工作。下一次音節完成或使用者進入句中選字位置時重新評估相關區段。正式行為需量測句中歧義命中率，若單目標策略不足，再以同一 CPU 預算測試有限多題批次。

示例：
- 使用者先輸入「我ㄗㄞˋ」，既有引擎暫時顯示「我在」。
- 使用者隨後輸入「試一次」，最新組字為「我在試一次」。
- 目標為音節 ㄗㄞˋ，左文「我」，右文「試一次」，候選 A「在」、B「再」、C「保留原結果」。
- 模型比較「我在試一次」與「我再試一次」，若結果及校準門檻符合，Rust 僅將目標改為「再」，其餘字詞保留，新組字為「我再試一次」。
- 若「在」已由使用者明確選擇或已提交，維持使用者的選擇。
- 另一個輸入「我ㄗㄞˋ寫程式」應優先為「我在寫程式」。

初始效能設定：完整音節後 debounce 120 ms；一次最多一個推論，保留最新待處理 request；請求後期限 100 ms（不含 debounce），過期即捨棄。UI 不等待推論，使用者持續輸入新文字時以最新句子的左右文重新取樣，候選可見時 Enter / Space / 數字鍵 / 滑鼠點選立即依當前 Rust 順序確認局部字詞，候選關閉後 Enter 確認整句。開候選視窗或手動選字即凍結，後送結果不得重新排序。任何按鍵、commit、reset、反白位置變更、切換輸入模式、候選開啟、設定關閉、焦點失效均使舊 snapshot 作廢。快速輸入時可一直走現有引擎。模型載入與推論禁止在 AppKit 主執行緒操作，亦不得從工作執行緒直接使用 EngineSession。

首選候選為固定詞或明確手動選擇時跳過；learned candidates 保留現有優先層級，AI 僅在同權重非固定候選中排序。模型最高選項機率至少 0.75、對原首選機率差至少 0.20 才准許變更；以上為待本機資料校準的初值。保留原結果、無效 ID、低信心、空候選、超時、例外、NaN 或機率分布不合法時維持原序。實際更新需同步 Rust state.candidates、default_commit、preedit、selected_index、selection_utf16、completed_prefixes 及依原始音節區段保存的手動鎖定/AI 選擇映射。新按鍵觸發 refresh 時，對齊並保留仍有效的手動選擇與 AI 選擇，若音節區段因 Backspace、插入或候選替換等操作改變則清除失效的映射。更新前由 Rust 驗證目標區段、候選、上下文與 revision，保留目標外內容與游標位置。句中選字維持既有反白樣式；評估完成且候選尚未開啟時可排序，開啟後凍結，手動選擇優先。

## 6. 資源、隱私與分發

- 權重下載在使用者明確開啟/確認後才開始。以 App 內固定的可信發布公鑰驗證 manifest 簽章（或使用簽章 App 內預置的檔案雜湊），核對固定上游版本、格式版本及 SHA-256，下載暫存在 staging，驗證全部檔案後原子安裝；失敗可重試。
- 目錄使用現行 Application Support 基底下的 Models/laya-multilingual-int8/<revision>/。大型權重、下載暫存、Python 虛擬環境、打包產物及使用者資料不提交 GitHub。僅原始碼、建置腳本、manifest、授權與合成測試資料入版控。
- 短上下文局限於輸入法所管理的組字與同 session 已確認文字。不讀取剪貼簿或其他 App 全文，不將輸入文本與候選寫入日誌或持久化。安全輸入欄位、Secure Event Input、無法可靠確認目前 client 為非安全輸入或無法確認 session 有效的場景直接跳過推論。
- 在模型就緒後計算全程離線。Helper 採受控制的子程序通訊，不啟動公共 Web server。禁止 helper 下載模型或回傳遙測，設定中可在任何時間停用或移除。
- 使用固定 arm64 產物與可重現 build。若需要 Intel，另外產出並驗證該架構，現有最低 macOS 版本不因模型提高。僅測量與啟用 CPUExecutionProvider，驗證原型及封裝 helper 的 provider 均為 CPU。Helper 啟動失敗或崩潰時退回原候選，節流重啟；停用關閉 helper，不影響 IME 主程序。
- 更新時保留模型及個人詞庫。無模型或不相容版本時正常安裝與輸入。

## 7. 開發路線與驗收

| 階段 | 工作與交付 | 驗收條件 |
|---|---|---|
| 1. 可行性實驗 | 固定 EdgeJev/模型 revision；將 Laya 輸出 FP32/INT8 ONNX；蒐集既有候選和人工標註 | 比較現有排序、FP32 與 INT8；量測目標 Mac 載入、P50/P95/P99、RSS、磁碟大小、純 CPU provider、各執行緒配置的 CPU time 與能耗，保存實驗報告，未達品質線時先調整或停止釋出 |
| 2. 引擎資料契約 | Rust 增加偏好、左右文、同音目標區段 snapshot、手動鎖定、revision 與 apply_ai_ranking 事件；Swift Codable 對應；備份相容 | Rust 候選 ID/版本驗證、左右文變化後的局部修正、排序、連續多次局部選字、整句 commit、手動選擇、繼續輸入、刪除與反白一致；舊設定載入關閉 |
| 3. 本機推論 | 封裝 helper，實作 JSON 請求、單 worker、超時、取消、崩潰恢復，與 EdgeJev 原始 Agent 對拍 | 純 CPU 離線執行，實際 provider 驗證，錯誤/未知 ID/NaN 不變更文字，快速輸入與焦點切換無 stale result |
| 4. 設定與模型管理 | SwiftUI 欄與開關，下載、校驗、進度、停用、移除；整合 SessionCoordinator | 開關即時生效、重啟記住偏好；關閉後釋放 helper；模型失敗仍能用現有功能；舊備份相容 |
| 5. 端到端測試與效能 | 新增 Rust/Swift regression，執行真實注音與中英混合回放，在 TextEdit、瀏覽器、終端及開發工具手動測試 | 達下列品質/效能目標，CPU 閒置時無持續推論負載，驗證 Enter、Space、候選數字鍵、Tab 片語、Caps Lock、游標反白與英文完全保留 |
| 6. 打包 | 更新 build-app、build-dmg、第三方告知及 README；簽章 helper；模型公開資源 artifact；封裝版 smoke | 新 Mac 無 Python / uv 依賴，安裝器照常可用；下載/離線/停用/升級/錯誤回退均驗證，安裝 DMG |

### 現有程式碼整合位置

- crates/quickinput-core/src/settings.rs、store.rs：偏好欄位 ai_candidate_ranking_enabled 與舊資料遷移；保留 SQLite JSON 及備份的相容性。
- crates/quickinput-core/src/model.rs、engine.rs：新增 optional ai_ranking_request 與 apply_ai_ranking 事件；由 Engine authority 產生不透明 revision，套用前核對完整狀態及候選 ID。重用 refresh、middle_candidates、character_spans 的音讀及區段映射、context_score 和 completed_prefixes。新增只讀的局部候選生成與鎖定選擇持久至當前組字清除的邏輯。
- crates/quickinput-core/tests/editing.rs、mixed_input.rs：擴充中英混合、固定詞、句中反白及非同步過期結果測試。新增連續三次局部選字、改選同一字、候選數字鍵/Enter/Space/滑鼠一致、選字後繼續輸入及最後 Enter 一次提交的測試（AI 開啟、關閉均驗證）。另建 ai_ranking.rs 測試左右文加入前後、同音目標局部排名、手動選擇鎖定、原始音節區段重算、快速輸入與結果過期。
- macos/Sources/QuickInputBridge/EngineModels.swift、SettingsModel.swift、SessionCoordinator.swift：新增 Codable、設定更新通知、非同步排程與 Engine 回執；仍透過 engine.handle() 序列提交。
- 新增 macos/Sources/QuickInputBridge/LocalAI/：ModelManager、InferenceWorker、AIRankingCoordinator（建議名稱），描述資源狀態、執行 helper 通訊和 request lifecycle。
- macos/Sources/QuickInputIME/SettingsView.swift：新增智慧選字設定頁；沿用現有 sidebar shell。輸入視窗沿用既有標籤，不增加常駐視窗。
- macos/Tests/QuickInputChecks：用可控 fake worker 驗證延遲、取消、排序與設定；真实模型測試獨立執行以免一般測試需下載。
- scripts：新增 model-build、benchmark-ai、model packaging，現有 scripts/build-app.sh、scripts/build-dmg.sh 驗證相容。

### 測試語料、品質門檻

至少 500 筆去識別/合成測試案例，另有不重疊的至少 300 筆驗收資料。其中至少 100 組最小對比例句，使用相同讀音但前後文不同的「在／再」「的／得／地」「做／作」「已／以」「像／向」等詞；每組逐鍵回放需驗證後文到達前、後的選字變化及句中局部修正。需包含台灣繁體用語（後端、資料庫、最佳化、程式、網路）、日常同音詞、程式語境（Python, API, Rust, Swift, React, Docker, GitHub、變數、URL、數字和標點）、人名與未知詞、短句、混合片語、低信心及候選缺正解。分別測量完整候選召回率、Top-1、平均排名及順位、誤改率、回退率、推論超時/未完成率、預期校準誤差。驗收由真實逐鍵回放計算，不能僅用模型獨立 benchmark。

擬定釋出門檻（須實測而非已達成）：同音歧義組首選率比 baseline 提升至少 5 個百分點；原本正確的首選被 AI 變錯比例 ≤1%；英文/數字/標點/手動選字/固定詞受破壞 0 件；模型推論 P95 ≤100 ms；鍵盤事件處理 P95 與關閉時相差 ≤2 ms，開關關閉時維持原測試行為，並符合新版多次局部選字規則；warm RSS ≤800 MB、權重及執行環境實測後公布。若 ARM Mac 無法達到延遲目標，縮小選項及 context、調整 CPU 執行緒數、減少判斷時機，再測；不阻塞輸入。冷啟動另記錄，未 ready 直接原引擎。

## 8. 交付與剩餘選擇

建議開發順序為模型品質驗證 → Engine 事件與假模型 → helper 封裝 → SwiftUI 與實機 → DMG。初步預估 6–10 個工程日（未含模型微調、下載發佈基礎設施與跨架構額外測試）。第一階段先以 1–2 日實測決定是否進入完整開發。整體預計 0.4.0 版本，版本由正式進度決定。

使用者已確認純 CPU、利用前後文判斷同音字詞及同一句連續多次局部選字。建議實作方式為尚未確認組字中的局部候選重排與按需下載，模型隨 DMG 或使用時下載的偏好仍待確認。待確認後可執行具體任務、測試和建置，不需更換既有 Rust / Swift 主架構。

## 9. v0.4.0 開發版實作紀錄

- 已整合 Rust 局部選字及鎖定、雙向上下文 snapshot、非同步結果版本驗證與 SwiftUI 開關。開關預設關閉。
- 已封裝 arm64 純 CPU INT8 模型及獨立 EdgeJev helper。由於尚無模型下載發布端點，開發 DMG 先內附模型，安裝後可離線啟用。選擇性下載、移除模型與進度管理保留為後續交付項。
- 使用本機成品 helper 測試 20 組合成同音字詞上下文，在交替候選次序的模擬 baseline 為 15/20，套用保守門檻後為 17/20，2 次正確改選、0 次錯誤改選，P50 約 16.9 ms、P95 約 18.9 ms。此結果不是完整 Rust 引擎的基準，也尚不足以證明正式品質門檻。
- 包裝版 smoke 透過實際注音鍵序、Rust 候選 snapshot、本機 CPU 模型及最終 Rust 套用，驗證「我再試一次」。
- 500 筆開發語料與 300 筆獨立驗收語料的完整品質與長時間能耗驗證尚未完成。v0.4.0 智慧選字標示為實驗功能，對低信心、超時或安全輸入事件採現有詞庫回退。安全欄位辨識依 macOS Secure Event Input 訊號。

## 10. v0.4.1 按需模型下載（使用者確認）

DMG 僅封裝 CPU 局部推論程序。第一次開啟智慧選字才以 URLSession 下載固定版本的公開 INT8 模型壓縮檔（252,036,076 bytes），在設定頁顯示進度，暫存驗證 SHA-256 後解壓至 Application Support 的 Models/laya-multilingual-int8-v1。停用時停止推論並保留權重，移除模型會取消下載、停用 AI 並刪除模型；再次開啟時重新下載。下載/驗證失敗可重試，驗證未完成不啟用推論。遠端來源使用 [Factor 公開模型發佈](https://github.com/cyqlelabs/factor/releases/tag/model-laya-multilingual-int8-v1)，固定壓縮檔與三個解壓檔的雜湊。已通過實際下載、停用保留、刪除、重新下載、取消及成品 CPU 推論測試。
