# QuickInput 開發版驗證

日期：2026-11-08（Asia/Taipei）。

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
| C ABI | Rust 合計 27 項測試通過，包含錯誤請求、NULL、範圍限制、panic 停用及 1,000 次生命週期通過 |
| Swift 橋接 | 15 項可執行檢查通過，包含真實 Rust round-trip、錯誤路徑釋放 buffer、UTF-16 與 client 隔離通過 |
| callback 順序 | commit／deactivate 不同順序與重複呼叫均只送字一次 |
| 鍵盤 layout | 注音鍵盤提供注音 glyph 時，回復宣告的大千式 QWERTY 按鍵；其他 Unicode 仍交還 App |
| Rust 靜態檢查 | cargo fmt、clippy -D warnings 通過 |
| app bundle | release 建置、Info.plist 檢查與 ad hoc 簽章通過 |
| 執行期相依 | 僅系統 framework／library，沒有 Homebrew 或開發目錄 dylib |
| 延遲 | 7,600 次 warm-up 後按鍵處理，p95 0.446 ms、最大 1.203 ms；只量測 Rust 核心 |

## 本機 UI 驗證

已使用實際按鍵在 QuickInput Preview 原生 NSTextView 完成：

- 完整輸出 `使用 Python 開發後端 API`，沒有模式切換或額外換行。
- Down／Down／Enter 可選取原始半形 `g3m/4`，焦點仍在輸入文字欄位。
- 設定視窗新增英文辨識詞彙 `su` 後，下一 token 保留 `su` 原文。
- 設定視窗版面與原生文字輸入畫面已透過 UI 截圖檢查。
- 本機測試視窗的 Cmd+A／Backspace 已驗證，可全選並清除已確認文字。
- 安裝腳本已在隔離的暫存資料夾跑兩次，確認舊版完整備份、新版不混入舊檔，簽章維持有效；未安裝到系統輸入法目錄。

測試視窗使用實際 Rust 核心及 NSTextView，不能代表所有 App 的系統輸入法相容性。浮動候選視窗在視窗截圖中未被完整捕捉，已驗證鍵盤選字及幾何邊界；真實系統輸入法的多螢幕定位仍待人工確認。

## 待使用者啟用後驗證

下列項目尚未測試，不宣稱相容：

- TextEdit、Safari 文字欄位、VS Code 中的系統輸入法例句。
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
