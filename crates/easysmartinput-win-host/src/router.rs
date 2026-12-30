//! Per-User 常駐宿主核心路由器。
//!
//! 集中管理所有活躍輸入會話，共用唯讀詞庫與 SQLite 個人化資料，
//! 並負責每個應用程式的中英模式記憶、四欄候選狀態機與顯示投影。

use crate::protocol::{CandidateCommand, HostRequest, HostResponse, ProjectedDisplay};
use easysmartinput_core::{
    project_display_response, CandidateDigitAction, CandidateKind, CandidateNavigator, Engine,
    EngineConfig, EngineError, EngineResponse, InputEvent, InputMode, Key, KeyStroke,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Instant,
};

/// 單一使用者同時保留的最大會話數；超過時優先回收最久未活躍的會話。
const MAX_SESSIONS: usize = 64;

struct SessionEntry {
    engine: Engine,
    navigator: CandidateNavigator,
    app_id: Option<String>,
    last_response: EngineResponse,
    last_used: Instant,
}

impl SessionEntry {
    fn new(config: EngineConfig, app_id: Option<String>) -> Result<Self, EngineError> {
        let mut engine = Engine::new(config)?;
        let initial = engine.handle(InputEvent::GetPreferences);
        Ok(Self {
            engine,
            navigator: CandidateNavigator::new(),
            app_id,
            last_response: initial,
            last_used: Instant::now(),
        })
    }
}

/// 管理所有 Windows TSF 會話與跨視窗狀態的核心路由器。
pub struct SessionRouter {
    resource_dir: PathBuf,
    user_data_dir: PathBuf,
    next_session_id: u64,
    sessions: HashMap<u64, SessionEntry>,
    /// 依小寫正規化後的應用程式執行檔名記憶上次使用的中英模式。
    app_modes: HashMap<String, InputMode>,
    /// 供未開會話的設定查詢與更新共用的控制引擎。
    control_engine: Engine,
    shutdown_requested: bool,
}

impl SessionRouter {
    /// 建立路由器並立即載入共用詞庫與個人化資料庫。
    pub fn new(resource_dir: PathBuf, user_data_dir: PathBuf) -> Result<Self, EngineError> {
        let control_engine = Engine::new(EngineConfig {
            resource_dir: resource_dir.clone(),
            user_data_dir: user_data_dir.clone(),
        })?;
        Ok(Self {
            resource_dir,
            user_data_dir,
            next_session_id: 1,
            sessions: HashMap::new(),
            app_modes: HashMap::new(),
            control_engine,
            shutdown_requested: false,
        })
    }

    /// 回報是否已收到優雅關閉請求。
    pub fn shutdown_requested(&self) -> bool {
        self.shutdown_requested
    }

    /// 目前活躍會話數量。
    pub fn active_sessions(&self) -> usize {
        self.sessions.len()
    }

    /// 處理單筆 IPC 請求並產生回應。
    pub fn dispatch(&mut self, request: HostRequest) -> HostResponse {
        match request {
            HostRequest::Ping => HostResponse::Pong {
                protocol_version: crate::protocol::PROTOCOL_VERSION,
                active_sessions: self.sessions.len(),
            },
            HostRequest::OpenSession { app_id } => self.open_session(app_id),
            HostRequest::CloseSession { session_id } => {
                self.sessions.remove(&session_id);
                HostResponse::Ack
            }
            HostRequest::FocusApp { session_id, app_id } => self.focus_app(session_id, app_id),
            HostRequest::HandleEvent {
                session_id,
                event,
                compact,
            } => self.handle_event(session_id, event, compact),
            HostRequest::Candidate {
                session_id,
                command,
            } => self.handle_candidate(session_id, command),
            HostRequest::GetSettings => HostResponse::Settings {
                response: Box::new(self.control_engine.handle(InputEvent::GetSettings)),
            },
            HostRequest::UpdatePreferences { preferences } => {
                let response = self
                    .control_engine
                    .handle(InputEvent::UpdatePreferences { preferences });
                let _ = self.control_engine.handle(InputEvent::FlushUserData);
                HostResponse::Settings {
                    response: Box::new(response),
                }
            }
            HostRequest::Shutdown => {
                self.shutdown_requested = true;
                let _ = self.control_engine.handle(InputEvent::FlushUserData);
                HostResponse::Ack
            }
        }
    }

    fn normalize_app_id(app_id: Option<String>) -> Option<String> {
        app_id
            .map(|raw| raw.trim().to_ascii_lowercase())
            .filter(|name| !name.is_empty())
    }

    fn evict_if_full(&mut self) {
        if self.sessions.len() < MAX_SESSIONS {
            return;
        }
        if let Some((&oldest_id, _)) = self
            .sessions
            .iter()
            .min_by_key(|(_, entry)| entry.last_used)
        {
            self.sessions.remove(&oldest_id);
        }
    }

    fn open_session(&mut self, app_id: Option<String>) -> HostResponse {
        self.evict_if_full();
        let normalized = Self::normalize_app_id(app_id);
        let config = EngineConfig {
            resource_dir: self.resource_dir.clone(),
            user_data_dir: self.user_data_dir.clone(),
        };
        let mut entry = match SessionEntry::new(config, normalized.clone()) {
            Ok(entry) => entry,
            Err(error) => {
                return HostResponse::Error {
                    message: error.to_string(),
                }
            }
        };

        let prefs = entry.last_response.preferences.unwrap_or_default();
        let mut input_mode = entry.last_response.input_mode;
        if prefs.remember_mode_per_app {
            if let Some(app) = normalized.as_deref() {
                if let Some(&remembered) = self.app_modes.get(app) {
                    if remembered != input_mode {
                        let switched = entry
                            .engine
                            .handle(InputEvent::SetInputMode { mode: remembered });
                        input_mode = switched.input_mode;
                        entry.last_response = switched;
                    }
                }
            }
        }

        let session_id = self.next_session_id;
        self.next_session_id = self.next_session_id.wrapping_add(1).max(1);
        self.sessions.insert(session_id, entry);
        HostResponse::SessionOpened {
            session_id,
            input_mode,
            preferences: prefs,
        }
    }

    fn focus_app(&mut self, session_id: u64, app_id: Option<String>) -> HostResponse {
        let normalized = Self::normalize_app_id(app_id);
        let remembered = normalized
            .as_deref()
            .and_then(|app| self.app_modes.get(app).copied());
        let Some(entry) = self.sessions.get_mut(&session_id) else {
            return HostResponse::Error {
                message: "找不到指定的輸入會話".into(),
            };
        };
        entry.last_used = Instant::now();
        entry.app_id = normalized;
        let prefs = entry
            .engine
            .handle(InputEvent::GetPreferences)
            .preferences
            .unwrap_or_default();
        let response = if prefs.remember_mode_per_app {
            if let Some(mode) = remembered {
                entry.engine.handle(InputEvent::SetInputMode { mode })
            } else {
                entry.engine.handle(InputEvent::GetPreferences)
            }
        } else {
            entry.engine.handle(InputEvent::GetPreferences)
        };
        Self::finalize_state(session_id, entry, response, InputMode::Mixed, None, false)
    }

    fn handle_event(&mut self, session_id: u64, event: InputEvent, compact: bool) -> HostResponse {
        let Some(entry) = self.sessions.get_mut(&session_id) else {
            return HostResponse::Error {
                message: "找不到指定的輸入會話".into(),
            };
        };
        entry.last_used = Instant::now();

        let previous_mode = entry.last_response.input_mode;
        let snippet_expansion = match &event {
            InputEvent::ConfirmSnippet { .. } => entry
                .last_response
                .snippet_suggestion
                .as_ref()
                .map(|s| s.expansion.clone()),
            InputEvent::Key(stroke) if stroke.key == Key::Tab && !stroke.modifiers.shift => entry
                .last_response
                .snippet_suggestion
                .as_ref()
                .map(|s| s.expansion.clone()),
            _ => None,
        };
        let selected_index = match &event {
            InputEvent::SelectCandidate { index } => Some(*index),
            _ if entry.last_response.candidates_visible => entry.last_response.selected_index,
            _ => None,
        };
        let is_raw_candidate = selected_index
            .and_then(|idx| entry.last_response.candidates.get(idx))
            .is_some_and(|candidate| candidate.kind == CandidateKind::Raw);
        let is_mode_toggle = matches!(
            event,
            InputEvent::ToggleInputMode | InputEvent::SetInputMode { .. }
        );

        let response = entry.engine.handle_request(event, compact);
        let prefs = response
            .preferences
            .or(entry.last_response.preferences)
            .unwrap_or_default();

        if is_mode_toggle && response.handled && prefs.remember_mode_per_app {
            if let Some(app) = entry.app_id.clone() {
                self.app_modes.insert(app, response.input_mode);
            }
        }

        Self::finalize_state(
            session_id,
            entry,
            response,
            previous_mode,
            snippet_expansion.as_deref(),
            is_raw_candidate,
        )
    }

    fn handle_candidate(&mut self, session_id: u64, command: CandidateCommand) -> HostResponse {
        let Some(entry) = self.sessions.get_mut(&session_id) else {
            return HostResponse::Error {
                message: "找不到指定的輸入會話".into(),
            };
        };
        entry.last_used = Instant::now();

        let previous_mode = entry.last_response.input_mode;
        let prefs = entry.last_response.preferences.unwrap_or_default();
        let rows = usize::from(prefs.candidate_page_size).clamp(3, 12);
        let orientation = prefs.candidate_orientation;
        let count = entry.last_response.candidates.len();
        let selected = entry.last_response.selected_index.unwrap_or(0);

        if count == 0 || !entry.last_response.candidates_visible {
            return Self::finalize_state(
                session_id,
                entry,
                entry.last_response.clone(),
                previous_mode,
                None,
                false,
            );
        }

        let mapped_event = match command {
            CandidateCommand::Cancel => Some(InputEvent::Key(KeyStroke::named(Key::Escape))),
            CandidateCommand::ToggleExpand => {
                entry.navigator.toggle_expand(count, rows, orientation);
                Some(InputEvent::HighlightCandidate {
                    index: selected.min(count - 1),
                })
            }
            CandidateCommand::Page { forward } => {
                let step = entry.navigator.page_size(rows, orientation);
                let target = if forward {
                    (selected + step).min(count - 1)
                } else {
                    selected.saturating_sub(step)
                };
                Some(InputEvent::HighlightCandidate { index: target })
            }
            CandidateCommand::Select { index } => {
                if index < count {
                    Some(InputEvent::SelectCandidate { index })
                } else {
                    None
                }
            }
            CandidateCommand::Highlight { index } => {
                if index < count {
                    Some(InputEvent::HighlightCandidate { index })
                } else {
                    None
                }
            }
            CandidateCommand::TogglePin { index } => {
                let reading = entry
                    .last_response
                    .candidate_reading
                    .clone()
                    .unwrap_or_default();
                entry.last_response.candidates.get(index).map(|candidate| {
                    InputEvent::SetPinnedCandidate {
                        reading,
                        text: candidate.text.clone(),
                        pinned: !candidate.is_pinned,
                    }
                })
            }
            CandidateCommand::Digit { digit } => {
                match CandidateNavigator::digit_action(digit, count, selected, rows) {
                    CandidateDigitAction::Select(target) => {
                        Some(InputEvent::SelectCandidate { index: target })
                    }
                    CandidateDigitAction::ConsumeNoop => Some(InputEvent::HighlightCandidate {
                        index: selected.min(count - 1),
                    }),
                }
            }
            CandidateCommand::NavigateKey { key, shift } => entry
                .navigator
                .route_navigation_key(key, shift, count, selected, rows, orientation)
                .or_else(|| {
                    let mut stroke = KeyStroke::named(key);
                    stroke.modifiers.shift = shift;
                    Some(InputEvent::Key(stroke))
                }),
        };

        let Some(event) = mapped_event else {
            return Self::finalize_state(
                session_id,
                entry,
                entry.last_response.clone(),
                previous_mode,
                None,
                false,
            );
        };

        let is_raw = match &event {
            InputEvent::SelectCandidate { index } => entry
                .last_response
                .candidates
                .get(*index)
                .is_some_and(|candidate| candidate.kind == CandidateKind::Raw),
            _ => false,
        };
        let response = entry.engine.handle_request(event, true);
        Self::finalize_state(session_id, entry, response, previous_mode, None, is_raw)
    }

    fn finalize_state(
        session_id: u64,
        entry: &mut SessionEntry,
        mut response: EngineResponse,
        commit_mode: InputMode,
        snippet_expansion: Option<&str>,
        is_raw_candidate: bool,
    ) -> HostResponse {
        if response.preferences.is_none() {
            response.preferences = entry.last_response.preferences;
        }
        let orientation = response
            .preferences
            .unwrap_or_default()
            .candidate_orientation;
        entry
            .navigator
            .sync(response.candidates_visible, orientation);

        let projected =
            project_display_response(&response, commit_mode, snippet_expansion, is_raw_candidate);
        let display = ProjectedDisplay {
            preedit: projected.preedit,
            selection_utf16: projected.selection_utf16,
            commit_text: projected.commit_text,
            ai_selection_notice: projected.ai_selection_notice,
        };
        let candidate_columns = entry.navigator.columns(orientation);
        let expanded_candidates = entry.navigator.is_expanded();
        entry.last_response = response.clone();

        HostResponse::State {
            session_id,
            response: Box::new(response),
            display,
            candidate_columns,
            expanded_candidates,
        }
    }
}

struct Envelope {
    request: HostRequest,
    reply: mpsc::SyncSender<HostResponse>,
}

/// 可安全跨執行緒複製的常駐宿主派發控制柄（Actor 模式）。
///
/// 因底層 `chewing::editor::Editor` 屬單執行緒物件，所有引擎與會話皆固定駐留於
/// 專屬執行緒內，各 IPC 連線執行緒透過此控制柄進行無鎖通道通訊。
#[derive(Clone)]
pub struct HostHandle {
    tx: mpsc::Sender<Envelope>,
}

impl HostHandle {
    /// 送出單筆請求並同步等待回應。
    pub fn send(&self, request: HostRequest) -> HostResponse {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if self
            .tx
            .send(Envelope {
                request,
                reply: reply_tx,
            })
            .is_err()
        {
            return HostResponse::Error {
                message: "常駐宿主引擎已停止運作".into(),
            };
        }
        reply_rx.recv().unwrap_or_else(|_| HostResponse::Error {
            message: "常駐宿主未回傳回應".into(),
        })
    }
}

/// 持有單一專屬引擎執行緒的常駐宿主執行體。
pub struct HostActor {
    handle: HostHandle,
    worker: Option<JoinHandle<()>>,
}

impl HostActor {
    /// 啟動專屬引擎執行緒並完成詞庫與資料庫初始化。
    pub fn spawn(resource_dir: PathBuf, user_data_dir: PathBuf) -> Result<Self, EngineError> {
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), EngineError>>(1);
        let (tx, rx) = mpsc::channel::<Envelope>();

        let worker = thread::Builder::new()
            .name("esi-engine-actor".into())
            .spawn(move || {
                let mut router = match SessionRouter::new(resource_dir, user_data_dir) {
                    Ok(router) => {
                        let _ = ready_tx.send(Ok(()));
                        router
                    }
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                        return;
                    }
                };
                while let Ok(envelope) = rx.recv() {
                    let response = router.dispatch(envelope.request);
                    let should_stop = router.shutdown_requested();
                    let _ = envelope.reply.send(response);
                    if should_stop {
                        break;
                    }
                }
            })
            .map_err(|error| EngineError(error.to_string()))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                handle: HostHandle { tx },
                worker: Some(worker),
            }),
            Ok(Err(error)) => {
                let _ = worker.join();
                Err(error)
            }
            Err(_) => {
                let _ = worker.join();
                Err(EngineError("常駐宿主引擎初始化中斷".into()))
            }
        }
    }

    /// 取得可跨執行緒共享的控制柄。
    pub fn handle(&self) -> HostHandle {
        self.handle.clone()
    }
}

impl Drop for HostActor {
    fn drop(&mut self) {
        let _ = self.handle.send(HostRequest::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn make_router() -> (SessionRouter, tempfile::TempDir) {
        let temp = tempfile::tempdir().unwrap();
        let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources");
        let router = SessionRouter::new(resources, temp.path().to_owned()).unwrap();
        (router, temp)
    }

    #[test]
    fn isolates_sessions_and_remembers_mode_per_app() {
        let (mut router, _temp) = make_router();

        // 為 Windows Terminal 開啟會話並切換至英文模式
        let HostResponse::SessionOpened {
            session_id: term_id,
            input_mode,
            ..
        } = router.dispatch(HostRequest::OpenSession {
            app_id: Some("WindowsTerminal.exe".into()),
        })
        else {
            panic!("預期 SessionOpened");
        };
        assert_eq!(input_mode, InputMode::Mixed);

        let HostResponse::State { response, .. } = router.dispatch(HostRequest::HandleEvent {
            session_id: term_id,
            event: InputEvent::ToggleInputMode,
            compact: true,
        }) else {
            panic!("預期 State");
        };
        assert_eq!(response.input_mode, InputMode::English);

        // 另開記事本會話仍維持預設中英混打
        let HostResponse::SessionOpened {
            session_id: notepad_id,
            input_mode: notepad_mode,
            ..
        } = router.dispatch(HostRequest::OpenSession {
            app_id: Some("Notepad.exe".into()),
        })
        else {
            panic!("預期 SessionOpened");
        };
        assert_eq!(notepad_mode, InputMode::Mixed);

        // 再開新的 Windows Terminal 會話會自動恢復英文模式（不分大小寫）
        let HostResponse::SessionOpened {
            input_mode: reopened_mode,
            ..
        } = router.dispatch(HostRequest::OpenSession {
            app_id: Some("windowsterminal.exe".into()),
        })
        else {
            panic!("預期 SessionOpened");
        };
        assert_eq!(reopened_mode, InputMode::English);

        // 在記事本輸入混打文字，投影層自動補上中英間距
        for ch in "g3m/4API".chars() {
            router.dispatch(HostRequest::HandleEvent {
                session_id: notepad_id,
                event: InputEvent::Key(KeyStroke::character(ch)),
                compact: true,
            });
        }
        let HostResponse::State { display, .. } = router.dispatch(HostRequest::HandleEvent {
            session_id: notepad_id,
            event: InputEvent::Key(KeyStroke::named(Key::Enter)),
            compact: true,
        }) else {
            panic!("預期 State");
        };
        assert_eq!(display.commit_text.as_deref(), Some("使用 API"));
    }

    #[test]
    fn handles_candidate_four_column_navigation_via_router() {
        let (mut router, _temp) = make_router();
        let HostResponse::SessionOpened { session_id, .. } =
            router.dispatch(HostRequest::OpenSession { app_id: None })
        else {
            panic!("預期 SessionOpened");
        };
        for ch in "u4".chars() {
            router.dispatch(HostRequest::HandleEvent {
                session_id,
                event: InputEvent::Key(KeyStroke::character(ch)),
                compact: true,
            });
        }
        let HostResponse::State { response, .. } = router.dispatch(HostRequest::HandleEvent {
            session_id,
            event: InputEvent::Key(KeyStroke::named(Key::Down)),
            compact: true,
        }) else {
            panic!("預期 State");
        };
        assert!(response.candidates_visible);

        // 按右鍵展開四欄
        let HostResponse::State {
            candidate_columns,
            expanded_candidates,
            ..
        } = router.dispatch(HostRequest::Candidate {
            session_id,
            command: CandidateCommand::NavigateKey {
                key: Key::Right,
                shift: false,
            },
        })
        else {
            panic!("預期 State");
        };
        assert!(expanded_candidates);
        assert_eq!(candidate_columns, 4);
    }
}
