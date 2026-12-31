use super::*;
pub(super) struct ProfessionalPrefixCheck {
    pub(super) reading: String,
    pub(super) text: String,
    pub(super) matched: bool,
}

#[derive(Default)]
pub(super) struct MixedSegmenter {
    pub(super) completed_prefixes: Vec<(usize, String)>,
    pub(super) professional_prefix_checks: HashMap<usize, ProfessionalPrefixCheck>,
    pub(super) phonetic_boundaries: BTreeSet<usize>,
}

impl Engine {
    pub(super) fn interpret(&self, raw: &str) -> Interpretation {
        recognize_with(raw, |word| {
            self.resources.base_terms.contains(word) || self.token.settings.terms.contains_key(word)
        })
    }

    pub(super) fn literal_segment_start(&self) -> usize {
        let start = self
            .editor
            .insertion
            .as_ref()
            .map_or(0, |insertion| insertion.start);
        self.buffer.raw[start..self.active_raw_end()]
            .iter()
            .rposition(|key| key.key == Key::Literal && key.text == " ")
            .map_or(start, |index| start + index + 1)
    }

    pub(super) fn segment_prefix(&self, start: usize) -> &str {
        if let Some(insertion) = &self.editor.insertion {
            if start == insertion.start {
                return &insertion.prefix;
            }
        }
        if start == 0 {
            return "";
        }
        self.segments
            .completed_prefixes
            .iter()
            .rev()
            .find(|(length, _)| *length == start)
            .map_or("", |(_, text)| text.as_str())
    }

    pub(super) fn append_literal_space(&mut self) {
        let text = self
            .editor
            .insertion
            .as_ref()
            .and_then(|insertion| self.buffer.state.preedit.strip_suffix(&insertion.suffix))
            .unwrap_or(&self.buffer.state.preedit)
            .to_owned();
        self.append_literal_space_with_prefix(text);
    }

    pub(super) fn append_literal_space_with_prefix(&mut self, mut text: String) {
        text.push(' ');
        self.insert_composition_key(KeyStroke {
            key: Key::Literal,
            text: " ".into(),
            modifiers: Modifiers::default(),
        });
        self.segments
            .completed_prefixes
            .push((self.active_raw_end(), text));
        self.editor.cursor = None;
        self.editor.highlight_at_end = false;
        self.token.snippet_dismissed = false;
        self.refresh();
    }

    /// 當未完成注音音節全部由英文字母組成，且補上空白鍵（第一聲）無法解出任何合法漢字時
    /// （例如 `ci`→`ㄏㄛ`、`di`→`ㄎㄛ`、`to`→`ㄔㄟ`），改將該段視為字面英文並以空白分隔，
    /// 避免 Chewing 靜默丟棄無效音節而吃掉使用者輸入的英文詞彙。
    pub(super) fn pending_english_literal_prefix_before_space(&mut self) -> Option<String> {
        if self.input_mode != InputMode::Mixed || !self.buffer.pending_syllable {
            return None;
        }
        let raw = self.raw_text();
        let active_end = self.active_raw_end();
        let active_raw = &raw[..active_end];
        let segment_start = self.literal_segment_start();
        if active_end <= segment_start {
            return None;
        }
        let last_tone = self.buffer.raw[segment_start..active_end]
            .iter()
            .rposition(|k| {
                k.key == Key::Space
                    || (k.key == Key::Character
                        && k.text.len() == 1
                        && b"3467".contains(&k.text.as_bytes()[0]))
            })
            .map_or(segment_start, |idx| segment_start + idx + 1);
        let last_completed = self
            .segments
            .completed_prefixes
            .iter()
            .rev()
            .find(|(len, _)| *len >= segment_start && *len < active_end)
            .map_or(segment_start, |(len, _)| *len);
        let last_boundary = self
            .segments
            .phonetic_boundaries
            .iter()
            .rev()
            .find(|&&b| b >= segment_start && b < active_end)
            .copied()
            .unwrap_or(segment_start);
        let pending_start = last_tone.max(last_completed).max(last_boundary);
        let pending_raw = &active_raw[pending_start..active_end];
        if pending_raw.is_empty() || !pending_raw.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let mut trial = self.buffer.raw[pending_start..active_end].to_vec();
        trial.push(KeyStroke::space());
        let valid_first_tone = self.backend.decode(&trial).is_ok_and(|decoded| {
            !decoded.syllable_pending
                && !decoded.preedit.is_empty()
                && decoded.preedit.chars().all(is_han)
        });
        if valid_first_tone {
            return None;
        }
        let active_preedit = self
            .editor
            .insertion
            .as_ref()
            .and_then(|insertion| self.buffer.state.preedit.strip_suffix(&insertion.suffix))
            .unwrap_or(&self.buffer.state.preedit);
        let completed_head = active_preedit.trim_end_matches(|ch: char| {
            ('\u{3105}'..='\u{3129}').contains(&ch) || matches!(ch, 'ˊ' | 'ˇ' | 'ˋ' | '˙')
        });
        Some(format!("{completed_head}{pending_raw}"))
    }

    // A previously completed Chinese segment may itself contain earlier
    // English segments. Extend it without reinterpreting the entire token.
    pub(super) fn mixed_decode(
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
        for &boundary in self.segments.phonetic_boundaries.iter().rev() {
            if boundary <= segment_start
                || boundary >= raw.len()
                || !phonetic_sequence(&raw[boundary..])
            {
                continue;
            }
            let (offset, head) = self
                .segments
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
                        self.segments
                            .completed_prefixes
                            .iter()
                            .rev()
                            .find(|(len, text)| {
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
            if let Ok(mut tail) = self.backend.decode(&self.buffer.raw[start..raw.len()]) {
                self.buffer.learnable_candidates = contains_han(&tail.preedit);
                tail.preedit.insert_str(0, &literal);
                for candidate in &mut tail.candidates {
                    candidate.insert_str(0, &literal);
                }
                return Some(tail);
            }
        }
        // Only copy checkpoints when an existing phonetic run cannot continue.
        let prefixes: Vec<_> = self
            .segments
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
                self.buffer.learnable_candidates = contains_han(&tail.preedit);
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
            self.buffer.learnable_candidates = contains_han(&result.preedit);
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
                self.buffer.learnable_candidates = self.is_known_english(suffix)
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
            .decode(&self.buffer.raw[offset + end..offset + raw.len()])
            .ok()?;
        if result.preedit.is_empty() {
            return None;
        }
        self.segments.phonetic_boundaries.insert(offset + end);
        result.preedit.insert_str(0, number);
        for candidate in &mut result.candidates {
            candidate.insert_str(0, number);
        }
        Some(result)
    }

    pub(super) fn is_known_english(&self, text: &str) -> bool {
        let word = text.to_ascii_lowercase();
        self.resources.base_terms.contains(&word) || self.token.settings.terms.contains_key(&word)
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
    pub(super) fn complete_english_first_tone_boundary(&mut self) -> bool {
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
            .segments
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
                    let mut complete = self.buffer.raw[boundary..raw.len()].to_vec();
                    complete.push(KeyStroke::space());
                    if let Ok(decoded) = self.backend.decode(&complete) {
                        if !decoded.syllable_pending
                            && !decoded.preedit.is_empty()
                            && decoded.preedit.chars().all(is_han)
                        {
                            self.segments.phonetic_boundaries.insert(boundary);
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
                let established = self.segments.phonetic_boundaries.contains(&boundary);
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
                let Ok(mut result) = self
                    .backend
                    .decode(&self.buffer.raw[boundary..offset + raw.len()])
                else {
                    continue;
                };
                if result.preedit.is_empty()
                    || (!established && !strong_key && tones < 2 && !contains_han(&result.preedit))
                {
                    continue;
                }
                self.segments.phonetic_boundaries.insert(boundary);
                result.preedit.insert_str(0, prefix);
                for candidate in &mut result.candidates {
                    candidate.insert_str(0, prefix);
                }
                return Some(result);
            }
        }
        None
    }
}
pub(super) fn system_english_words() -> &'static HashSet<String> {
    static WORDS: OnceLock<HashSet<String>> = OnceLock::new();
    WORDS.get_or_init(|| {
        // A minimal boundary lexicon also works on hosts without a Unix dictionary.
        let built_in = "english hello computer laptop desktop keyboard mouse screen monitor
            welcome thanks sorry please message email meeting office today tomorrow morning
            evening weekend lunch dinner coffee water home work school student teacher
            language chinese japanese french german spanish music movie video photo picture
            phone tablet camera internet website browser password account service support
            report document project product company customer business team manager design
            download upload install update version system application program software
            hardware printer network folder file data table model example question answer";
        #[cfg(unix)]
        let local = std::fs::read_to_string("/usr/share/dict/words").unwrap_or_default();
        #[cfg(not(unix))]
        let local = String::new();
        let words = if local.is_empty() {
            built_in
        } else {
            local.as_str()
        };
        words
            .split_ascii_whitespace()
            .map(str::trim)
            .filter(|word| word.len() >= 3 && word.bytes().all(|byte| byte.is_ascii_alphabetic()))
            .map(str::to_ascii_lowercase)
            .collect()
    })
}
