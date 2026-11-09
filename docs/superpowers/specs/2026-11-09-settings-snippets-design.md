# 中文標點與快捷片語設定

使用者已確認：全形採中文標點；實際輸入完整代號時顯示小視窗，按 Tab 確認插入。沿用目前 Rust＋SwiftUI／AppKit 架構及既有 inline 執行方式，完成後重建開發版 DMG 至主要專案的 dist/dmg。

## 本次範圍

- SwiftUI 設定提供標點半形／中文標點、啟用快捷片語、快捷片語新增／編輯／刪除，保留英文辨識詞彙管理。
- 初始設定保持半形，快捷片語初始清單為空。英文與數字固定半形；全英文模式標點也固定半形。
- 一般輸入預設模式、候選外觀、匯入匯出是先前討論的後續可能項目，本次不加入。

## 標點行為

Shift／Option 產生的 literal 標點在混打模式依設定轉換。中文模式包含 ,→，、.→。、!→！、?→？、:→：、;→；、(→（、)→）、[→「、]→」、{→『、}→』、<→〈、>→〉。其他 ASCII 標點轉為 Unicode 對應全形，例如雙引號為 ＂、單引號為 ＇；數字不轉換。設定頁顯示常用對照，避免隱藏規則。

未修飾的注音按鍵、英文識別字內的符號及快捷片語儲存內容保持原文；使用 Option 明確送出標點時適用所選寬度。先確認組字再送標點，只送一次。不自動補成對括號或引號。

## 快捷片語

工程決定：代號區分大小寫，以 ASCII 字母開頭，總長 1–64 字元，後續允許英數、底線與連字號。例：apiurl、sig、user_id。內容為固定 Unicode 純文字，可多行及含 emoji，1–8192 UTF-8 bytes，允許 Tab／換行，拒絕其他控制字元。沒有命令執行、動態變數或英文補全。

- 只比對目前新開始的組字／英文 token 的完整代號；前綴不顯示內容，不從已提交的宿主文字猜測或回刪字元。
- 精確吻合才回傳 snippet_suggestion。提示在游標附近，不搶焦點，顯示代號、內容預覽與「Tab 插入」。Tab 或明確點擊提示內的插入按鈕，將代號替換為完整內容一次。
- Esc 關閉提示。混打保留目前組字，英文保留原始代號文字；下一次新的編輯可以重新比對。
- Enter／Space／模式切換／離開欄位／一般快捷鍵不展開片語，依原有確認行為處理。沒有精確提示時 Tab 維持原本語意；Shift+Tab 不展開。Chinese Down／Up 主動選字時關閉片語提示，避免兩個視窗競爭。
- 混打模式保留既有注音辨識，片語僅在 Tab 明確確認時取代。全英文模式只針對可能形成已設定代號的前綴暫時保留 marked text，以便原子取代；不吻合時立即送回完整原文。不能在已直接送出的普通單字中途開始匹配後綴。空白／Enter／導覽等邊界後可開始新的匹配。
- 已開始的組字使用當時的設定／片語快照；設定變更從下一段組字生效，不突然更動正在打的文字。錯誤與無法寫入時保留既有記憶體 fallback 與錯誤提示。

## 儲存與介面

SQLite 新增 input_preferences 單列與 snippets(trigger PRIMARY KEY, expansion)；沿用共享 cache 與單一背景 writer。管理事件立即回報成功後的 cache；永久寫入錯誤持續顯示。啟動讀取舊資料庫時以 CREATE TABLE IF NOT EXISTS 擴充，不刪除原有英文詞彙或選字記錄。

Rust 新模型 InputPreferences { punctuation_width: half|full, snippets_enabled: bool }、TextSnippet { trigger, expansion }。JSON version 1 增加 get_settings、update_preferences、upsert_snippet、remove_snippet、confirm_snippet 事件；管理回應包含 preferences、snippets；每鍵回應有 snippet_suggestion（可空）。confirm_snippet 帶 trigger，必須仍吻合當前快照及未關閉的提示才可插入，拒絕過期的 UI 點擊。

SwiftUI 使用標點、快捷片語、英文詞庫三個原生分頁，文字編輯支援多行。AppKit 的非啟用提示窗與既有中文候選共用定位邏輯，兩個 IMK／Preview 入口使用同一個面板協調器。所有 UI 在主執行緒，逐鍵路徑不載入資料庫、不做網路、不查詢全域宿主文字。

## 驗收與保留限制

Rust 覆蓋中文標點／英文例外／數字、精確匹配與非前綴補全、英文後綴不觸發、Tab／Shift+Tab／Esc／Space／Enter、快照、持久化、memory fallback、過期確認及既有中英 trace。Swift 以真實 Rust＋NSTextView 驗證替換一次、UTF-16／多行內容、模式、快捷鍵與設定 model CRUD。原生 Preview 驗證 SwiftUI 操作及提示鍵盤路徑，完整重新建置 DMG 並驗證檢查碼。

系統輸入來源不自動安裝或啟用。真實跨 App IMK／多螢幕／Caps Lock 系統攔截、macOS 13 仍保留為待人工驗證；本機 ad hoc DMG 不宣稱已完成公證或公開發行授權交付。
