//! Thin TSF Client、設定介面與 Per-User 常駐宿主之間的 IPC 協定定義。

use easysmartinput_core::{
    AiSelectionNotice, EngineResponse, InputEvent, InputMode, InputPreferences, Key, SelectionUtf16,
};
use serde::{Deserialize, Serialize};

/// 目前 IPC 協定版本。
pub const PROTOCOL_VERSION: u32 = 1;

/// 候選窗操作指令，統一由常駐宿主透過 `CandidateNavigator` 計算狀態。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CandidateCommand {
    /// 以目前頁面的方向鍵或翻頁鍵進行導覽（含四欄展開與收合）。
    NavigateKey {
        key: Key,
        #[serde(default)]
        shift: bool,
    },
    /// 按下 1–9 數字鍵選取目前欄的候選詞（空號會安全消耗）。
    Digit { digit: usize },
    /// 滑鼠點擊或宿主 UIElement 要求選取指定絕對索引。
    Select { index: usize },
    /// 滑鼠移動或宿主 UIElement 要求高亮指定絕對索引。
    Highlight { index: usize },
    /// 切換指定絕對索引候選詞的置頂狀態。
    TogglePin { index: usize },
    /// 切換四欄展開／收合。
    ToggleExpand,
    /// 向上或向下翻頁（單欄翻 1 欄、四欄翻 4 欄）。
    Page { forward: bool },
    /// 關閉候選窗。
    Cancel,
}

/// 由 TSF Client 或設定 App 送往常駐宿主的請求。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HostRequest {
    /// 連線存活與版本檢查。
    Ping,
    /// 為指定 TSF Context 開啟會話，並依 `app_id` 恢復對應的中英模式。
    OpenSession {
        #[serde(default)]
        app_id: Option<String>,
    },
    /// 關閉並回收指定會話。
    CloseSession { session_id: u64 },
    /// 更新會話對應的前景應用程式名稱（切換視窗時恢復每 App 模式記憶）。
    FocusApp {
        session_id: u64,
        #[serde(default)]
        app_id: Option<String>,
    },
    /// 送出標準引擎事件（按鍵、AI 查詢／套用、送出、重設、切換模式等）。
    HandleEvent {
        session_id: u64,
        event: InputEvent,
        #[serde(default = "default_true")]
        compact: bool,
    },
    /// 處理候選窗導覽、四欄展開與 1–9 數字鍵。
    Candidate {
        session_id: u64,
        command: CandidateCommand,
    },
    /// 讀取最新完整偏好與個人化設定（不需建立輸入會話）。
    GetSettings,
    /// 更新完整偏好設定並立即套用至所有後續組字。
    UpdatePreferences { preferences: InputPreferences },
    /// 請求常駐宿主優雅關閉（供 MSI 升級或測試回收使用）。
    Shutdown,
}

fn default_true() -> bool {
    true
}

/// 已套用中英間距投影的組字與送字顯示狀態，可直接回寫 TSF 與浮動介面。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectedDisplay {
    pub preedit: String,
    pub selection_utf16: SelectionUtf16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_selection_notice: Option<AiSelectionNotice>,
}

/// 常駐宿主回傳給 TSF Client 或設定 App 的回應。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostResponse {
    /// 健康檢查回應。
    Pong {
        protocol_version: u32,
        active_sessions: usize,
    },
    /// 會話已開啟。
    SessionOpened {
        session_id: u64,
        input_mode: InputMode,
        preferences: InputPreferences,
    },
    /// 單純確認成功（如關閉會話、開始關閉宿主）。
    Ack,
    /// 引擎處理後的完整回應與投影顯示資料。
    State {
        session_id: u64,
        response: Box<EngineResponse>,
        display: ProjectedDisplay,
        candidate_columns: usize,
        expanded_candidates: bool,
    },
    /// 系統設定與個人資料回應。
    Settings { response: Box<EngineResponse> },
    /// 請求失敗錯誤訊息。
    Error { message: String },
}
