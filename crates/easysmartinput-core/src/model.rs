use crate::{
    BackupDocument, InputPreferences, PinnedCandidate, PunctuationWidth, TextSnippet, UserPhrase,
};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Modifiers {
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub command: bool,
    #[serde(default)]
    pub control: bool,
    #[serde(default)]
    pub option: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Character,
    /// A digit or punctuation keycap normalized by the host keyboard adapter.
    Literal,
    Space,
    Enter,
    Backspace,
    ForwardDelete,
    Home,
    End,
    Escape,
    Tab,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyStroke {
    pub key: Key,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub modifiers: Modifiers,
}

impl KeyStroke {
    pub fn character(c: char) -> Self {
        Self {
            key: Key::Character,
            text: c.to_string(),
            modifiers: Modifiers::default(),
        }
    }
    pub fn space() -> Self {
        Self::named(Key::Space)
    }
    pub fn named(key: Key) -> Self {
        Self {
            key,
            text: String::new(),
            modifiers: Modifiers::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EngineError(pub String);
impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for EngineError {}
impl From<std::io::Error> for EngineError {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventRequest {
    #[serde(default)]
    pub compact: bool,
    pub version: u32,
    pub event: InputEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InputEvent {
    Key(KeyStroke),
    SelectCandidate {
        index: usize,
    },
    GetAiRequest,
    GetAiTailRequest,
    GetAiBackwardRequest {
        index: usize,
    },
    ApplyAiRanking {
        revision: u64,
        choice: usize,
        probability: f64,
        margin: f64,
    },
    GetAiPunctuationRequest,
    ApplyAiPunctuation {
        revision: u64,
        punctuated: String,
    },
    Commit,
    Reset,
    ToggleInputMode,
    SetInputMode {
        mode: InputMode,
    },
    AddEnglishTerm {
        term: String,
    },
    RemoveEnglishTerm {
        term: String,
    },
    ListEnglishTerms,
    GetSettings,
    FlushUserData,
    GetPreferences,
    SetPinnedCandidate {
        reading: String,
        text: String,
        pinned: bool,
    },
    HighlightCandidate {
        index: usize,
    },
    GetBackup,
    ExportBackup {
        path: String,
    },
    UpdateTypingPreferences {
        domains: u32,
        #[serde(default)]
        ai_candidate_ranking_enabled: Option<bool>,
        punctuation_width: PunctuationWidth,
        emoji_enabled: bool,
        snippets_enabled: bool,
        candidate_page_size: u8,
    },
    ImportBackup {
        path: String,
    },
    UpdatePreferences {
        preferences: InputPreferences,
    },
    UpsertSnippet {
        trigger: String,
        expansion: String,
    },
    RemoveSnippet {
        trigger: String,
    },
    ValidateUserPhrase {
        reading: String,
        text: String,
    },
    SuggestUserPhraseReading {
        text: String,
    },
    UpsertUserPhrase {
        reading: String,
        text: String,
    },
    ReplaceUserPhrase {
        previous: UserPhrase,
        reading: String,
        text: String,
    },
    RemoveUserPhrase {
        reading: String,
        text: String,
    },
    ConfirmSnippet {
        trigger: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    #[default]
    Mixed,
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateKind {
    Chinese,
    Emoji,
    Symbol,
    Raw,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,
    pub kind: CandidateKind,
    pub is_pinned: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SelectionUtf16 {
    pub location: usize,
    pub length: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiRankingRequest {
    pub revision: u64,
    pub left: String,
    pub right: String,
    pub options: Vec<String>,
}

/// 傳送給本機 Core ML 模型進行智慧標點推論的請求。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiPunctuationRequest {
    pub revision: u64,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiSelectionKind {
    Selected,
    Confirmed,
    Retained,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSelectionNotice {
    pub kind: AiSelectionKind,
    pub text: String,
    pub range_utf16: SelectionUtf16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineResponse {
    pub version: u32,
    pub input_mode: InputMode,
    pub handled: bool,
    pub commit_text: Option<String>,
    pub preedit: String,
    pub selection_utf16: SelectionUtf16,
    pub candidates: Vec<Candidate>,
    pub candidates_visible: bool,
    pub selected_index: Option<usize>,
    pub english_terms: Option<Vec<String>>,
    pub preferences: Option<InputPreferences>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_domains: Option<Vec<u8>>,
    pub snippets: Option<Vec<TextSnippet>>,
    pub snippet_suggestion: Option<TextSnippet>,
    pub candidate_reading: Option<String>,
    pub pinned_candidates: Option<Vec<PinnedCandidate>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_phrases: Option<Vec<UserPhrase>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_reading: Option<String>,
    pub backup: Option<BackupDocument>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_ranking_request: Option<AiRankingRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_punctuation_request: Option<AiPunctuationRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_selection_notice: Option<AiSelectionNotice>,
}

impl Default for EngineResponse {
    fn default() -> Self {
        Self {
            version: 1,
            input_mode: InputMode::Mixed,
            handled: false,
            commit_text: None,
            preedit: String::new(),
            selection_utf16: SelectionUtf16::default(),
            candidates: Vec::new(),
            candidates_visible: false,
            selected_index: None,
            english_terms: None,
            preferences: None,
            active_domains: None,
            snippets: None,
            snippet_suggestion: None,
            candidate_reading: None,
            pinned_candidates: None,
            user_phrases: None,
            suggested_reading: None,
            backup: None,
            error: None,
            ai_ranking_request: None,
            ai_punctuation_request: None,
            ai_selection_notice: None,
        }
    }
}

impl EngineResponse {
    pub fn failure(message: impl Into<String>) -> Self {
        Self {
            error: Some(message.into()),
            ..Self::default()
        }
    }
}
