use crate::traditional::{is_traditional_candidate, traditional_fallback};
use crate::*;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

pub struct EngineConfig {
    pub resource_dir: PathBuf,
    pub user_data_dir: PathBuf,
}

mod ai;
mod buffer;
mod candidates;
mod editor;
mod keys;
mod numbers;
pub(crate) mod punctuation;
mod segments;
mod token;
mod user_dictionary;
pub use punctuation::{accepts_ai_punctuation, is_valid_ai_punctuation};
use segments::system_english_words;
struct SharedResources {
    root: PathBuf,
    domains: OnceLock<Option<suggestions::Domains>>,
    reading_index: OnceLock<Option<ReadingIndex>>,
    base_terms: HashSet<String>,
    ai_phrase_characters: HashSet<char>,
    technical_words: HashSet<String>,
}

impl SharedResources {
    fn open(directory: &Path) -> Result<Arc<Self>, EngineError> {
        // All active IMK sessions normally share a single signed bundle.
        static LAST: OnceLock<std::sync::Mutex<Option<Arc<SharedResources>>>> = OnceLock::new();
        let root = directory.canonicalize()?;
        let mut cached = LAST
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(previous) = cached.as_ref().filter(|r| r.root == root) {
            return Ok(previous.clone());
        }
        let text = std::fs::read_to_string(root.join("english-terms.txt"))?;
        let terms: HashSet<String> = text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .map(str::to_ascii_lowercase)
            .collect();
        let ai_phrase_characters =
            std::fs::read_to_string(root.join("dictionaries/generated/ai-phrase-characters.txt"))
                .unwrap_or_default()
                .chars()
                .filter(|character| is_han(*character))
                .collect();
        let technical_words = std::fs::read_to_string(root.join("dictionaries/developer.csv"))
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once(',').map(|(word, _)| word))
            .filter(|word| word.chars().count() >= 2)
            .map(str::to_owned)
            .collect();
        let resources = Arc::new(Self {
            root,
            domains: OnceLock::new(),
            reading_index: OnceLock::new(),
            base_terms: terms,
            ai_phrase_characters,
            technical_words,
        });
        *cached = Some(resources.clone());
        Ok(resources)
    }

    fn domains(&self) -> Option<&suggestions::Domains> {
        self.domains
            .get_or_init(|| suggestions::Domains::open(&self.root))
            .as_ref()
    }

    /// 懶載入漢字轉標準注音的反向查詢索引，僅在個人中文詞庫查詢讀音時初始化。
    fn reading_index(&self) -> Option<&ReadingIndex> {
        self.reading_index
            .get_or_init(|| ReadingIndex::open(&self.root).ok())
            .as_ref()
    }
}

pub struct Engine {
    compact_response: bool,
    backend: ChewingBackend,
    resources: Arc<SharedResources>,
    buffer: buffer::CompositionBuffer,
    editor: editor::InlineEditor,
    segments: segments::MixedSegmenter,
    ai: ai::AiRankingState,
    punctuation: punctuation::SmartPunctuation,
    token: token::TokenSnapshot,
    store: UserStore,
    context: String,
    input_mode: InputMode,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Result<Self, EngineError> {
        let _ = is_traditional_candidate("");
        let _ = system_english_words();
        let backend = ChewingBackend::open(&config.resource_dir, &config.user_data_dir)?;
        let resources = SharedResources::open(&config.resource_dir)?;
        let store = UserStore::open_or_memory(&config.user_data_dir.join("user.sqlite3"));
        Ok(Self {
            compact_response: false,
            backend,
            resources,
            buffer: Default::default(),
            editor: Default::default(),
            segments: Default::default(),
            ai: Default::default(),
            punctuation: Default::default(),
            token: token::TokenSnapshot {
                snippet_start_allowed: true,
                ..Default::default()
            },
            store,
            context: String::new(),
            input_mode: InputMode::Mixed,
        })
    }

    pub fn handle(&mut self, event: InputEvent) -> EngineResponse {
        self.handle_request(event, false)
    }

    pub fn handle_request(&mut self, event: InputEvent, compact: bool) -> EngineResponse {
        self.compact_response = compact;
        if matches!(&event, InputEvent::SetInputMode { mode } if *mode == self.input_mode) {
            return self.response(true, None);
        }
        if !matches!(
            &event,
            InputEvent::GetSettings
                | InputEvent::GetPreferences
                | InputEvent::GetBackup
                | InputEvent::ListEnglishTerms
                | InputEvent::ValidateUserPhrase { .. }
                | InputEvent::SuggestUserPhraseReading { .. }
                | InputEvent::GetAiRequest
                | InputEvent::GetAiTailRequest
                | InputEvent::GetAiBackwardRequest { .. }
                | InputEvent::ApplyAiRanking { .. }
                | InputEvent::GetAiPunctuationRequest
                | InputEvent::ApplyAiPunctuation { .. }
        ) {
            self.ai.revision = self.ai.revision.wrapping_add(1);
            self.ai.request = None;
            self.ai.punctuation_request = None;
        }
        match event {
            InputEvent::GetAiRequest => self.prepare_ai_request(ai::Review::Context),
            InputEvent::GetAiTailRequest => self.prepare_ai_request(ai::Review::Tail),
            InputEvent::GetAiBackwardRequest { index } => {
                self.prepare_ai_request(ai::Review::Backward(index))
            }
            InputEvent::ApplyAiRanking {
                revision,
                choice,
                probability,
                margin,
            } => self.apply_ai_choice(revision, choice, probability, margin),
            InputEvent::GetAiPunctuationRequest => self.prepare_ai_punctuation_request(),
            InputEvent::ApplyAiPunctuation {
                revision,
                punctuated,
            } => self.apply_ai_punctuation(revision, punctuated),
            InputEvent::Reset => {
                self.punctuation.closing.clear();
                self.context.clear();
                self.clear();
                self.response(true, None)
            }
            InputEvent::Commit => {
                self.punctuation.closing.clear();
                let response = self.commit(false, true);
                self.token.snippet_start_allowed = true;
                response
            }
            InputEvent::ToggleInputMode => {
                let mode = match self.input_mode {
                    InputMode::Mixed => InputMode::English,
                    InputMode::English => InputMode::Mixed,
                };
                self.set_input_mode(mode)
            }
            InputEvent::SetInputMode { mode } => self.set_input_mode(mode),
            InputEvent::SelectCandidate { index } => {
                if index >= self.buffer.state.candidates.len() {
                    let mut r = self.response(true, None);
                    r.error = Some("Candidate index is out of range".into());
                    return r;
                }
                self.choose_candidate(index)
            }
            InputEvent::Key(key) => self.key(key),
            InputEvent::ListEnglishTerms => {
                let mut r = self.response(true, None);
                r.english_terms = self.store.english_terms().ok();
                r
            }
            InputEvent::GetSettings => self.settings_response(self.store.refresh_external().err()),
            InputEvent::FlushUserData => self.settings_response(self.store.flush().err()),
            InputEvent::GetPreferences => {
                let mut response = self.response(true, None);
                match self.store.refresh_external() {
                    Ok(()) => response.preferences = Some(self.store.preferences()),
                    Err(error) => response.error = Some(error.to_string()),
                }
                response
            }
            InputEvent::GetBackup => {
                let mut response = self.response(true, None);
                match self
                    .store
                    .refresh_external()
                    .and_then(|()| self.store.backup())
                {
                    Ok(document) => response.backup = Some(document),
                    Err(error) => response.error = Some(error.to_string()),
                }
                response
            }
            InputEvent::ExportBackup { path } => {
                let result = self
                    .store
                    .refresh_external()
                    .and_then(|()| self.store.backup())
                    .and_then(|document| document.write_new(Path::new(&path)));
                self.settings_response(result.err())
            }
            InputEvent::UpdateTypingPreferences {
                domains,
                ai_candidate_ranking_enabled,
                punctuation_width,
                emoji_enabled,
                snippets_enabled,
                candidate_page_size,
            } => {
                let result = self.store.refresh_external().and_then(|()| {
                    if domains >> 21 != 0 {
                        return Err(EngineError("詞庫設定超出範圍".into()));
                    }
                    let mut preferences = self.store.preferences();
                    preferences.software_terms = domains & 1 != 0;
                    preferences.finance_terms = domains & 2 != 0;
                    preferences.medical_terms = domains & 4 != 0;
                    preferences.legal_terms = domains & 8 != 0;
                    preferences.additional_domains =
                        (preferences.additional_domains & !0x1ffff) | u64::from(domains >> 4);
                    preferences.punctuation_width = punctuation_width;
                    preferences.emoji_enabled = emoji_enabled;
                    preferences.snippets_enabled = snippets_enabled;
                    preferences.candidate_page_size = candidate_page_size;
                    if let Some(enabled) = ai_candidate_ranking_enabled {
                        preferences.ai_candidate_ranking_enabled = enabled;
                    }
                    self.store.update_preferences(preferences)
                });
                self.settings_response(result.err())
            }
            InputEvent::ImportBackup { path } => {
                let result = BackupDocument::read(Path::new(&path))
                    .and_then(|document| self.store.restore(document));
                self.settings_response(result.err())
            }
            InputEvent::SetPinnedCandidate {
                reading,
                text,
                pinned,
            } => self.set_pinned_candidate(reading, text, pinned),
            InputEvent::HighlightCandidate { index } => {
                if !self.buffer.state.candidates_visible
                    || index >= self.buffer.state.candidates.len()
                {
                    return self.response(false, None);
                }
                self.buffer.state.selected_index = Some(index);
                self.response(true, None)
            }
            InputEvent::UpdatePreferences { preferences } => {
                let result = self.store.update_preferences(preferences);
                self.settings_response(result.err())
            }
            InputEvent::ValidateUserPhrase { reading, text } => {
                let mut result = self.response(true, None);
                result.error = UserPhrase::new(&reading, text)
                    .err()
                    .map(|error| error.to_string());
                result
            }
            InputEvent::SuggestUserPhraseReading { text } => {
                let mut result = self.response(true, None);
                result.suggested_reading = self
                    .resources
                    .reading_index()
                    .and_then(|index| index.suggest_reading(&text));
                result
            }
            InputEvent::UpsertUserPhrase { reading, text } => {
                let result = self.store.upsert_user_phrase(UserPhrase { reading, text });
                self.settings_response(result.err())
            }
            InputEvent::ReplaceUserPhrase {
                previous,
                reading,
                text,
            } => {
                let result = self
                    .store
                    .save_user_phrase(Some(previous), UserPhrase { reading, text });
                self.settings_response(result.err())
            }
            InputEvent::RemoveUserPhrase { reading, text } => {
                let result = self.store.remove_user_phrase(UserPhrase { reading, text });
                self.settings_response(result.err())
            }
            InputEvent::UpsertSnippet { trigger, expansion } => {
                let result = self
                    .store
                    .upsert_snippet(TextSnippet { trigger, expansion });
                self.settings_response(result.err())
            }
            InputEvent::RemoveSnippet { trigger } => {
                let result = self.store.remove_snippet(&trigger);
                self.settings_response(result.err())
            }
            InputEvent::ConfirmSnippet { trigger } => self.confirm_snippet(&trigger),
            InputEvent::AddEnglishTerm { term } => {
                let result = self.store.add_english_term(&term);
                let mut r = self.response(true, None);
                if let Err(e) = result {
                    r.error = Some(e.to_string());
                } else {
                    r.english_terms = self.store.english_terms().ok();
                }
                r
            }
            InputEvent::RemoveEnglishTerm { term } => {
                let result = self.store.remove_english_term(&term);
                let mut r = self.response(true, None);
                if let Err(e) = result {
                    r.error = Some(e.to_string());
                } else {
                    r.english_terms = self.store.english_terms().ok();
                }
                r
            }
        }
    }

    fn response(&self, handled: bool, commit: Option<String>) -> EngineResponse {
        let mut response = EngineResponse {
            handled,
            input_mode: self.input_mode,
            commit_text: commit,
            preferences: Some(self.store.preferences()),
            error: self
                .buffer
                .state
                .error
                .clone()
                .or_else(|| self.store.error()),
            ..if self.compact_response && !self.buffer.state.candidates_visible {
                EngineResponse {
                    preedit: self.buffer.state.preedit.clone(),
                    selection_utf16: self.buffer.state.selection_utf16.clone(),
                    snippet_suggestion: self.buffer.state.snippet_suggestion.clone(),
                    ..EngineResponse::default()
                }
            } else {
                self.buffer.state.clone()
            }
        };
        // Mark the actual character or candidate word instead of sending a
        // zero-width caret, which many IMK clients hide during composition.
        if let Some(range) = self.highlighted_characters() {
            response.selection_utf16.location = response
                .preedit
                .chars()
                .take(range.start)
                .map(char::len_utf16)
                .sum();
            response.selection_utf16.length = response
                .preedit
                .chars()
                .skip(range.start)
                .take(range.len())
                .map(char::len_utf16)
                .sum();
        }
        response
    }
    fn set_input_mode(&mut self, mode: InputMode) -> EngineResponse {
        self.punctuation.closing.clear();
        let mut result = self.commit(false, true);
        self.token.snippet_start_allowed = true;
        self.context.clear();
        self.input_mode = mode;
        result.input_mode = mode;
        result.handled = true;
        result
    }

    fn settings_response(&self, error: Option<EngineError>) -> EngineResponse {
        let mut r = self.response(true, None);
        if let Some(error) = error {
            r.error = Some(error.to_string());
        } else {
            let (preferences, snippets) = self.store.settings_snapshot();
            r.preferences = Some(preferences);
            let domains = preferences.domain_mask();
            r.active_domains = Some((0..64).filter(|id| domains & (1u64 << id) != 0).collect());
            r.snippets = Some(snippets);
            r.english_terms = self.store.english_terms().ok();
            r.pinned_candidates = Some(self.store.pinned_candidates());
            r.user_phrases = Some(self.store.user_phrases());
        }
        r
    }

    fn commit(&mut self, space: bool, handled: bool) -> EngineResponse {
        if self.buffer.raw.is_empty() {
            return self.response(false, None);
        }
        let mut text = self
            .buffer
            .state
            .selected_index
            .and_then(|i| self.buffer.state.candidates.get(i))
            .map(|c| c.text.clone())
            .unwrap_or_else(|| self.buffer.default_commit.clone());
        if self.buffer.learnable_candidates
            && self.ai.choices.is_empty()
            && self
                .buffer
                .state
                .candidates
                .iter()
                .any(|c| c.kind == CandidateKind::Chinese && c.text == text)
        {
            // Ranking is settled; release our snapshot before learning to avoid
            // copying the map when no other token retains an older snapshot.
            self.token.choices = Arc::default();
            let _ = self.store.record_choice(&self.raw_text(), &text);
        }
        if handled {
            self.context = text
                .chars()
                .rev()
                .take(24)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
        } else {
            self.context.clear();
        }
        if space {
            text.push(' ');
        }
        self.clear();
        self.response(handled, Some(text))
    }

    fn clear(&mut self) {
        self.buffer.raw.clear();
        self.segments.completed_prefixes.clear();
        self.segments.professional_prefix_checks.clear();
        self.segments.phonetic_boundaries.clear();
        self.buffer.learnable_candidates = false;
        self.token.pins = Arc::default();
        self.token.choices = Arc::default();
        self.buffer.state = EngineResponse::default();
        self.buffer.pending_syllable = false;
        self.buffer.last_syllable_keys = 0;
        self.editor.cursor = None;
        self.editor.highlight_at_end = false;
        self.editor.insertion = None;
        self.editor.manual_choices.clear();
        self.ai.choices.clear();
        self.ai.request = None;
        self.ai.punctuation_request = None;
        self.ai.punctuated = None;
        self.ai.target = None;
        self.ai.reviewed.clear();
        self.buffer.default_commit.clear();
        self.token.snippet_dismissed = false;
        self.token.snippet_start_allowed = true;
    }
}

fn contains_han(text: &str) -> bool {
    text.chars().any(is_han)
}

pub(crate) fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF)
}

// Digit + measure-word combinations are common in technical writing.
// Personal choices and manual pins remain higher-priority.
fn is_measure_word(c: char) -> bool {
    "項個次筆份年月日秒分時件位頁張臺台條組種元塊點度倍公尺公里字行章節層例".contains(c)
}

fn ends_with_numeric_classifier(text: &str) -> bool {
    let mut chars = text.chars().rev();
    chars.next().is_some_and(is_measure_word) && chars.next().is_some_and(|c| c.is_ascii_digit())
}

fn numeric_classifier_score(text: &str) -> u8 {
    let mut follows_digit = false;
    let mut score = 0u8;
    for c in text.chars() {
        if follows_digit && is_measure_word(c) {
            score = score.saturating_add(1);
        }
        follows_digit = c.is_ascii_digit();
    }
    score
}

// Small, local context hints. Personal learning and manual pins take priority.
fn context_score(context: &str, candidate: &str) -> u8 {
    let context = context.trim_end();
    for (prefixes, preferred) in [
        (
            &["伺服器", "專案", "應用程式", "自動化", "雲端", "容器"][..],
            "部署",
        ),
        (&["主管", "將軍", "他的", "她的"][..], "部屬"),
        (&["撰寫", "執行", "開發", "編譯", "測試"][..], "程式"),
    ] {
        if candidate == preferred && prefixes.iter().any(|p| context.ends_with(p)) {
            return 1;
        }
    }
    0
}
