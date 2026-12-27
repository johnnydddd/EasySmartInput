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

const AI_REVIEW_CONFIDENCE: f64 = 0.90;

struct AiReview {
    raw_len: usize,
    right_count: usize,
    character: char,
    confidence: f64,
}

struct InlineInsertion {
    start: usize,
    suffix_keys: usize,
    prefix: String,
    suffix: String,
}

pub struct Engine {
    backend: ChewingBackend,
    base_terms: HashSet<String>,
    ai_phrase_characters: HashSet<char>,
    technical_words: HashSet<String>,
    store: UserStore,
    raw: Vec<KeyStroke>,
    state: EngineResponse,
    pending_syllable: bool,
    last_syllable_keys: usize,
    editing_cursor: Option<usize>,
    inline_insertion: Option<InlineInsertion>,
    manual_choices: HashMap<usize, char>,
    ai_choices: HashMap<usize, char>,
    ai_request: Option<AiRankingRequest>,
    ai_target: Option<(usize, usize)>,
    ai_reviewed: HashMap<usize, AiReview>,
    revision: u64,
    default_commit: String,
    completed_prefixes: Vec<(usize, String)>,
    phonetic_boundaries: BTreeSet<usize>,
    learnable_candidates: bool,
    context: String,
    closing_marks: Vec<(char, char)>,
    input_mode: InputMode,
    token: TokenSettings,
    token_pins: Arc<BTreeSet<PinnedCandidate>>,
    token_choices: Arc<HashMap<(String, String), u64>>,
    snippet_dismissed: bool,
    snippet_start_allowed: bool,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Result<Self, EngineError> {
        let _ = is_traditional_candidate("");
        let _ = system_english_words();
        let backend = ChewingBackend::open(&config.resource_dir, &config.user_data_dir)?;
        let text = std::fs::read_to_string(config.resource_dir.join("english-terms.txt"))?;
        let terms: HashSet<String> = text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .map(str::to_ascii_lowercase)
            .collect();
        let ai_phrase_characters = std::fs::read_to_string(
            config
                .resource_dir
                .join("dictionaries/generated/ai-phrase-characters.txt"),
        )
        .unwrap_or_default()
        .chars()
        .filter(|character| is_han(*character))
        .collect();
        let technical_words =
            std::fs::read_to_string(config.resource_dir.join("dictionaries/developer.csv"))
                .unwrap_or_default()
                .lines()
                .filter(|line| !line.starts_with('#'))
                .filter_map(|line| line.split_once(',').map(|(word, _)| word))
                .filter(|word| word.chars().count() >= 2)
                .map(str::to_owned)
                .collect();
        let store = UserStore::open_or_memory(&config.user_data_dir.join("user.sqlite3"));
        Ok(Self {
            backend,
            base_terms: terms,
            ai_phrase_characters,
            technical_words,
            store,
            raw: Vec::new(),
            state: EngineResponse::default(),
            pending_syllable: false,
            last_syllable_keys: 0,
            editing_cursor: None,
            inline_insertion: None,
            manual_choices: HashMap::new(),
            ai_choices: HashMap::new(),
            ai_request: None,
            ai_target: None,
            ai_reviewed: HashMap::new(),
            revision: 0,
            default_commit: String::new(),
            completed_prefixes: Vec::new(),
            phonetic_boundaries: BTreeSet::new(),
            learnable_candidates: false,
            context: String::new(),
            closing_marks: Vec::new(),
            input_mode: InputMode::Mixed,
            token: TokenSettings::default(),
            token_pins: Arc::default(),
            token_choices: Arc::default(),
            snippet_dismissed: false,
            snippet_start_allowed: true,
        })
    }

    pub fn handle(&mut self, event: InputEvent) -> EngineResponse {
        if !matches!(
            &event,
            InputEvent::GetAiRequest
                | InputEvent::GetAiTailRequest
                | InputEvent::ApplyAiRanking { .. }
        ) {
            self.revision = self.revision.wrapping_add(1);
            self.ai_request = None;
        }
        match event {
            InputEvent::GetAiRequest => self.prepare_ai_request(false),
            InputEvent::GetAiTailRequest => self.prepare_ai_request(true),
            InputEvent::ApplyAiRanking {
                revision,
                choice,
                probability,
                margin,
            } => self.apply_ai_choice(revision, choice, probability, margin),
            InputEvent::Reset => {
                self.closing_marks.clear();
                self.context.clear();
                self.clear();
                self.response(true, None)
            }
            InputEvent::Commit => {
                self.closing_marks.clear();
                let response = self.commit(false, true);
                self.snippet_start_allowed = true;
                response
            }
            InputEvent::ToggleInputMode => {
                self.closing_marks.clear();
                let mut result = self.commit(false, true);
                self.snippet_start_allowed = true;
                self.context.clear();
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
                self.choose_candidate(index)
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

    fn smart_mark(&mut self, symbol: char, chinese: bool) -> char {
        if let Some(&(expected, close)) = self.closing_marks.last() {
            if expected == symbol {
                self.closing_marks.pop();
                return close;
            }
        }
        let width = if chinese {
            PunctuationWidth::Full
        } else {
            PunctuationWidth::Half
        };
        let close = match symbol {
            '(' => ')',
            '[' => ']',
            '{' => '}',
            '<' => '>',
            _ => return width.convert(symbol),
        };
        if self.closing_marks.len() < 32 {
            self.closing_marks.push((close, width.convert(close)));
        }
        width.convert(symbol)
    }

    fn key(&mut self, mut key: KeyStroke) -> EngineResponse {
        if self.raw.is_empty() && key.key != Key::Character && key.key != Key::Space
            || key.modifiers.command
            || key.modifiers.control
            || key.modifiers.option
        {
            self.context.clear();
        }
        if key.modifiers.command
            || key.modifiers.control
            || (self.raw.is_empty() && !matches!(key.key, Key::Character | Key::Literal))
        {
            self.closing_marks.clear();
        }
        if key.modifiers.command || key.modifiers.control {
            return self.commit(false, false);
        }
        if key.key == Key::Literal
            && key.text == "_"
            && !key.modifiers.option
            && !self.raw.is_empty()
            && self.interpret(&self.raw_text()[self.literal_segment_start()..self.active_raw_end()])
                == Interpretation::English
        {
            key.key = Key::Character;
        }
        if key.key == Key::Literal
            && !key.modifiers.option
            && self.inline_insertion.is_none()
            && key.text.len() == 1
            && (key.text.as_bytes()[0].is_ascii_punctuation()
                || key.text.as_bytes()[0].is_ascii_digit())
            && !self.raw.is_empty()
            && self.snippet_prefix(
                &(self.raw_text()[self.literal_segment_start()..self.active_raw_end()].to_owned()
                    + &key.text),
            )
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
                self.token.preferences.punctuation_width
            };

            let mut result = self.commit(false, true);
            let mut text = result.commit_text.take().unwrap_or_default();
            let symbol = key.text.as_bytes()[0] as char;
            let mark = if width == PunctuationWidth::Smart {
                let context = if text.is_empty() {
                    &self.context
                } else {
                    &text
                };
                let chinese = context.trim_end().chars().last().is_some_and(is_han);
                self.smart_mark(symbol, chinese)
            } else {
                self.closing_marks.clear();
                width.convert(symbol)
            };
            text.push(mark);
            result.commit_text = Some(text);
            self.context.clear();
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
                    | Key::Home
                    | Key::End
                    | Key::ForwardDelete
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
                self.begin_inline_insertion();
                // Keep the user's entire composition editable. An arbitrary
                // raw-key limit can split both a syllable and a multi-syllable
                // word before the following keys supply its meaning.
                if self.raw.is_empty() {
                    self.begin_token();
                }
                self.insert_composition_key(key);
                self.snippet_dismissed = false;
                self.refresh();
                self.response(true, None)
            }
            Key::Backspace if !self.raw.is_empty() => {
                if self.inline_insertion.is_some() {
                    self.backspace_insertion();
                } else if self.editing_cursor.is_some() {
                    self.delete_at_cursor();
                } else {
                    self.backspace();
                }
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
                if self.editing_cursor.is_some() {
                    self.state.candidates.clear();
                } else {
                    self.refresh();
                }
                self.response(true, None)
            }
            Key::Escape if !self.raw.is_empty() => {
                self.clear();
                self.response(true, None)
            }
            Key::Space if !self.raw.is_empty() => {
                if self.state.candidates_visible {
                    if let Some(index) = self.state.selected_index {
                        if self.state.candidates[index].kind != CandidateKind::Raw {
                            return self.choose_candidate(index);
                        }
                        // Selecting the raw candidate with Enter remains an
                        // explicit submission. Space must keep editing active.
                        self.state.candidates_visible = false;
                        self.state.selected_index = None;
                    }
                }
                if self.input_mode == InputMode::English {
                    return self.commit(true, true);
                }
                self.begin_inline_insertion();
                if self.pending_syllable || self.complete_english_first_tone_boundary() {
                    self.insert_composition_key(KeyStroke::space());
                    self.refresh();
                    self.response(true, None)
                } else {
                    self.append_literal_space();
                    self.response(true, None)
                }
            }
            Key::Enter if !self.raw.is_empty() => {
                if self.state.candidates_visible {
                    if let Some(index) = self.state.selected_index {
                        return self.choose_candidate(index);
                    }
                }
                self.commit(false, true)
            }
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
            Key::Home | Key::End | Key::ForwardDelete if !self.raw.is_empty() => {
                if self.input_mode == InputMode::English || key.modifiers.shift {
                    return self.commit(false, false);
                }
                // An unfinished syllable has no stable character-to-key range.
                if self.pending_syllable {
                    return self.response(true, None);
                }
                if self.editing_cursor.is_none() && !contains_han(&self.state.preedit) {
                    return self.commit(false, false);
                }
                let Some(spans) = self.character_spans() else {
                    return self.response(true, None);
                };
                self.finish_inline_insertion();
                match key.key {
                    Key::Home => self.set_edit_cursor(0),
                    Key::End => self.set_edit_cursor(spans.len()),
                    Key::ForwardDelete => {
                        let cursor = self.editing_cursor.unwrap_or(spans.len());
                        if cursor < spans.len() {
                            self.delete_character(&spans, cursor);
                        }
                    }
                    _ => unreachable!(),
                }
                self.response(true, None)
            }
            Key::Left | Key::Right if self.inline_insertion.is_some() && self.pending_syllable => {
                self.response(true, None)
            }
            Key::Left | Key::Right
                if !self.raw.is_empty()
                    && (key.key == Key::Left || self.editing_cursor.is_some())
                    && self.input_mode == InputMode::Mixed
                    && !self.pending_syllable
                    && (self.editing_cursor.is_some() || contains_han(&self.state.preedit))
                    && self.character_spans().is_some() =>
            {
                self.finish_inline_insertion();
                self.move_edit_cursor(key.key == Key::Left);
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
                if self.inline_insertion.is_some() && self.pending_syllable {
                    return self.response(true, None);
                }
                self.finish_inline_insertion();
                if !self.state.candidates_visible
                    && self.editing_cursor.is_none()
                    && (!self.manual_choices.is_empty() || !self.ai_choices.is_empty())
                    && !self.pending_syllable
                    && self.character_spans().is_some()
                    && self.state.preedit.chars().last().is_some_and(is_han)
                {
                    self.editing_cursor = Some(self.state.preedit.chars().count());
                }
                if self.editing_cursor.is_some() && !self.state.candidates_visible {
                    self.middle_candidates();
                }
                if !self.state.candidates_visible {
                    self.add_emoji_candidates();
                }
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
            _ => {
                self.context.clear();
                self.response(false, None)
            }
        }
    }

    // Map the completed composition back to physical keys. Latin letters
    // and numbers consume one literal key; each Han character consumes
    // its completed Zhuyin syllable, including the tone key.
    fn character_spans(&self) -> Option<Vec<std::ops::Range<usize>>> {
        let spans = self.prefix_spans();
        (spans.len() == self.state.preedit.chars().count()
            && spans.last().map_or(0, |span| span.end) == self.raw.len())
        .then_some(spans)
    }

    fn prefix_spans(&self) -> Vec<std::ops::Range<usize>> {
        let raw = self.raw_text();
        let mut offset = 0;
        let mut spans = Vec::new();
        for character in self.state.preedit.chars() {
            let start = offset;
            if is_han(character) {
                let Some(relative) = raw
                    .get(offset..)
                    .and_then(|suffix| suffix.find(['3', '4', '6', '7', ' ']))
                else {
                    break;
                };
                let end = relative + offset + 1;
                if end <= start + 1 || !phonetic_sequence(&raw[start..end]) {
                    break;
                }
                offset = end;
            } else if character.is_ascii() && raw.as_bytes().get(offset) == Some(&(character as u8))
            {
                offset += 1;
            } else {
                break;
            }
            spans.push(start..offset);
        }
        spans
    }

    fn update_edit_caret(&mut self) {
        if let Some(cursor) = self.editing_cursor {
            self.state.selection_utf16.location = self
                .state
                .preedit
                .chars()
                .take(cursor)
                .map(char::len_utf16)
                .sum();
            self.state.selection_utf16.length = 0;
        }
    }

    fn move_edit_cursor(&mut self, left: bool) {
        let count = self.state.preedit.chars().count();
        let cursor = self.editing_cursor.unwrap_or(count);
        self.set_edit_cursor(if left {
            cursor.saturating_sub(1)
        } else {
            (cursor + 1).min(count)
        });
    }

    fn set_edit_cursor(&mut self, cursor: usize) {
        self.editing_cursor = Some(cursor);
        self.state.candidates_visible = false;
        self.state.selected_index = None;
        self.state.candidates.clear();
        self.state.snippet_suggestion = None;
        self.snippet_dismissed = true;
        self.default_commit = self.state.preedit.clone();
        self.learnable_candidates = false;
        self.update_edit_caret();
    }

    fn middle_candidates(&mut self) {
        self.state.candidates.clear();
        let Some(cursor) = self.editing_cursor else {
            return;
        };
        let text: Vec<char> = self.state.preedit.chars().collect();
        let Some(spans) = self.character_spans() else {
            return;
        };
        let target = cursor.saturating_sub(1);
        if !text.get(target).is_some_and(|c| is_han(*c)) {
            return;
        }
        // Search the contiguous Chinese reading ending at the caret.
        let mut start = target;
        while start > 0 && is_han(text[start - 1]) {
            start -= 1;
        }
        let Ok(decoded) = self
            .backend
            .decode(&self.raw[spans[start].start..spans[target].end])
        else {
            return;
        };
        let right: String = text[target + 1..].iter().collect();
        for label in decoded.candidate_labels {
            let length = label.chars().count();
            if length == 0 || length > target + 1 - start || !is_traditional_candidate(&label) {
                continue;
            }
            let left: String = text[..target + 1 - length].iter().collect();
            let choice = format!("{left}{label}{right}");
            if self
                .state
                .candidates
                .iter()
                .any(|candidate| candidate.text == choice)
            {
                continue;
            }
            self.state.candidates.push(Candidate {
                is_pinned: self.token_pins.contains(&PinnedCandidate {
                    reading: self.raw_text(),
                    text: choice.clone(),
                }),
                text: choice,
                display_text: Some(label),
                kind: CandidateKind::Chinese,
            });
        }
        if !self
            .state
            .candidates
            .iter()
            .any(|candidate| candidate.text == self.state.preedit)
        {
            self.state.candidates.insert(
                0,
                Candidate {
                    text: self.state.preedit.clone(),
                    display_text: Some(text[target].to_string()),
                    kind: CandidateKind::Chinese,
                    is_pinned: false,
                },
            );
        }
        let raw = self.raw_text();
        self.state.candidates.sort_by_cached_key(|candidate| {
            let length = candidate
                .display_text
                .as_deref()
                .unwrap_or("")
                .chars()
                .count();
            let count = if length > 0 && length <= target + 1 {
                let reading = raw[spans[target + 1 - length].start..spans[target].end].to_owned();
                self.token_choices
                    .get(&(reading, candidate.display_text.clone().unwrap_or_default()))
                    .copied()
                    .unwrap_or(0)
            } else {
                0
            };
            (
                candidate.text != self.state.preedit,
                !candidate.is_pinned,
                std::cmp::Reverse(count),
            )
        });
        if let Some(candidate) = self.raw_candidate(&raw, spans[target].clone(), target..target + 1)
        {
            self.state.candidates.push(candidate);
        }
        self.state.candidate_reading = Some(raw);
    }

    fn raw_candidate(
        &self,
        raw: &str,
        keys: std::ops::Range<usize>,
        characters: std::ops::Range<usize>,
    ) -> Option<Candidate> {
        let reading = raw.get(keys)?;
        if reading.is_empty() {
            return None;
        }
        let mut text: String = self.state.preedit.chars().take(characters.start).collect();
        text.push_str(reading);
        text.extend(self.state.preedit.chars().skip(characters.end));
        Some(Candidate {
            text,
            display_text: Some(reading.to_owned()),
            kind: CandidateKind::Raw,
            is_pinned: false,
        })
    }

    fn update_tail_raw_candidate(&mut self, raw: &str) {
        self.state
            .candidates
            .retain(|candidate| candidate.kind != CandidateKind::Raw);
        let end = self.active_raw_end();
        let segment_start = self.literal_segment_start();
        if end == segment_start {
            return;
        }
        let active = self
            .inline_insertion
            .as_ref()
            .and_then(|insertion| self.state.preedit.strip_suffix(&insertion.suffix))
            .unwrap_or(&self.state.preedit);
        let Some(last) = active.chars().last() else {
            return;
        };
        let characters = active.chars().count();
        let (key_start, character_start) = if is_han(last) && self.last_syllable_keys > 0 {
            (
                end.saturating_sub(self.last_syllable_keys)
                    .max(segment_start),
                characters - 1,
            )
        } else if self.pending_syllable || is_han(last) {
            // An unfinished syllable has no Han span yet. Only show its keys.
            let spans = self.prefix_spans();
            let mapped = spans.len().min(characters);
            let mapped_end = mapped.checked_sub(1).map_or(0, |index| spans[index].end);
            if mapped < characters && mapped_end >= segment_start {
                (mapped_end, mapped)
            } else if mapped == characters && mapped_end == end {
                (spans[characters - 1].start, characters - 1)
            } else {
                return;
            }
        } else {
            // A literal run is already displayed one-to-one with its keys.
            let length = active
                .chars()
                .rev()
                .take_while(|c| c.is_ascii() && !c.is_ascii_whitespace())
                .count()
                .min(end - segment_start);
            if length == 0 {
                return;
            }
            (end - length, characters - length)
        };
        if let Some(candidate) =
            self.raw_candidate(raw, key_start..end, character_start..characters)
        {
            self.state.candidates.push(candidate);
        }
    }

    fn add_emoji_candidates(&mut self) {
        if !self.token.preferences.emoji_enabled
            || self.pending_syllable
            || self
                .editing_cursor
                .is_some_and(|cursor| cursor != self.state.preedit.chars().count())
            || self.state.candidates.is_empty()
        {
            return;
        }
        if let Some((prefix, icons)) = crate::suggestions::emoji_suffix(&self.state.preedit) {
            let choices = icons.split_whitespace().map(|icon| Candidate {
                text: format!("{prefix}{icon}"),
                display_text: Some(icon.to_owned()),
                kind: CandidateKind::Emoji,
                is_pinned: false,
            });
            self.state.candidates.splice(1..1, choices);
        }
    }

    fn choose_candidate(&mut self, index: usize) -> EngineResponse {
        let candidate = self.state.candidates[index].clone();
        if matches!(candidate.kind, CandidateKind::Raw | CandidateKind::Emoji) {
            self.state.selected_index = Some(index);
            return self.commit(false, true);
        }
        self.finish_inline_insertion();
        if self.editing_cursor.is_none() {
            self.editing_cursor = Some(self.state.preedit.chars().count());
        }
        self.select_middle_candidate(index)
    }

    fn select_middle_candidate(&mut self, index: usize) -> EngineResponse {
        let candidate = self.state.candidates[index].clone();
        if let (Some(cursor), Some(label), Some(spans)) = (
            self.editing_cursor,
            candidate.display_text.as_deref(),
            self.character_spans(),
        ) {
            let end = cursor.min(spans.len()).max(1);
            let start = end.saturating_sub(label.chars().count());
            let old: Vec<_> = self.state.preedit.chars().collect();
            let replacement: Vec<_> = candidate.text.chars().collect();
            if replacement.len() == spans.len() {
                for (position, (before, after)) in old.iter().zip(&replacement).enumerate() {
                    if is_han(*after) && (before != after || (start..end).contains(&position)) {
                        self.manual_choices.insert(spans[position].start, *after);
                        self.ai_choices.remove(&spans[position].start);
                    }
                }
                if start < end && end <= spans.len() {
                    let raw = self.raw_text();
                    let reading = &raw[spans[start].start..spans[end - 1].end];
                    let _ = self.store.record_choice(reading, label);
                }
            }
        }
        self.state.preedit = candidate.text;
        self.default_commit = self.state.preedit.clone();
        self.state.candidates_visible = false;
        self.state.selected_index = None;
        self.state.candidates.clear();
        self.learnable_candidates = false;
        self.update_edit_caret();
        self.response(true, None)
    }

    fn delete_at_cursor(&mut self) {
        let Some(cursor) = self.editing_cursor else {
            return;
        };
        if cursor == 0 {
            return;
        }
        let Some(spans) = self.character_spans() else {
            return;
        };
        self.delete_character(&spans, cursor - 1);
    }

    fn delete_character(&mut self, spans: &[std::ops::Range<usize>], index: usize) {
        self.remove_composition_keys(spans[index].clone());
        let mut characters: Vec<char> = self.state.preedit.chars().collect();
        characters.remove(index);
        if self.raw.is_empty() {
            self.clear();
            return;
        }
        self.state.preedit = characters.into_iter().collect();
        self.default_commit = self.state.preedit.clone();
        self.rebuild_composition_checkpoints();
        self.set_edit_cursor(index);
        self.state.candidate_reading = Some(self.raw_text());
    }

    fn remove_composition_keys(&mut self, removed: std::ops::Range<usize>) {
        self.raw.drain(removed.clone());
        self.ai_reviewed.clear();
        for choices in [&mut self.manual_choices, &mut self.ai_choices] {
            *choices = choices
                .drain()
                .filter_map(|(offset, choice)| {
                    if removed.contains(&offset) {
                        None
                    } else {
                        Some((
                            if offset >= removed.end {
                                offset - removed.len()
                            } else {
                                offset
                            },
                            choice,
                        ))
                    }
                })
                .collect();
        }
        self.phonetic_boundaries = self
            .phonetic_boundaries
            .iter()
            .filter_map(|&index| {
                if removed.contains(&index) {
                    None
                } else {
                    Some(
                        index
                            - if index >= removed.end {
                                removed.len()
                            } else {
                                0
                            },
                    )
                }
            })
            .collect();
    }

    fn rebuild_composition_checkpoints(&mut self) {
        self.completed_prefixes.clear();
        // The raw indices can move after a middle edit. Keep the visible text
        // aligned with its readings, including separator spaces.
        let mut prefix = String::new();
        for (span, character) in self
            .prefix_spans()
            .into_iter()
            .zip(self.state.preedit.chars())
        {
            prefix.push(character);
            if is_han(character) || (character == ' ' && self.raw[span.start].key == Key::Literal) {
                self.completed_prefixes.push((span.end, prefix.clone()));
            }
        }
    }

    fn begin_inline_insertion(&mut self) {
        if self.inline_insertion.is_some() {
            return;
        }
        let Some(cursor) = self.editing_cursor.take() else {
            return;
        };
        self.state.candidates_visible = false;
        self.state.selected_index = None;
        let Some(spans) = self.character_spans() else {
            return;
        };
        let Some(right) = spans.get(cursor) else {
            return;
        };
        let start = right.start;
        let byte = self.state.preedit.char_indices().nth(cursor).unwrap().0;
        let (prefix, suffix) = self.state.preedit.split_at(byte);
        self.inline_insertion = Some(InlineInsertion {
            start,
            suffix_keys: self.raw.len() - start,
            prefix: prefix.to_owned(),
            suffix: suffix.to_owned(),
        });
        self.completed_prefixes.retain(|(end, _)| *end <= start);
        self.ai_reviewed.clear();
    }

    fn active_raw_end(&self) -> usize {
        self.raw.len()
            - self
                .inline_insertion
                .as_ref()
                .map_or(0, |insertion| insertion.suffix_keys)
    }

    fn insert_composition_key(&mut self, key: KeyStroke) {
        let offset = self.active_raw_end();
        if offset == self.raw.len() {
            self.raw.push(key);
            return;
        }
        self.raw.insert(offset, key);
        for choices in [&mut self.manual_choices, &mut self.ai_choices] {
            *choices = choices
                .drain()
                .map(|(index, c)| (index + usize::from(index >= offset), c))
                .collect();
        }
        self.phonetic_boundaries = self
            .phonetic_boundaries
            .iter()
            .map(|&index| index + usize::from(index >= offset))
            .collect();
    }

    fn backspace_insertion(&mut self) {
        let insertion = self.inline_insertion.as_ref().unwrap();
        let end = self.active_raw_end();
        let inserted = self
            .state
            .preedit
            .strip_suffix(&insertion.suffix)
            .unwrap_or_default();
        let count = if !self.pending_syllable && inserted.chars().last().is_some_and(is_han) {
            self.last_syllable_keys.max(1)
        } else {
            1
        };
        let start = end.saturating_sub(count).max(insertion.start);
        self.remove_composition_keys(start..end);
        self.completed_prefixes
            .retain(|(offset, _)| *offset <= start);
        self.refresh();
        if self
            .inline_insertion
            .as_ref()
            .is_some_and(|insertion| insertion.start == start)
        {
            self.finish_inline_insertion();
        }
    }

    fn finish_inline_insertion(&mut self) {
        if self.inline_insertion.take().is_some() {
            self.rebuild_composition_checkpoints();
        }
    }

    fn backspace(&mut self) {
        let completed_han = self.input_mode == InputMode::Mixed
            && !self.pending_syllable
            && self.last_syllable_keys > 0
            && self.state.snippet_suggestion.is_none()
            && self.state.preedit.chars().last().is_some_and(is_han);
        let literal_digit_after_han = !self.pending_syllable
            && contains_han(&self.state.preedit)
            && self
                .state
                .preedit
                .chars()
                .last()
                .is_some_and(|c| c.is_ascii_digit());
        let literal_space = self
            .raw
            .last()
            .is_some_and(|key| key.key == Key::Literal && key.text == " ");
        let preserved = if completed_han || literal_digit_after_han || literal_space {
            let mut text = self.state.preedit.clone();
            text.pop();
            Some(text)
        } else {
            None
        };
        let keys = if completed_han {
            self.last_syllable_keys
        } else {
            1
        };
        self.raw.truncate(self.raw.len().saturating_sub(keys));
        self.ai_reviewed.clear();
        self.manual_choices
            .retain(|offset, _| *offset < self.raw.len());
        self.ai_choices.retain(|offset, _| *offset < self.raw.len());
        self.completed_prefixes
            .retain(|(length, _)| *length <= self.raw.len());
        self.phonetic_boundaries
            .retain(|boundary| *boundary < self.raw.len());
        self.snippet_dismissed = false;
        self.refresh();

        // Preserve the actual Chinese prefix, even if re-decoding the shorter
        // reading changes its best candidate or treats a number as Zhuyin.
        if let Some(text) = preserved {
            if !self.raw.is_empty() && self.state.preedit != text {
                if let Some(index) = self.state.candidates.iter().position(|c| c.text == text) {
                    let candidate = self.state.candidates.remove(index);
                    self.state.candidates.insert(0, candidate);
                } else {
                    self.state.candidates.insert(
                        0,
                        Candidate {
                            text: text.clone(),
                            display_text: text.chars().last().map(|c| c.to_string()),
                            kind: CandidateKind::Chinese,
                            is_pinned: false,
                        },
                    );
                    self.learnable_candidates = false;
                }
                self.state.preedit = text.clone();
                self.default_commit = text.clone();
                self.pending_syllable = false;
                if !text.chars().last().is_some_and(is_han) {
                    self.last_syllable_keys = 0;
                }
                self.state.selection_utf16.location = text.encode_utf16().count();
                if self
                    .completed_prefixes
                    .last()
                    .is_some_and(|(length, _)| *length == self.raw.len())
                {
                    self.completed_prefixes.pop();
                }
                self.completed_prefixes.push((self.raw.len(), text));
                self.update_tail_raw_candidate(&self.raw_text());
            }
        }
    }

    fn begin_token(&mut self) {
        self.token = self.store.token_settings();
        self.token_pins = self.store.pinned_snapshot();
        self.token_choices = self.store.choice_snapshot();
    }

    fn interpret(&self, raw: &str) -> Interpretation {
        recognize_with(raw, |word| {
            self.base_terms.contains(word) || self.token.terms.contains_key(word)
        })
    }

    fn snippet_prefix(&self, raw: &str) -> bool {
        self.token.preferences.snippets_enabled
            && self
                .token
                .snippets
                .range::<str, _>((std::ops::Bound::Included(raw), std::ops::Bound::Unbounded))
                .next()
                .is_some_and(|(trigger, _)| trigger.starts_with(raw))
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
        let raw = self.raw_text();
        let segment_start = self.literal_segment_start();
        let Some(snippet) = self
            .state
            .snippet_suggestion
            .as_ref()
            .filter(|s| s.trigger == trigger && &raw[segment_start..] == trigger)
        else {
            return self.response(false, None);
        };
        let prefix = self
            .state
            .preedit
            .strip_suffix(trigger)
            .unwrap_or_else(|| self.segment_prefix(segment_start));
        let expansion = format!("{prefix}{}", snippet.expansion);
        self.context.clear();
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
        if let Err(error) = result {
            let mut response = self.response(true, None);
            response.error = Some(error.to_string());
            return response;
        }
        if is_current {
            self.token_pins = self.store.pinned_snapshot();
            if self.editing_cursor.is_some() {
                self.middle_candidates();
                if visible {
                    self.add_emoji_candidates();
                }
                self.state.candidates_visible = visible;
                self.state.selected_index = if visible {
                    self.state
                        .candidates
                        .iter()
                        .position(|candidate| candidate.text == selected)
                } else {
                    None
                };
                self.update_edit_caret();
                return self.pin_response();
            }
            self.refresh();
            if visible {
                self.add_emoji_candidates();
            }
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
        self.pin_response()
    }

    fn pin_response(&self) -> EngineResponse {
        let mut response = self.settings_response(None);
        response.error = None;
        response
    }

    fn raw_text(&self) -> String {
        self.raw
            .iter()
            .map(|k| if k.key == Key::Space { " " } else { &k.text })
            .collect()
    }

    // A literal space is an internal raw-key boundary, distinct from Space
    // completing a first-tone Zhuyin syllable. Nothing is sent to the host.
    fn literal_segment_start(&self) -> usize {
        let start = self
            .inline_insertion
            .as_ref()
            .map_or(0, |insertion| insertion.start);
        self.raw[start..self.active_raw_end()]
            .iter()
            .rposition(|key| key.key == Key::Literal && key.text == " ")
            .map_or(start, |index| start + index + 1)
    }

    fn segment_prefix(&self, start: usize) -> &str {
        if let Some(insertion) = &self.inline_insertion {
            if start == insertion.start {
                return &insertion.prefix;
            }
        }
        if start == 0 {
            return "";
        }
        self.completed_prefixes
            .iter()
            .rev()
            .find(|(length, _)| *length == start)
            .map_or("", |(_, text)| text.as_str())
    }

    fn append_literal_space(&mut self) {
        let mut text = self
            .inline_insertion
            .as_ref()
            .and_then(|insertion| self.state.preedit.strip_suffix(&insertion.suffix))
            .unwrap_or(&self.state.preedit)
            .to_owned();
        text.push(' ');
        self.insert_composition_key(KeyStroke {
            key: Key::Literal,
            text: " ".into(),
            modifiers: Modifiers::default(),
        });
        self.completed_prefixes.push((self.active_raw_end(), text));
        self.editing_cursor = None;
        self.snippet_dismissed = false;
        self.refresh();
    }

    // A previously completed Chinese segment may itself contain earlier
    // English segments. Extend it without reinterpreting the entire token.
    fn mixed_decode(
        &mut self,
        raw: &str,
        segment_start: usize,
        segment_prefix: &str,
    ) -> Option<ZhuyinResult> {
        let segment = &raw[segment_start..];
        if !segment.bytes().any(|b| b"1234567890/.,;- ".contains(&b))
            || self.is_known_english(segment)
            || self.snippet_prefix(segment)
        {
            return None;
        }
        // Continue an already established literal-to-Chinese span before
        // attempting a new numeric boundary. Zhuyin consonants on 1–5
        // are ordinary phonetic keys inside that span (e.g. 1u/4 = 並).
        for &boundary in self.phonetic_boundaries.iter().rev() {
            if boundary <= segment_start
                || boundary >= raw.len()
                || !phonetic_sequence(&raw[boundary..])
            {
                continue;
            }
            let (offset, head) = self
                .completed_prefixes
                .iter()
                .rev()
                .find(|(offset, text)| {
                    *offset > segment_start
                        && *offset < boundary
                        && text.chars().last().is_some_and(is_han)
                })
                .map_or((segment_start, segment_prefix), |(offset, text)| {
                    (*offset, text.as_str())
                });
            let mut literal = format!("{head}{}", &raw[offset..boundary]);
            let mut start = boundary;
            // Once the dictionary has selected a classifier after a number,
            // retain that selection when later syllables are entered. The
            // backend's suffix candidates otherwise cannot restore it.
            if raw.as_bytes()[offset].is_ascii_digit() {
                if let Some(tone) = raw[boundary..].find(['3', '4', '6', '7', ' ']) {
                    let classifier_end = boundary + tone + 1;
                    if let Some((_, text)) =
                        self.completed_prefixes.iter().rev().find(|(len, text)| {
                            *len == classifier_end
                                && *len < raw.len()
                                && ends_with_numeric_classifier(text)
                        })
                    {
                        literal = text.clone();
                        start = classifier_end;
                    }
                }
            }
            if let Ok(mut tail) = self.backend.decode(&self.raw[start..raw.len()]) {
                self.learnable_candidates = contains_han(&tail.preedit);
                tail.preedit.insert_str(0, &literal);
                for candidate in &mut tail.candidates {
                    candidate.insert_str(0, &literal);
                }
                return Some(tail);
            }
        }
        // Only copy checkpoints when an existing phonetic run cannot continue.
        let prefixes: Vec<_> = self
            .completed_prefixes
            .iter()
            .rev()
            .filter(|(length, text)| {
                *length > segment_start
                    && *length < raw.len()
                    && text.chars().last().is_some_and(is_han)
            })
            .cloned()
            .collect();
        for (index, head) in &prefixes {
            let suffix = &raw[*index..];
            let tail = self
                .number_then_chinese(*index, suffix)
                .or_else(|| self.english_then_chinese(*index, suffix));
            if let Some(mut tail) = tail {
                self.learnable_candidates = contains_han(&tail.preedit);
                tail.preedit.insert_str(0, head);
                for candidate in &mut tail.candidates {
                    candidate.insert_str(0, head);
                }
                return Some(tail);
            }
        }
        // A token beginning in English is also allowed to enter Chinese.
        if let Some(mut result) = self
            .number_then_chinese(segment_start, segment)
            .or_else(|| self.english_then_chinese(segment_start, segment))
        {
            self.learnable_candidates = contains_han(&result.preedit);
            result.preedit.insert_str(0, segment_prefix);
            for candidate in &mut result.candidates {
                candidate.insert_str(0, segment_prefix);
            }
            return Some(result);
        }
        for (index, head) in prefixes {
            let suffix = &raw[index..];
            if suffix.as_bytes()[0].is_ascii_uppercase() || self.is_known_english(suffix) {
                let text = format!("{head}{suffix}");
                self.learnable_candidates = self.is_known_english(suffix)
                    || suffix.bytes().all(|key| key.is_ascii_alphabetic());
                return Some(ZhuyinResult {
                    preedit: text.clone(),
                    candidates: vec![text],
                    candidate_labels: vec![suffix.to_owned()],
                    syllable_pending: false,
                    last_syllable_keys: 0,
                });
            }
        }
        None
    }

    // A digit run at a language boundary is literal text. A following
    // phonetic suffix can therefore enter Chinese without committing the
    // preceding number. Ordinary Zhuyin paths are still decoded first.
    fn number_then_chinese(&mut self, offset: usize, raw: &str) -> Option<ZhuyinResult> {
        let bytes = raw.as_bytes();
        let mut end = bytes.iter().take_while(|key| key.is_ascii_digit()).count();
        if end == 0 {
            return None;
        }
        if bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
            end += 1;
            end += bytes[end..]
                .iter()
                .take_while(|key| key.is_ascii_digit())
                .count();
        }
        let (number, suffix) = raw.split_at(end);
        if suffix.is_empty() {
            return Some(ZhuyinResult {
                preedit: number.to_owned(),
                candidates: vec![number.to_owned()],
                candidate_labels: vec![number.to_owned()],
                syllable_pending: false,
                last_syllable_keys: 0,
            });
        }
        if !phonetic_sequence(suffix) {
            return None;
        }
        let mut result = self
            .backend
            .decode(&self.raw[offset + end..offset + raw.len()])
            .ok()?;
        if result.preedit.is_empty() {
            return None;
        }
        self.phonetic_boundaries.insert(offset + end);
        result.preedit.insert_str(0, number);
        for candidate in &mut result.candidates {
            candidate.insert_str(0, number);
        }
        Some(result)
    }

    fn is_known_english(&self, text: &str) -> bool {
        let word = text.to_ascii_lowercase();
        self.base_terms.contains(&word) || self.token.terms.contains_key(&word)
    }

    fn is_versioned_term(&self, text: &str) -> bool {
        let Some((name, version)) = text.rsplit_once(['v', 'V']) else {
            return false;
        };
        self.is_known_english(name)
            && version
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    }

    fn is_english_boundary_word(&self, text: &str) -> bool {
        self.is_known_english(text)
            || self.is_versioned_term(text)
            || (!phonetic_sequence(text)
                && text.len() >= 3
                && text.bytes().all(|byte| byte.is_ascii_alphabetic())
                && system_english_words().contains(&text.to_ascii_lowercase()))
    }

    /// Every valid literal prefix is alphabetic or a known term followed by
    /// a v-number. No split after these bytes can pass the boundary check.
    fn english_prefix_limit(&self, raw: &str) -> usize {
        let letters = raw.bytes().take_while(u8::is_ascii_alphabetic).count();
        if letters > 1
            && matches!(raw.as_bytes()[letters - 1], b'v' | b'V')
            && self.is_known_english(&raw[..letters - 1])
        {
            letters
                + raw.as_bytes()[letters..]
                    .iter()
                    .take_while(|byte| byte.is_ascii_digit() || **byte == b'.')
                    .count()
        } else {
            letters
        }
    }

    // A single-key Zhuyin syllable (e.g. ㄗ followed by Space) has no
    // digit or punctuation clue before its first tone. Recognize it at
    // Space when a complete known English word precedes it.
    fn complete_english_first_tone_boundary(&mut self) -> bool {
        if self.input_mode != InputMode::Mixed {
            return false;
        }
        let raw = self.raw_text();
        let raw = &raw[..self.active_raw_end()];
        let segment_start = self.literal_segment_start();
        let segment = &raw[segment_start..];
        if segment.is_empty()
            || self.is_english_boundary_word(segment)
            || self.snippet_prefix(segment)
        {
            return false;
        }
        let offsets: Vec<usize> = self
            .completed_prefixes
            .iter()
            .rev()
            .filter(|(length, text)| {
                *length > segment_start
                    && *length < raw.len()
                    && text.chars().last().is_some_and(is_han)
            })
            .map(|(length, _)| *length)
            .chain(std::iter::once(segment_start))
            .collect();
        for offset in offsets {
            let tail = &raw[offset..];
            if self.is_english_boundary_word(tail) {
                continue;
            }
            let limit = self.english_prefix_limit(tail).min(tail.len() - 1);
            for explicit in [true, false] {
                for split in (1..=limit).rev() {
                    let (prefix, syllable) = tail.split_at(split);
                    if !phonetic_sequence(syllable)
                        || syllable.bytes().any(|byte| b"3467 ".contains(&byte))
                    {
                        continue;
                    }
                    let known = self.is_known_english(prefix) || self.is_versioned_term(prefix);
                    if (!prefix.bytes().all(|byte| byte.is_ascii_alphabetic()) && !known)
                        || (explicit && !known)
                        || (!explicit && (known || !self.is_english_boundary_word(prefix)))
                    {
                        continue;
                    }
                    let boundary = offset + split;
                    let mut complete = self.raw[boundary..raw.len()].to_vec();
                    complete.push(KeyStroke::space());
                    if let Ok(decoded) = self.backend.decode(&complete) {
                        if !decoded.syllable_pending
                            && !decoded.preedit.is_empty()
                            && decoded.preedit.chars().all(is_han)
                        {
                            self.phonetic_boundaries.insert(boundary);
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    fn english_then_chinese(&mut self, offset: usize, raw: &str) -> Option<ZhuyinResult> {
        // A known word or an established boundary can start phonetic input.
        // For unknown words require longer, non-phonetic English and strong
        // evidence, so ordinary identifiers are retained as raw candidates.
        let leading_letters = raw.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
        let limit = self
            .english_prefix_limit(raw)
            .min(raw.len().saturating_sub(1));
        if limit == 0 || !raw.bytes().any(|b| b"1234567890/.,;- ".contains(&b)) {
            return None;
        }
        // Never cut a recognized word short to manufacture a phonetic suffix.
        let known_literal_prefix = self.is_english_boundary_word(&raw[..leading_letters]);
        // Stable boundaries and explicitly configured terms outrank the
        // broader system dictionary, followed by unknown identifiers.
        for priority in 0..4 {
            // For an unknown identifier, prefer the longest valid phonetic
            // suffix when two completed syllables give enough evidence.
            for position in 1..=limit {
                let index = if priority == 3 {
                    position
                } else {
                    limit + 1 - position
                };
                let (prefix, suffix) = raw.split_at(index);
                if !phonetic_sequence(suffix) {
                    continue;
                }
                let boundary = offset + index;
                let established = self.phonetic_boundaries.contains(&boundary);
                let explicit = self.is_known_english(prefix) || self.is_versioned_term(prefix);
                let known = explicit || self.is_english_boundary_word(prefix);
                let strong_key = suffix.as_bytes()[0].is_ascii_lowercase()
                    && suffix.bytes().any(|b| b"125890/.,;-".contains(&b));
                let tones = suffix.bytes().filter(|b| b"3467 ".contains(b)).count();
                if !prefix.bytes().all(|b| b.is_ascii_alphabetic()) && !explicit {
                    continue;
                }
                let matches_priority = match priority {
                    0 => established,
                    1 => !established && explicit,
                    2 => !established && !explicit && known,
                    _ => {
                        !established
                            && !known
                            && !known_literal_prefix
                            && prefix.len() >= 4
                            && !phonetic_sequence(prefix)
                            && (strong_key || tones >= 2)
                    }
                };
                if !matches_priority {
                    continue;
                }
                let explicit_tone = known && tones > 0;
                if !established && !strong_key && tones < 2 && !explicit_tone {
                    continue;
                }
                let Ok(mut result) = self.backend.decode(&self.raw[boundary..offset + raw.len()])
                else {
                    continue;
                };
                if result.preedit.is_empty()
                    || (!established && !strong_key && tones < 2 && !contains_han(&result.preedit))
                {
                    continue;
                }
                self.phonetic_boundaries.insert(boundary);
                result.preedit.insert_str(0, prefix);
                for candidate in &mut result.candidates {
                    candidate.insert_str(0, prefix);
                }
                return Some(result);
            }
        }
        None
    }

    // Preserve an already ranked term when Chewing resegments a longer sentence.
    fn retain_professional_terms(&self, raw: &str, result: &mut ZhuyinResult) {
        let mask = self.token.preferences.domain_mask();
        if mask == 0 {
            return;
        }
        // Only standalone terms can override sentence segmentation. Reuse the
        // longest confirmed prefix and avoid rescanning the entire paragraph.
        let Some((_, term)) = self
            .completed_prefixes
            .iter()
            .take_while(|(end, _)| *end < raw.len() && *end <= 48)
            .filter(|(end, prefix)| {
                crate::suggestions::domain_matches(&raw[..*end], mask).any(|word| word == prefix)
            })
            .last()
        else {
            return;
        };
        let length = term.chars().count();
        for text in std::iter::once(&mut result.preedit).chain(result.candidates.iter_mut()) {
            if text.starts_with(term) {
                continue;
            }
            let boundary = text
                .char_indices()
                .nth(length)
                .map_or(text.len(), |(byte, _)| byte);
            let head = &text[..boundary];
            if head.chars().count() == length && head.chars().all(is_han) {
                text.replace_range(..boundary, term);
            }
        }
    }

    fn professional_candidates(&self, raw: &str) -> Vec<Candidate> {
        if self.token.preferences.domain_mask() == 0 {
            return Vec::new();
        }
        let spans = self.prefix_spans();
        if spans.last().is_none_or(|span| span.end != raw.len()) {
            return Vec::new();
        }
        let mut candidates = Vec::new();
        for start in (spans.len().saturating_sub(12)..spans.len().saturating_sub(1)).rev() {
            let reading = &raw[spans[start].start..];
            if !self.state.preedit.chars().skip(start).all(is_han) {
                break;
            }
            let words =
                crate::suggestions::domain_matches(reading, self.token.preferences.domain_mask());
            for word in words {
                let prefix: String = self.state.preedit.chars().take(start).collect();
                let text = format!("{prefix}{word}");
                candidates.push(Candidate {
                    is_pinned: self.token_pins.contains(&PinnedCandidate {
                        reading: raw.to_owned(),
                        text: text.clone(),
                    }),
                    text,
                    display_text: Some(word.to_owned()),
                    kind: CandidateKind::Chinese,
                });
            }
        }
        candidates.sort_by_key(|candidate| {
            std::cmp::Reverse(candidate.display_text.as_ref().unwrap().len())
        });
        candidates
    }

    fn refresh(&mut self) {
        if self.raw.is_empty() {
            self.clear();
            return;
        }
        let raw = self.raw_text();
        let active_end = self.active_raw_end();
        let active_raw = &raw[..active_end];
        let segment_start = self.literal_segment_start();
        let segment = &active_raw[segment_start..];
        let prefix = self.segment_prefix(segment_start).to_owned();
        self.state = EngineResponse::default();
        self.pending_syllable = false;
        self.last_syllable_keys = 0;
        self.default_commit = format!("{prefix}{segment}");
        self.learnable_candidates = false;
        if self.inline_insertion.is_none()
            && self.token.preferences.snippets_enabled
            && !self.snippet_dismissed
        {
            self.state.snippet_suggestion =
                self.token
                    .snippets
                    .get(segment)
                    .map(|expansion| TextSnippet {
                        trigger: segment.to_owned(),
                        expansion: expansion.clone(),
                    });
        }
        if self.input_mode == InputMode::English {
            self.state.preedit = raw;
            self.state.selection_utf16.location = self.state.preedit.encode_utf16().count();
            return;
        }
        let interpretation = self.interpret(segment);
        let decoded = if segment.is_empty() {
            None
        } else if interpretation != Interpretation::English {
            self.learnable_candidates = true;
            self.backend
                .decode(&self.raw[segment_start..active_end])
                .ok()
                .map(|mut result| {
                    result.preedit.insert_str(0, &prefix);
                    for candidate in &mut result.candidates {
                        candidate.insert_str(0, &prefix);
                    }
                    result
                })
        } else {
            self.mixed_decode(active_raw, segment_start, &prefix)
        };
        if let Some(mut result) = decoded {
            self.retain_professional_terms(active_raw, &mut result);
            self.pending_syllable = result.syllable_pending;
            self.last_syllable_keys = result.last_syllable_keys;
            self.state.preedit = traditional_fallback(&result.preedit);
            if !self.pending_syllable && !result.candidates.is_empty() {
                self.state.candidates = result
                    .candidates
                    .into_iter()
                    .zip(result.candidate_labels)
                    .filter(|(text, label)| {
                        text != &raw
                            && is_traditional_candidate(text)
                            && is_traditional_candidate(label)
                    })
                    .map(|(text, label)| Candidate {
                        is_pinned: self.token_pins.contains(&PinnedCandidate {
                            reading: raw.clone(),
                            text: text.clone(),
                        }),
                        text,
                        display_text: Some(label),
                        kind: CandidateKind::Chinese,
                    })
                    .collect();
                let preferred = self.professional_candidates(active_raw);
                // A suffix can span two ordinary words. Offer it immediately
                // after the contextual reading unless the whole segment matches.
                let preserve_sentence = preferred.first().is_some_and(|term| {
                    term.display_text.as_deref().is_some_and(|word| {
                        term.text
                            .strip_suffix(word)
                            .is_some_and(|head| head != prefix)
                    })
                });
                if !preferred.is_empty() {
                    let mut seen = HashSet::new();
                    self.state.candidates = preferred
                        .iter()
                        .cloned()
                        .chain(self.state.candidates.drain(..))
                        .filter(|candidate| seen.insert(candidate.text.clone()))
                        .collect();
                }
                self.state.candidates.sort_by_cached_key(|c| {
                    (
                        std::cmp::Reverse(c.is_pinned),
                        std::cmp::Reverse(
                            self.token_choices
                                .get(&(raw.clone(), c.text.clone()))
                                .copied()
                                .unwrap_or(0),
                        ),
                        preserve_sentence && c.text != self.state.preedit,
                        preferred
                            .iter()
                            .position(|term| term.text == c.text)
                            .unwrap_or(usize::MAX),
                        std::cmp::Reverse(context_score(&self.context, &c.text)),
                        std::cmp::Reverse(numeric_classifier_score(&c.text)),
                    )
                });
                if let Some(candidate) = self.state.candidates.first() {
                    self.default_commit = candidate.text.clone();
                    self.state.preedit = self.default_commit.clone();
                } else if contains_han(&self.state.preedit) {
                    self.default_commit = self.state.preedit.clone();
                    self.state.candidates.push(Candidate {
                        text: self.state.preedit.clone(),
                        display_text: self
                            .state
                            .preedit
                            .chars()
                            .last()
                            .map(|character| character.to_string()),
                        kind: CandidateKind::Chinese,
                        is_pinned: false,
                    });
                }
                if contains_han(&self.state.preedit) {
                    // A successfully decoded prefix remains available if later
                    // keys cannot be classified as a complete phonetic sequence.
                    if self
                        .completed_prefixes
                        .last()
                        .is_some_and(|(length, _)| *length == active_end)
                    {
                        self.completed_prefixes.pop();
                    }
                    self.completed_prefixes
                        .push((active_end, self.state.preedit.clone()));
                }
            }
        }
        // Keep completed text editable even when a typo makes the whole
        // reading invalid. Exact English terms and shortcut phrases still
        // take precedence; the raw candidate remains selectable.
        if !self.is_known_english(segment) && !self.snippet_prefix(segment) {
            if let Some((length, prefix)) = self.completed_prefixes.last() {
                if *length <= active_end {
                    let preserved = format!("{prefix}{}", &active_raw[*length..]);
                    if !contains_han(&self.state.preedit) && !self.pending_syllable {
                        self.learnable_candidates = false;
                        self.state.preedit = preserved.clone();
                        self.default_commit = preserved.clone();
                        if !self.pending_syllable {
                            self.state.candidates.push(Candidate {
                                text: preserved,
                                display_text: Some(active_raw[*length..].to_owned()),
                                kind: CandidateKind::Chinese,
                                is_pinned: false,
                            });
                        }
                    }
                }
            }
        }
        if self.state.preedit.is_empty() {
            self.state.preedit = self.default_commit.clone();
        }
        if self.pending_syllable
            && (contains_han(&self.state.preedit) || self.inline_insertion.is_some())
        {
            // Confirm exactly the visible mixed text when a final syllable
            // is unfinished; earlier converted Chinese must not become keys.
            self.default_commit = self.state.preedit.clone();
        }
        if let Some(insertion) = &self.inline_insertion {
            self.editing_cursor = Some(self.state.preedit.chars().count());
            self.state.preedit.push_str(&insertion.suffix);
            self.default_commit.push_str(&insertion.suffix);
            for candidate in &mut self.state.candidates {
                candidate.text.push_str(&insertion.suffix);
            }
            self.learnable_candidates = false;
        }
        self.restore_choices();
        self.state.candidate_reading = Some(raw.clone());
        self.update_tail_raw_candidate(&raw);
        self.state.selection_utf16.location = self.state.preedit.encode_utf16().count();
        self.update_edit_caret();
    }

    fn restore_choices(&mut self) {
        if self.manual_choices.is_empty() && self.ai_choices.is_empty() {
            return;
        }
        let spans = self.prefix_spans();
        let mut text: Vec<char> = self.state.preedit.chars().collect();
        for (index, span) in spans.iter().enumerate() {
            if let Some(choice) = self
                .manual_choices
                .get(&span.start)
                .or_else(|| self.ai_choices.get(&span.start))
            {
                if is_han(text[index]) {
                    text[index] = *choice;
                }
            }
        }
        let text: String = text.into_iter().collect();
        if text != self.state.preedit {
            self.default_commit = text.clone();
            self.state.preedit = text.clone();
            self.state.selection_utf16.location = text.encode_utf16().count();
            self.update_edit_caret();
            self.state
                .candidates
                .retain(|candidate| candidate.text == text || candidate.kind == CandidateKind::Raw);
            if !self
                .state
                .candidates
                .iter()
                .any(|candidate| candidate.kind == CandidateKind::Chinese)
                && !self.pending_syllable
            {
                self.state.candidates.insert(
                    0,
                    Candidate {
                        text: text.clone(),
                        display_text: text.chars().last().map(|c| c.to_string()),
                        kind: CandidateKind::Chinese,
                        is_pinned: false,
                    },
                );
            }
            if let Some((_, prefix)) = self
                .completed_prefixes
                .last_mut()
                .filter(|(len, _)| *len == self.raw.len())
            {
                *prefix = text;
            }
            if self
                .state
                .candidates
                .iter()
                .any(|candidate| candidate.kind == CandidateKind::Raw)
            {
                self.update_tail_raw_candidate(&self.raw_text());
            }
        }
    }

    fn prepare_ai_request(&mut self, tail_only: bool) -> EngineResponse {
        if !self.store.preferences().ai_candidate_ranking_enabled
            || self.input_mode != InputMode::Mixed
            || self.inline_insertion.is_some()
            || self.state.candidates_visible
            || self.pending_syllable
            || self.state.snippet_suggestion.is_some()
        {
            return self.response(true, None);
        }
        let Some(spans) = self.character_spans() else {
            return self.response(true, None);
        };
        let chars: Vec<_> = self.state.preedit.chars().collect();
        // Review the latest syllable first. For contextual follow-up, reuse
        // confident decisions while their displayed character remains the same.
        let review_at = |end: usize| {
            self.ai_reviewed
                .get(&spans[end - 1].end)
                .filter(|review| review.character == chars[end - 1])
        };
        let mut ends: Vec<usize> = (1..=chars.len())
            .filter(|&end| {
                if (tail_only && end != chars.len())
                    || !is_han(chars[end - 1])
                    || self.manual_choices.contains_key(&spans[end - 1].start)
                {
                    return false;
                }
                let Some(review) = review_at(end) else {
                    return true;
                };
                if review.raw_len == self.raw.len() {
                    return false;
                }
                if tail_only {
                    return true;
                }
                let right_count = chars.len() - end;
                review.confidence < AI_REVIEW_CONFIDENCE
                    && (right_count >= 2 || (right_count == 1 && end >= 4))
                    && right_count > review.right_count
                    && review.right_count < 2
            })
            .collect();
        ends.sort_by_key(|&end| {
            (
                end == chars.len(),
                review_at(end).is_none(),
                chars.len() - end < 2,
                std::cmp::Reverse(end),
            )
        });
        let raw = self.raw_text();
        let mut remaining_decodes = 8;
        for end in ends {
            // Try a complete dictionary phrase before a single character.
            // Phrase labels must cover the entire proposed span; suffix-only
            // candidates never become arbitrary multi-character combinations.
            for length in (1..=end.min(3)).rev() {
                let start = end - length;
                if !chars[start..end].iter().all(|c| is_han(*c))
                    || spans[start..end]
                        .iter()
                        .any(|span| self.manual_choices.contains_key(&span.start))
                {
                    continue;
                }
                let range = spans[start].start..spans[end - 1].end;
                let reading = &raw[range.clone()];
                if self
                    .token_pins
                    .iter()
                    .any(|pin| pin.reading == reading || pin.reading == raw)
                {
                    continue;
                }
                let current: String = chars[start..end].iter().collect();
                if !is_traditional_candidate(&current)
                    || self
                        .token_choices
                        .get(&(reading.to_owned(), current.clone()))
                        .copied()
                        .unwrap_or(0)
                        > 0
                {
                    continue;
                }
                if remaining_decodes == 0 {
                    return self.response(true, None);
                }
                remaining_decodes -= 1;
                let Ok(decoded) = self.backend.decode(&self.raw[range]) else {
                    continue;
                };
                if length > 1
                    && !decoded
                        .candidate_labels
                        .iter()
                        .any(|label| label == &current)
                {
                    continue;
                }
                let mut options = vec![current];
                for label in decoded.candidate_labels {
                    if label.chars().count() == length
                        && label.chars().all(is_han)
                        && is_traditional_candidate(&label)
                        && label
                            .chars()
                            .all(|character| self.ai_phrase_characters.contains(&character))
                        && !options.contains(&label)
                        && self
                            .token_choices
                            .get(&(reading.to_owned(), label.clone()))
                            .copied()
                            .unwrap_or(0)
                            == 0
                    {
                        options.push(label);
                        if options.len() == 6 {
                            break;
                        }
                    }
                }
                if options.len() < 2 {
                    continue;
                }
                let left = self
                    .context
                    .chars()
                    .chain(chars[..start].iter().copied())
                    .collect::<Vec<_>>();
                let left: String = left[left.len().saturating_sub(48)..].iter().collect();
                let right: String = chars[end..].iter().take(48).collect();
                if left.is_empty() && right.is_empty() {
                    continue;
                }
                self.revision = self.revision.wrapping_add(1);
                let request = AiRankingRequest {
                    revision: self.revision,
                    left,
                    right,
                    options,
                };
                self.ai_request = Some(request.clone());
                self.ai_target = Some((start, end));
                let mut response = self.response(true, None);
                response.ai_ranking_request = Some(request);
                return response;
            }
        }
        self.response(true, None)
    }

    fn apply_ai_choice(
        &mut self,
        revision: u64,
        choice: usize,
        probability: f64,
        margin: f64,
    ) -> EngineResponse {
        let Some(request) = self.ai_request.take() else {
            return self.response(true, None);
        };
        if revision != self.revision
            || revision != request.revision
            || !self.store.preferences().ai_candidate_ranking_enabled
            || self.state.candidates_visible
            || !(0.0..=1.0).contains(&probability)
            || !(0.0..=1.0).contains(&margin)
        {
            return self.response(true, None);
        }
        let (Some((start, end)), Some(label), Some(spans)) = (
            self.ai_target,
            request.options.get(choice),
            self.character_spans(),
        ) else {
            return self.response(true, None);
        };
        if end > spans.len()
            || start >= end
            || label.chars().count() != end - start
            || !is_traditional_candidate(label)
            || (choice != 0
                && !label
                    .chars()
                    .all(|character| self.ai_phrase_characters.contains(&character)))
            || spans[start..end]
                .iter()
                .any(|span| self.manual_choices.contains_key(&span.start))
        {
            return self.response(true, None);
        }
        let previous: String = self
            .state
            .preedit
            .chars()
            .skip(start)
            .take(end - start)
            .collect();
        // Preserve a recognized developer term against a replacement that
        // changes only part of it. Whole-word alternatives may still compete.
        let splits_technical_word = self.technical_words.iter().any(|word| {
            self.state.preedit.match_indices(word).any(|(offset, _)| {
                let word_start = self.state.preedit[..offset].chars().count();
                let word_end = word_start + word.chars().count();
                start < word_end && end > word_start && (start > word_start || end < word_end)
            })
        });
        let kind = if choice != 0
            && sufficient_ai_confidence(
                label.chars().count(),
                request.left.chars().count(),
                request.right.chars().count(),
                probability,
                margin,
            )
            && previous != *label
            && !splits_technical_word
        {
            for (span, character) in spans[start..end].iter().zip(label.chars()) {
                self.ai_choices.insert(span.start, character);
            }
            self.restore_choices();
            self.learnable_candidates = false;
            AiSelectionKind::Selected
        } else if choice == 0 && probability >= 0.75 {
            AiSelectionKind::Confirmed
        } else {
            AiSelectionKind::Retained
        };
        let selected: String = self
            .state
            .preedit
            .chars()
            .skip(start)
            .take(end - start)
            .collect();
        if !is_traditional_candidate(&selected)
            || (kind == AiSelectionKind::Selected && selected != *label)
        {
            return self.response(true, None);
        }
        // Store confidence in the *displayed* candidate, not the model's
        // rejected favorite. The worker's margin is relative to option zero.
        let confidence = if choice == 0 || kind == AiSelectionKind::Selected {
            probability
        } else {
            (probability - margin).clamp(0.0, 1.0)
        };
        for (index, (span, character)) in spans[start..end].iter().zip(selected.chars()).enumerate()
        {
            self.ai_reviewed.insert(
                span.end,
                AiReview {
                    raw_len: self.raw.len(),
                    right_count: request.right.chars().count() + end - start - index - 1,
                    character,
                    confidence,
                },
            );
        }
        let location = self
            .state
            .preedit
            .chars()
            .take(start)
            .map(char::len_utf16)
            .sum();
        let mut response = self.response(true, None);
        response.ai_selection_notice = Some(AiSelectionNotice {
            kind,
            range_utf16: SelectionUtf16 {
                location,
                length: selected.encode_utf16().count(),
            },
            text: selected,
        });
        response
    }

    fn response(&self, handled: bool, commit: Option<String>) -> EngineResponse {
        let mut response = EngineResponse {
            handled,
            input_mode: self.input_mode,
            commit_text: commit,
            preferences: Some(self.store.preferences()),
            error: self.state.error.clone().or_else(|| self.store.error()),
            ..self.state.clone()
        };
        // Mark the actual character or candidate word instead of sending a
        // zero-width caret, which many IMK clients hide during composition.
        if let Some(cursor) = self
            .editing_cursor
            .filter(|_| self.inline_insertion.is_none())
        {
            let count = response.preedit.chars().count();
            if count > 0 && cursor > 0 {
                let end = (cursor.saturating_sub(1) + 1).min(count);
                let length = if response.candidates_visible {
                    response
                        .selected_index
                        .and_then(|index| response.candidates.get(index))
                        .filter(|candidate| candidate.kind != CandidateKind::Raw)
                        .and_then(|candidate| candidate.display_text.as_ref())
                        .map(|label| label.chars().count())
                        .unwrap_or(1)
                } else {
                    1
                };
                let start = end.saturating_sub(length.max(1));
                response.selection_utf16.location = response
                    .preedit
                    .chars()
                    .take(start)
                    .map(char::len_utf16)
                    .sum();
                response.selection_utf16.length = response
                    .preedit
                    .chars()
                    .skip(start)
                    .take(end - start)
                    .map(char::len_utf16)
                    .sum();
            }
        }
        response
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
        if self.learnable_candidates
            && self.ai_choices.is_empty()
            && self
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
        self.raw.clear();
        self.completed_prefixes.clear();
        self.phonetic_boundaries.clear();
        self.learnable_candidates = false;
        self.token_pins = Arc::default();
        self.token_choices = Arc::default();
        self.state = EngineResponse::default();
        self.pending_syllable = false;
        self.last_syllable_keys = 0;
        self.editing_cursor = None;
        self.inline_insertion = None;
        self.manual_choices.clear();
        self.ai_choices.clear();
        self.ai_request = None;
        self.ai_target = None;
        self.ai_reviewed.clear();
        self.default_commit.clear();
        self.snippet_dismissed = false;
        self.snippet_start_allowed = true;
    }
}

fn sufficient_ai_confidence(
    length: usize,
    left_count: usize,
    right_count: usize,
    probability: f64,
    margin: f64,
) -> bool {
    // A sentence tail has no right context and is frequently an unfinished
    // word. Keep the stricter tail gate even for a strong single-character result.
    if right_count == 0 {
        return left_count >= 3 && probability >= 0.90 && margin >= 0.35;
    }
    if right_count == 1 {
        return left_count >= 3 && probability >= 0.95 && margin >= 0.70;
    }
    let threshold = if length == 1 { 0.90 } else { 0.85 };
    (probability >= threshold && margin >= 0.25)
        || (length == 1 && left_count > 0 && probability >= 0.85 && margin >= 0.55)
}

fn contains_han(text: &str) -> bool {
    text.chars().any(is_han)
}

fn system_english_words() -> &'static HashSet<String> {
    static WORDS: OnceLock<HashSet<String>> = OnceLock::new();
    WORDS.get_or_init(|| {
        std::fs::read_to_string("/usr/share/dict/words")
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|word| word.len() >= 3 && word.bytes().all(|byte| byte.is_ascii_alphabetic()))
            .map(str::to_ascii_lowercase)
            .collect()
    })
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

#[cfg(test)]
mod ai_confidence_tests {
    use super::sufficient_ai_confidence;

    #[test]
    fn bidirectional_context_allows_high_margin_single_character_correction() {
        assert!(sufficient_ai_confidence(1, 2, 2, 0.884, 0.80));
        assert!(!sufficient_ai_confidence(1, 2, 2, 0.884, 0.54));
        assert!(!sufficient_ai_confidence(1, 0, 2, 0.884, 0.80));
        assert!(!sufficient_ai_confidence(1, 2, 1, 0.99, 0.95));
        assert!(sufficient_ai_confidence(1, 5, 1, 0.99, 0.95));
        assert!(sufficient_ai_confidence(2, 5, 1, 0.958, 0.916));
        assert!(!sufficient_ai_confidence(2, 5, 1, 0.94, 0.90));
        assert!(!sufficient_ai_confidence(1, 4, 0, 0.884, 0.80));
        assert!(sufficient_ai_confidence(1, 4, 0, 0.95, 0.80));
        assert!(!sufficient_ai_confidence(2, 2, 2, 0.84, 0.80));
    }
}
