use crate::*;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct EngineConfig {
    pub resource_dir: PathBuf,
    pub user_data_dir: PathBuf,
}

pub struct Engine {
    backend: ChewingBackend,
    terms: HashSet<String>,
    base_terms: HashSet<String>,
    store: UserStore,
    raw: Vec<KeyStroke>,
    state: EngineResponse,
    pending_syllable: bool,
    default_commit: String,
    input_mode: InputMode,
    token_preferences: InputPreferences,
    token_snippets: Vec<TextSnippet>,
    token_pins: Arc<BTreeSet<PinnedCandidate>>,
    token_choices: Arc<HashMap<(String, String), u64>>,
    snippet_dismissed: bool,
    snippet_start_allowed: bool,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Result<Self, EngineError> {
        let backend = ChewingBackend::open(&config.resource_dir, &config.user_data_dir)?;
        let text = std::fs::read_to_string(config.resource_dir.join("english-terms.txt"))?;
        let terms: HashSet<String> = text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .map(str::to_ascii_lowercase)
            .collect();
        let store = UserStore::open_or_memory(&config.user_data_dir.join("user.sqlite3"));
        Ok(Self {
            backend,
            base_terms: terms.clone(),
            terms,
            store,
            raw: Vec::new(),
            state: EngineResponse::default(),
            pending_syllable: false,
            default_commit: String::new(),
            input_mode: InputMode::Mixed,
            token_preferences: InputPreferences::default(),
            token_snippets: Vec::new(),
            token_pins: Arc::default(),
            token_choices: Arc::default(),
            snippet_dismissed: false,
            snippet_start_allowed: true,
        })
    }

    pub fn handle(&mut self, event: InputEvent) -> EngineResponse {
        match event {
            InputEvent::Reset => {
                self.clear();
                self.response(true, None)
            }
            InputEvent::Commit => {
                let response = self.commit(false, true);
                self.snippet_start_allowed = true;
                response
            }
            InputEvent::ToggleInputMode => {
                let mut result = self.commit(false, true);
                self.snippet_start_allowed = true;
                self.input_mode = match self.input_mode {
                    InputMode::Mixed => InputMode::English,
                    InputMode::English => InputMode::Mixed,
                };
                result.input_mode = self.input_mode;
                result.handled = true;
                result
            }
            InputEvent::SelectCandidate { index } => {
                if index >= self.state.candidates.len() {
                    let mut r = self.response(true, None);
                    r.error = Some("Candidate index is out of range".into());
                    return r;
                }
                self.state.selected_index = Some(index);
                self.commit(false, true)
            }
            InputEvent::Key(key) => self.key(key),
            InputEvent::ListEnglishTerms => {
                let mut r = self.response(true, None);
                r.english_terms = self.store.english_terms().ok();
                r
            }
            InputEvent::GetSettings => self.settings_response(None),
            InputEvent::GetPreferences => self.response(true, None),
            InputEvent::GetBackup => {
                let mut response = self.response(true, None);
                match self.store.backup() {
                    Ok(document) => response.backup = Some(document),
                    Err(error) => response.error = Some(error.to_string()),
                }
                response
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
                if !self.state.candidates_visible || index >= self.state.candidates.len() {
                    return self.response(false, None);
                }
                self.state.selected_index = Some(index);
                self.response(true, None)
            }
            InputEvent::UpdatePreferences { preferences } => {
                let result = self.store.update_preferences(preferences);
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

    fn key(&mut self, mut key: KeyStroke) -> EngineResponse {
        if key.modifiers.command || key.modifiers.control {
            return self.commit(false, false);
        }
        if key.key == Key::Literal
            && key.text == "_"
            && !key.modifiers.option
            && !self.raw.is_empty()
            && recognize(&self.raw_text(), &self.terms) == Interpretation::English
        {
            key.key = Key::Character;
        }
        if key.key == Key::Literal
            && !key.modifiers.option
            && key.text.len() == 1
            && (key.text.as_bytes()[0].is_ascii_punctuation()
                || key.text.as_bytes()[0].is_ascii_digit())
            && !self.raw.is_empty()
            && self.snippet_prefix(&(self.raw_text() + &key.text))
        {
            self.raw.push(key);
            self.snippet_dismissed = false;
            self.refresh();
            return self.response(true, None);
        }
        if key.key == Key::Literal {
            if key.text.len() != 1
                || !key.text.as_bytes()[0].is_ascii_digit()
                    && !key.text.as_bytes()[0].is_ascii_punctuation()
            {
                return self.commit(false, false);
            }
            let width = if self.input_mode == InputMode::English {
                PunctuationWidth::Half
            } else if self.raw.is_empty() {
                self.store.preferences().punctuation_width
            } else {
                self.token_preferences.punctuation_width
            };
            let symbol = width.convert(key.text.as_bytes()[0] as char);
            let mut result = self.commit(false, true);
            let mut text = result.commit_text.take().unwrap_or_default();
            text.push(symbol);
            result.commit_text = Some(text);
            result.handled = true;
            if self.input_mode == InputMode::English {
                self.snippet_start_allowed = false;
            }
            return result;
        }
        if key.modifiers.option {
            let result = self.commit(false, false);
            self.snippet_start_allowed = false;
            return result;
        }
        if self.input_mode == InputMode::English
            && matches!(
                key.key,
                Key::Space
                    | Key::Enter
                    | Key::Tab
                    | Key::Left
                    | Key::Right
                    | Key::Up
                    | Key::Down
                    | Key::PageUp
                    | Key::PageDown
            )
            && self.raw.is_empty()
        {
            self.snippet_start_allowed = true;
        }
        match key.key {
            Key::Character => {
                if key.text.len() != 1
                    || !key.text.is_ascii()
                    || key.text.as_bytes()[0].is_ascii_control()
                {
                    return self.commit(false, false);
                }
                if self.input_mode == InputMode::English {
                    return self.english_character(key);
                }
                let previous = if self.raw.len() >= 128 {
                    self.commit(false, true).commit_text
                } else {
                    None
                };
                if self.raw.is_empty() {
                    self.begin_token();
                }
                self.raw.push(key);
                self.snippet_dismissed = false;
                self.refresh();
                self.response(true, previous)
            }
            Key::Backspace if !self.raw.is_empty() => {
                self.raw.pop();
                self.snippet_dismissed = false;
                self.refresh();
                self.response(true, None)
            }
            Key::Escape if self.state.snippet_suggestion.is_some() => {
                self.snippet_dismissed = true;
                self.state.snippet_suggestion = None;
                if self.input_mode == InputMode::English {
                    let response = self.commit(false, true);
                    self.snippet_start_allowed = false;
                    response
                } else {
                    self.response(true, None)
                }
            }
            Key::Escape if self.input_mode == InputMode::English && !self.raw.is_empty() => {
                let response = self.commit(false, true);
                self.snippet_start_allowed = false;
                response
            }
            Key::Escape if self.state.candidates_visible => {
                self.state.candidates_visible = false;
                self.state.selected_index = None;
                self.refresh();
                self.response(true, None)
            }
            Key::Escape if !self.raw.is_empty() => {
                self.clear();
                self.response(true, None)
            }
            Key::Space if !self.raw.is_empty() => {
                if self.pending_syllable {
                    self.raw.push(KeyStroke::space());
                    self.refresh();
                    self.response(true, None)
                } else {
                    self.commit(true, true)
                }
            }
            Key::Enter if !self.raw.is_empty() => self.commit(false, true),
            Key::Tab if !key.modifiers.shift && self.state.snippet_suggestion.is_some() => {
                let trigger = self
                    .state
                    .snippet_suggestion
                    .as_ref()
                    .unwrap()
                    .trigger
                    .clone();
                self.confirm_snippet(&trigger)
            }
            Key::PageUp | Key::PageDown if self.state.candidates_visible => {
                let index = self.state.selected_index.unwrap_or(0);
                let count = self.state.candidates.len();
                let page_size = self.store.preferences().candidate_page_size as usize;
                self.state.selected_index = Some(if key.key == Key::PageUp {
                    index.saturating_sub(page_size)
                } else {
                    (index + page_size).min(count.saturating_sub(1))
                });
                self.response(true, None)
            }
            Key::Left | Key::Right
                if self.state.candidates_visible
                    && self.store.preferences().candidate_orientation
                        == CandidateOrientation::Horizontal =>
            {
                let count = self.state.candidates.len();
                let index = self.state.selected_index.unwrap_or(0);
                self.state.selected_index = Some(if key.key == Key::Left {
                    (index + count - 1) % count
                } else {
                    (index + 1) % count
                });
                self.response(true, None)
            }
            Key::Left | Key::Right | Key::Tab | Key::PageUp | Key::PageDown
                if !self.raw.is_empty() =>
            {
                self.commit(false, false)
            }
            Key::Up | Key::Down
                if self.input_mode == InputMode::English && !self.raw.is_empty() =>
            {
                self.commit(false, false)
            }
            Key::Down | Key::Up if !self.raw.is_empty() => {
                self.snippet_dismissed = true;
                self.state.snippet_suggestion = None;
                let count = self.state.candidates.len();
                if count > 0 {
                    let selected = match (self.state.selected_index, key.key) {
                        (None, Key::Down) => 0,
                        (None, _) => count - 1,
                        (Some(index), Key::Down) => (index + 1) % count,
                        (Some(index), _) => (index + count - 1) % count,
                    };
                    self.state.candidates_visible = true;
                    self.state.selected_index = Some(selected);
                }
                self.response(true, None)
            }
            _ => self.response(false, None),
        }
    }

    fn begin_token(&mut self) {
        (self.token_preferences, self.token_snippets) = self.store.settings_snapshot();
        self.token_pins = self.store.pinned_snapshot();
        self.token_choices = self.store.choice_snapshot();
        self.terms = self.base_terms.clone();
        if let Ok(terms) = self.store.english_terms() {
            self.terms
                .extend(terms.into_iter().map(|s| s.to_ascii_lowercase()));
        }
    }

    fn snippet_prefix(&self, raw: &str) -> bool {
        self.token_preferences.snippets_enabled
            && self
                .token_snippets
                .iter()
                .any(|s| s.trigger.starts_with(raw))
    }

    fn english_character(&mut self, key: KeyStroke) -> EngineResponse {
        if self.raw.is_empty() {
            if self.snippet_start_allowed {
                self.begin_token();
            }
            if !self.snippet_start_allowed || !self.snippet_prefix(&key.text) {
                self.snippet_start_allowed = key.text == " ";
                return self.response(true, Some(key.text));
            }
        }
        self.raw.push(key);
        self.snippet_dismissed = false;
        if self.snippet_prefix(&self.raw_text()) {
            self.refresh();
            return self.response(true, None);
        }
        let text = self.raw_text();
        self.clear();
        self.snippet_start_allowed = text.ends_with(char::is_whitespace);
        self.response(true, Some(text))
    }

    fn confirm_snippet(&mut self, trigger: &str) -> EngineResponse {
        let Some(snippet) = self
            .state
            .snippet_suggestion
            .as_ref()
            .filter(|s| s.trigger == trigger && self.raw_text() == trigger)
        else {
            return self.response(false, None);
        };
        let expansion = snippet.expansion.clone();
        self.clear();
        if self.input_mode == InputMode::English {
            self.snippet_start_allowed = expansion.ends_with(char::is_whitespace);
        }
        self.response(true, Some(expansion))
    }

    fn set_pinned_candidate(
        &mut self,
        reading: String,
        text: String,
        pinned: bool,
    ) -> EngineResponse {
        let is_current = !self.raw.is_empty() && self.raw_text() == reading;
        if pinned
            && is_current
            && self
                .state
                .candidates
                .iter()
                .any(|candidate| candidate.text == text && candidate.kind == CandidateKind::Raw)
        {
            return self.settings_response(Some(EngineError("原文候選不提供置頂".into())));
        }
        let selected = self
            .state
            .selected_index
            .and_then(|index| self.state.candidates.get(index))
            .map(|candidate| candidate.text.clone())
            .unwrap_or_else(|| self.default_commit.clone());
        let visible = self.state.candidates_visible;
        let result = self
            .store
            .set_pinned_candidate(PinnedCandidate { reading, text }, pinned);
        if result.is_ok() && is_current {
            self.token_pins = self.store.pinned_snapshot();
            self.refresh();
            self.state.candidates_visible = visible;
            if visible {
                self.state.selected_index = self
                    .state
                    .candidates
                    .iter()
                    .position(|candidate| candidate.text == selected);
                if self.state.selected_index.is_some() {
                    self.state.preedit = selected;
                    self.state.selection_utf16.location = self.state.preedit.encode_utf16().count();
                }
            }
        }
        self.settings_response(result.err())
    }

    fn raw_text(&self) -> String {
        self.raw
            .iter()
            .map(|k| if k.key == Key::Space { " " } else { &k.text })
            .collect()
    }

    fn refresh(&mut self) {
        if self.raw.is_empty() {
            self.clear();
            return;
        }
        let raw = self.raw_text();
        self.state = EngineResponse::default();
        self.pending_syllable = false;
        self.default_commit = raw.clone();
        if self.token_preferences.snippets_enabled && !self.snippet_dismissed {
            self.state.snippet_suggestion = self
                .token_snippets
                .iter()
                .find(|s| s.trigger == raw)
                .cloned();
        }
        if self.input_mode == InputMode::English {
            self.state.preedit = raw;
            self.state.selection_utf16.location = self.state.preedit.encode_utf16().count();
            return;
        }
        let interpretation = recognize(&raw, &self.terms);
        if interpretation != Interpretation::English {
            if let Ok(result) = self.backend.decode(&self.raw) {
                self.pending_syllable = result.syllable_pending;
                self.state.preedit = result.preedit;
                if !self.pending_syllable && !result.candidates.is_empty() {
                    self.state.candidates = result
                        .candidates
                        .into_iter()
                        .map(|text| Candidate {
                            is_pinned: self.token_pins.contains(&PinnedCandidate {
                                reading: raw.clone(),
                                text: text.clone(),
                            }),
                            text,
                            kind: CandidateKind::Chinese,
                        })
                        .collect();
                    self.state.candidates.sort_by_key(|c| {
                        (
                            std::cmp::Reverse(c.is_pinned),
                            std::cmp::Reverse(
                                self.token_choices
                                    .get(&(raw.clone(), c.text.clone()))
                                    .copied()
                                    .unwrap_or(0),
                            ),
                        )
                    });
                    self.default_commit = self.state.candidates[0].text.clone();
                    self.state.preedit = self.default_commit.clone();
                }
            }
        }
        if self.state.preedit.is_empty() {
            self.state.preedit = raw.clone();
        }
        self.state.candidate_reading = Some(raw.clone());
        self.state.candidates.push(Candidate {
            text: raw,
            kind: CandidateKind::Raw,
            is_pinned: false,
        });
        self.state.selection_utf16.location = self.state.preedit.encode_utf16().count();
    }

    fn response(&self, handled: bool, commit: Option<String>) -> EngineResponse {
        EngineResponse {
            handled,
            input_mode: self.input_mode,
            commit_text: commit,
            preferences: Some(self.store.preferences()),
            error: self.state.error.clone().or_else(|| self.store.error()),
            ..self.state.clone()
        }
    }
    fn settings_response(&self, error: Option<EngineError>) -> EngineResponse {
        let mut r = self.response(true, None);
        if let Some(error) = error {
            r.error = Some(error.to_string());
        } else {
            let (preferences, snippets) = self.store.settings_snapshot();
            r.preferences = Some(preferences);
            r.snippets = Some(snippets);
            r.english_terms = self.store.english_terms().ok();
            r.pinned_candidates = Some(self.store.pinned_candidates());
        }
        r
    }

    fn commit(&mut self, space: bool, handled: bool) -> EngineResponse {
        if self.raw.is_empty() {
            return self.response(false, None);
        }
        let mut text = self
            .state
            .selected_index
            .and_then(|i| self.state.candidates.get(i))
            .map(|c| c.text.clone())
            .unwrap_or_else(|| self.default_commit.clone());
        if self
            .state
            .candidates
            .iter()
            .any(|c| c.kind == CandidateKind::Chinese && c.text == text)
        {
            // Ranking is settled; release our snapshot before learning to avoid
            // copying the map when no other token retains an older snapshot.
            self.token_choices = Arc::default();
            let _ = self.store.record_choice(&self.raw_text(), &text);
        }
        if space {
            text.push(' ');
        }
        self.clear();
        self.response(handled, Some(text))
    }

    fn clear(&mut self) {
        self.raw.clear();
        self.token_pins = Arc::default();
        self.token_choices = Arc::default();
        self.state = EngineResponse::default();
        self.pending_syllable = false;
        self.default_commit.clear();
        self.snippet_dismissed = false;
        self.snippet_start_allowed = true;
    }
}
