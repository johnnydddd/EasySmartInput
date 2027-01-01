# EasySmartInput for Windows

EasySmartInput Windows 版本採 **Thin TSF Client（x64 + x86）＋ Per-User 常駐宿主（`EasySmartInputHost.exe`）＋ Direct2D 壓克力浮動面板 ＋ Windows 11 Fluent 2 設定介面（WebView2 + Mica）** 架構，與 macOS 共用同一套 Rust 注音／中英混打核心引擎與 21 套專業詞庫。

## 核心架構

- **Per-User 常駐宿主（`EasySmartInputHost.exe`）**：所有 64 位元、32 位元與 AppContainer（Win11 新版記事本、UWP、Edge 沙盒）應用程式共用同一份詞庫快照、SQLite 個人詞庫與每 App 中英模式記憶，透過受使用者 SID 與 AppContainer SDDL 保護的本機 Named Pipe 搭配重疊 I/O 逾時與退避機制通訊，避免阻塞應用程式 UI 執行緒。
- **Thin TSF Client（x64 & x86）**：體積輕巧、不於各宿主進程重複載入引擎；支援組字底線與句中改字粗底線（`ITfDisplayAttributeProvider`）、工作列中／英語言列按鈕（`ITfLangBarItemButton`），並內嵌多解析度品牌 Logo（於 `Win + 空格鍵` 鍵盤配置清單直接顯示 EasySmartInput Logo）。
- **Direct2D + DirectWrite + DWM 四大浮動面板**：圓角 Acrylic 壓克力候選窗（支援垂直單欄、四欄展開、水平排列、彩色 Emoji、自動深淺色與系統強調色、滑鼠懸停與滾輪翻頁）、快捷片語提示窗、AI 選字膠囊與中英模式切換浮動提示。
- **Windows 11 現代化 10 分頁設定 App**：採用 Mica 雲母材質與 WebView2，完整覆蓋一般與快捷鍵、候選字與即時外觀預覽、智慧選字一鍵模型下載管理、標點符號、21 套專業詞庫搜尋、快捷片語、中文詞庫即時驗證、英文詞庫、備份與還原摘要預覽及關於與版本更新檢查，所有調整即時生效。

## 安裝與使用

1. 從 GitHub Releases 或成功的 CI 工作下載 `EasySmartInput-*-windows-x64-preview.msi` 並核對 SHA-256，以系統管理員身分安裝。MSI 同時安裝 64 位元與 32 位元輸入法服務並自動設定 AppContainer 讀取權限，升級與解除安裝採用 Restart Manager `DisableShutdown` 模式，不會強制關閉使用中的應用程式（升級後已開啟中的程式重開或重新登入 Windows 即會換載新版輸入法 DLL）。
2. 到「設定 → 時間與語言 → 語言與地區 → 中文（繁體，台灣）→ 語言選項 → 新增鍵盤」，加入 **EasySmartInput**，再按 `Win + 空格鍵` 切換。
3. 常用操作：
   - **單按 `Shift`**：快速切換「中英混打」與「全英文」模式（不影響 `Shift + 字母／標點`；可在設定中改為 `Caps Lock` 或停用）。
   - **`Ctrl + , / . / ; / ' / [ / ]`**：快速輸出 `，。；、「」` 中文標點。
   - **↑ / ↓**：開啟候選窗；未加聲調的注音（如 `ㄅ`、`ㄨ`）或單獨聲調鍵（`6`/`3`/`4`/`7`）按 **↓** 可直接選出純注音與聲調符號；垂直模式超過一頁按 **→** 展開四欄，滑鼠滾輪翻頁，點星號置頂。
   - **工作列「中／英」圖示**：左鍵切換中英，右鍵開啟「EasySmartInput 設定」。
   - **個人資料位置**：`%LOCALAPPDATA%\EasySmartInput`，與 macOS 使用完全相同的跨平台 JSON 備份格式。

## 本機 AI 智慧選字與標點

開啟開始選單的 **EasySmartInput 設定 → 智慧選字**：

- 可於 **標準版 102M（台灣繁中自訓 MacBERT-Base-TW 雙任務 ONNX INT8，約 196 MB，由 [Hugging Face](https://huggingface.co/sk20220/easysmartinput-macbert-base-zh-tw) 鎖定版本下載）** 與 **進階版 325M（[MacBERT Large TW](https://huggingface.co/sk20220/easysmartinput-macbert-large-zh-tw) 台灣繁中雙任務 ONNX INT8，約 429 MiB）** 之間選擇；「自動」模式預設採用最佳化低優先權 **CPU INT8** 推論（避免動態量化模型於 DirectML 產生跨裝置記憶體拷貝拖慢桌面），亦可依需求手動指定 **DirectML GPU** 或 **僅 CPU**。
- 直接點擊「**下載模型**」即可於背景串流下載、自動核對 SHA-256 並安裝，也支援透過「**從本機 ZIP 匯入…**」離線安裝。
- CI 或自動化環境仍保留 `resources\ai\install-ai-model.ps1` 腳本供命令列批次部署。

## 從原始碼建置（Windows x64 + x86）

需求：Visual Studio 2022 C++ 工具（含 x64 與 x86）、Windows SDK、Rust、Python 3、Node.js 22 / Yarn 與 PowerShell 7.3 以上。先將字典產物解壓至 `resources/dictionaries/generated`：

```powershell
pwsh -NoProfile -File scripts/windows/build.ps1
pwsh -NoProfile -File scripts/windows/package.ps1
```

`build.ps1` 會自動下載並驗證鎖定版本的 ONNX Runtime、DirectML 與 Microsoft WebView2 SDK，建置 Rust `EasySmartInputHost.exe`、設定介面單檔、x64 完整元件與 x86 Thin TSF DLL；`package.ps1` 會使用 WiX 6 封裝版本化雙架構 MSI。
