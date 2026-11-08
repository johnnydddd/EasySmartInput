use crate::*;
use std::{collections::HashSet, path::PathBuf};

pub struct EngineConfig {
    pub resource_dir: PathBuf,
    pub user_data_dir: PathBuf,
}

pub struct Engine {
    backend: ChewingBackend,
    terms: HashSet<String>,
    raw: Vec<KeyStroke>,
    state: EngineResponse,
    pending_syllable: bool,
    default_commit: String,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Result<Self, EngineError> {
        let backend = ChewingBackend::open(&config.resource_dir, &config.user_data_dir)?;
        let text = std::fs::read_to_string(config.resource_dir.join("english-terms.txt"))?;
        let terms = text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .map(str::to_ascii_lowercase)
            .collect();
        Ok(Self {
            backend,
            terms,
            raw: Vec::new(),
            state: EngineResponse::default(),
            pending_syllable: false,
            default_commit: String::new(),
        })
    }

    pub fn handle(&mut self, event: InputEvent) -> EngineResponse {
        match event {
            InputEvent::Reset => {
                self.clear();
                self.response(true, None)
            }
            InputEvent::Commit => self.commit(false, true),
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
            _ => {
                let mut r = self.response(true, None);
                r.error = Some("Dictionary management is not available".into());
                r
            }
        }
    }

    fn key(&mut self, key: KeyStroke) -> EngineResponse {
        if key.modifiers.command || key.modifiers.control || key.modifiers.option {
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
                let previous = if self.raw.len() >= 128 {
                    self.commit(false, true).commit_text
                } else {
                    None
                };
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
                    self.default_commit = result.candidates[0].clone();
                    self.state.candidates = result
                        .candidates
                        .into_iter()
                        .map(|text| Candidate {
                            text,
                            kind: CandidateKind::Chinese,
                        })
                        .collect();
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
            commit_text: commit,
            ..self.state.clone()
        }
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
