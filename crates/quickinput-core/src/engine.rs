use crate::*;
use std::{collections::HashSet, path::PathBuf};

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
        })
    }

    pub fn handle(&mut self, event: InputEvent) -> EngineResponse {
        match event {
            InputEvent::Reset => {
                self.clear();
                self.response(true, None)
            }
            InputEvent::Commit => self.commit(false, true),
            InputEvent::ToggleInputMode => {
                let mut result = self.commit(false, true);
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

    fn key(&mut self, key: KeyStroke) -> EngineResponse {
        if key.modifiers.command || key.modifiers.control {
            return self.commit(false, false);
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
            return result;
        }
        if key.modifiers.option {
            return self.commit(false, false);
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
                    return self.response(true, Some(key.text));
                }
                let previous = if self.raw.len() >= 128 {
                    self.commit(false, true).commit_text
                } else {
                    None
                };
                if self.raw.is_empty() {
                    self.token_preferences = self.store.preferences();
                    self.terms = self.base_terms.clone();
                    if let Ok(terms) = self.store.english_terms() {
                        self.terms
                            .extend(terms.into_iter().map(|s| s.to_ascii_lowercase()));
                    }
                }
                self.raw.push(key);
                self.refresh();
                self.response(true, previous)
            }
            Key::Backspace if !self.raw.is_empty() => {
                self.raw.pop();
                self.refresh();
                self.response(true, None)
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
            Key::Left | Key::Right | Key::Tab if !self.raw.is_empty() => self.commit(false, false),
            Key::Down | Key::Up if !self.raw.is_empty() => {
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
                            text,
                            kind: CandidateKind::Chinese,
                        })
                        .collect();
                    self.state
                        .candidates
                        .sort_by_key(|c| std::cmp::Reverse(self.store.choice_count(&raw, &c.text)));
                    self.default_commit = self.state.candidates[0].text.clone();
                    self.state.preedit = self.default_commit.clone();
                }
            }
        }
        if self.state.preedit.is_empty() {
            self.state.preedit = raw.clone();
        }
        self.state.candidates.push(Candidate {
            text: raw,
            kind: CandidateKind::Raw,
        });
        self.state.selection_utf16.location = self.state.preedit.encode_utf16().count();
    }

    fn response(&self, handled: bool, commit: Option<String>) -> EngineResponse {
        EngineResponse {
            handled,
            input_mode: self.input_mode,
            commit_text: commit,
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
        self.state = EngineResponse::default();
        self.pending_syllable = false;
        self.default_commit.clear();
    }
}
