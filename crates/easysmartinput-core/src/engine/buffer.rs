use super::*;
#[derive(Default)]
pub(super) struct CompositionBuffer {
    pub(super) raw: Vec<KeyStroke>,
    pub(super) state: EngineResponse,
    pub(super) pending_syllable: bool,
    pub(super) last_syllable_keys: usize,
    pub(super) default_commit: String,
    pub(super) learnable_candidates: bool,
}

impl Engine {
    pub(super) fn raw_text(&self) -> String {
        self.buffer
            .raw
            .iter()
            .map(|k| if k.key == Key::Space { " " } else { &k.text })
            .collect()
    }

    // A literal space is an internal raw-key boundary, distinct from Space
    // completing a first-tone Zhuyin syllable. Nothing is sent to the host.
    pub(super) fn refresh(&mut self) {
        if self.buffer.raw.is_empty() {
            self.clear();
            return;
        }
        let raw = self.raw_text();
        let active_end = self.active_raw_end();
        let active_raw = &raw[..active_end];
        let segment_start = self.literal_segment_start();
        let segment = &active_raw[segment_start..];
        let prefix = self.segment_prefix(segment_start).to_owned();
        let retained = self.visible_personal_phrases(active_raw, active_end);
        let previous = if retained.is_empty() {
            String::new()
        } else {
            std::mem::take(&mut self.buffer.state.preedit)
        };
        let was_pending = self.buffer.pending_syllable;
        self.buffer.state = EngineResponse::default();
        self.buffer.pending_syllable = false;
        self.buffer.last_syllable_keys = 0;
        self.buffer.default_commit = format!("{prefix}{segment}");
        self.buffer.learnable_candidates = false;
        if self.editor.insertion.is_none()
            && self.token.settings.preferences.snippets_enabled
            && !self.token.snippet_dismissed
        {
            self.buffer.state.snippet_suggestion =
                self.token
                    .settings
                    .snippets
                    .get(segment)
                    .map(|expansion| TextSnippet {
                        trigger: segment.to_owned(),
                        expansion: expansion.clone(),
                    });
        }
        if self.input_mode == InputMode::English {
            self.buffer.state.preedit = raw;
            self.buffer.state.selection_utf16.location =
                self.buffer.state.preedit.encode_utf16().count();
            return;
        }
        let interpretation = self.interpret(segment);
        let decoded = if segment.is_empty() || self.continues_number(segment_start, segment) {
            None
        } else if interpretation != Interpretation::English {
            self.buffer.learnable_candidates = true;
            self.backend
                .decode(&self.buffer.raw[segment_start..active_end])
                .ok()
                .map(|mut result| {
                    result.preedit.insert_str(0, &prefix);
                    for candidate in &mut result.candidates {
                        candidate.insert_str(0, &prefix);
                    }
                    result
                })
                .or_else(|| {
                    let mixed = self.mixed_decode(active_raw, segment_start, &prefix);
                    // A rejected tone leaves the physical keys visible. Start the next
                    // syllable separately, even when the rejected keys look like English.
                    if was_pending
                        && segment.ends_with(['3', '4', '6', '7'])
                        && mixed
                            .as_ref()
                            .is_none_or(|r| r.last_syllable_keys == 0 && !r.syllable_pending)
                    {
                        self.segments.phonetic_boundaries.insert(active_end);
                    }
                    mixed
                })
        } else {
            self.mixed_decode(active_raw, segment_start, &prefix)
        };
        if let Some(mut result) = decoded {
            self.retain_professional_terms(active_raw, &mut result);
            super::user_dictionary::retain_personal_phrases(&mut result, &previous, &retained);
            self.buffer.pending_syllable = result.syllable_pending;
            self.buffer.last_syllable_keys = result.last_syllable_keys;
            self.buffer.state.preedit = traditional_fallback(&result.preedit);
            if !self.buffer.pending_syllable && !result.candidates.is_empty() {
                self.buffer.state.candidates = result
                    .candidates
                    .into_iter()
                    .zip(result.candidate_labels)
                    .filter(|(text, label)| {
                        text != &raw
                            && is_traditional_candidate(text)
                            && is_traditional_candidate(label)
                    })
                    .map(|(text, label)| Candidate {
                        is_pinned: self.token.pins.contains(&PinnedCandidate {
                            reading: raw.clone(),
                            text: text.clone(),
                        }),
                        text,
                        display_text: Some(label),
                        kind: CandidateKind::Chinese,
                    })
                    .collect();
                let personal = if self.token.settings.user_phrases.entries.is_empty() {
                    Vec::new()
                } else {
                    let spans = self.prefix_spans();
                    if spans.last().is_some_and(|span| span.end == active_end) {
                        self.personal_candidates(
                            active_raw,
                            &self.buffer.state.preedit,
                            &spans,
                            spans.len(),
                        )
                    } else {
                        Vec::new()
                    }
                };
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
                if !preferred.is_empty() || !personal.is_empty() {
                    let mut seen = HashSet::new();
                    self.buffer.state.candidates = personal
                        .iter()
                        .chain(preferred.iter())
                        .cloned()
                        .chain(self.buffer.state.candidates.drain(..))
                        .filter(|candidate| {
                            seen.insert((candidate.text.clone(), candidate.display_text.clone()))
                        })
                        .collect();
                }
                if !self.token.pins.is_empty() {
                    let spans = self.prefix_spans();
                    if spans.last().is_some_and(|span| span.end == active_end) {
                        self.mark_word_pins(active_raw, &spans, spans.len());
                    }
                }
                self.buffer.state.candidates.sort_by_cached_key(|c| {
                    (
                        std::cmp::Reverse(c.is_pinned),
                        !personal.iter().any(|term| term.text == c.text),
                        std::cmp::Reverse(
                            self.token
                                .choices
                                .get(&(raw.clone(), c.text.clone()))
                                .copied()
                                .unwrap_or(0),
                        ),
                        preserve_sentence && c.text != self.buffer.state.preedit,
                        preferred
                            .iter()
                            .position(|term| term.text == c.text)
                            .unwrap_or(usize::MAX),
                        std::cmp::Reverse(context_score(&self.context, &c.text)),
                        std::cmp::Reverse(numeric_classifier_score(&c.text)),
                    )
                });
                if let Some(candidate) = self.buffer.state.candidates.first() {
                    self.buffer.default_commit = candidate.text.clone();
                    self.buffer.state.preedit = self.buffer.default_commit.clone();
                } else if contains_han(&self.buffer.state.preedit) {
                    self.buffer.default_commit = self.buffer.state.preedit.clone();
                    self.buffer.state.candidates.push(Candidate {
                        text: self.buffer.state.preedit.clone(),
                        display_text: self
                            .buffer
                            .state
                            .preedit
                            .chars()
                            .last()
                            .map(|character| character.to_string()),
                        kind: CandidateKind::Chinese,
                        is_pinned: self.is_pinned(&raw, &self.buffer.state.preedit),
                    });
                }
                if contains_han(&self.buffer.state.preedit) {
                    // A successfully decoded prefix remains available if later
                    // keys cannot be classified as a complete phonetic sequence.
                    if self
                        .segments
                        .completed_prefixes
                        .last()
                        .is_some_and(|(length, _)| *length == active_end)
                    {
                        self.segments.completed_prefixes.pop();
                    }
                    self.segments
                        .completed_prefixes
                        .push((active_end, self.buffer.state.preedit.clone()));
                }
            }
        }
        // Keep completed text editable even when a typo makes the whole
        // reading invalid. Exact English terms and shortcut phrases still
        // take precedence; the raw candidate remains selectable.
        if !self.is_known_english(segment) && !self.snippet_prefix(segment) {
            if let Some((length, prefix)) = self.segments.completed_prefixes.last() {
                if *length <= active_end {
                    let preserved = format!("{prefix}{}", &active_raw[*length..]);
                    if !contains_han(&self.buffer.state.preedit) && !self.buffer.pending_syllable {
                        self.buffer.learnable_candidates = false;
                        self.buffer.state.preedit = preserved.clone();
                        self.buffer.default_commit = preserved.clone();
                        if !self.buffer.pending_syllable {
                            self.buffer.state.candidates.push(Candidate {
                                text: preserved,
                                display_text: Some(active_raw[*length..].to_owned()),
                                kind: CandidateKind::Chinese,
                                is_pinned: self.is_pinned(&raw, &self.buffer.state.preedit),
                            });
                        }
                    }
                }
            }
        }
        if self.buffer.state.preedit.is_empty() {
            self.buffer.state.preedit = self.buffer.default_commit.clone();
        }
        if self.buffer.pending_syllable
            && (contains_han(&self.buffer.state.preedit) || self.editor.insertion.is_some())
        {
            // Confirm exactly the visible mixed text when a final syllable
            // is unfinished; earlier converted Chinese must not become keys.
            self.buffer.default_commit = self.buffer.state.preedit.clone();
        }
        if let Some(insertion) = &self.editor.insertion {
            self.editor.cursor = Some(self.buffer.state.preedit.chars().count());
            self.buffer.state.preedit.push_str(&insertion.suffix);
            self.buffer.default_commit.push_str(&insertion.suffix);
            for candidate in &mut self.buffer.state.candidates {
                candidate.text.push_str(&insertion.suffix);
            }
            self.buffer.learnable_candidates = false;
        }
        self.restore_choices();
        self.buffer.state.candidate_reading = Some(raw.clone());
        self.update_tail_raw_candidate(&raw);
        self.buffer.state.selection_utf16.location =
            self.buffer.state.preedit.encode_utf16().count();
        self.update_edit_caret();
    }

    pub(super) fn restore_choices(&mut self) {
        if self.editor.manual_choices.is_empty() && self.ai.choices.is_empty() {
            return;
        }
        let spans = self.prefix_spans();
        let mut text: Vec<char> = self.buffer.state.preedit.chars().collect();
        let mut stale_ai_starts: Vec<usize> = Vec::new();
        for (index, span) in spans.iter().enumerate() {
            if index >= text.len() || !is_han(text[index]) {
                continue;
            }
            if let Some(&manual) = self.editor.manual_choices.get(&span.start) {
                text[index] = manual;
            } else if let Some(&ai_choice) = self.ai.choices.get(&span.start) {
                // 若後續輸入已由詞庫新組成完整多字詞，而舊的單字 AI 覆寫會拆毀該詞，
                // 應清除過期 AI 覆寫以防止錯字骨牌鎖死。
                if ai_choice != text[index]
                    && self.splits_dictionary_phrase(&text, &spans, index, ai_choice)
                {
                    stale_ai_starts.push(span.start);
                } else {
                    text[index] = ai_choice;
                }
            }
        }
        for start in stale_ai_starts {
            self.ai.choices.remove(&start);
        }
        let text: String = text.into_iter().collect();
        if text != self.buffer.state.preedit {
            self.buffer.default_commit = text.clone();
            self.buffer.state.preedit = text.clone();
            self.buffer.state.selection_utf16.location = text.encode_utf16().count();
            self.update_edit_caret();
            self.buffer
                .state
                .candidates
                .retain(|candidate| candidate.text == text || candidate.kind == CandidateKind::Raw);
            if !self
                .buffer
                .state
                .candidates
                .iter()
                .any(|candidate| candidate.kind == CandidateKind::Chinese)
                && !self.buffer.pending_syllable
            {
                self.buffer.state.candidates.insert(
                    0,
                    Candidate {
                        text: text.clone(),
                        display_text: text.chars().last().map(|c| c.to_string()),
                        kind: CandidateKind::Chinese,
                        is_pinned: self.is_pinned(&self.raw_text(), &text),
                    },
                );
            }
            if let Some((_, prefix)) = self
                .segments
                .completed_prefixes
                .last_mut()
                .filter(|(len, _)| *len == self.buffer.raw.len())
            {
                *prefix = text;
            }
            if self
                .buffer
                .state
                .candidates
                .iter()
                .any(|candidate| candidate.kind == CandidateKind::Raw)
            {
                self.update_tail_raw_candidate(&self.raw_text());
            }
        }
    }
}
