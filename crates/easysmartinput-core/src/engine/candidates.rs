use super::*;

impl Engine {
    pub(super) fn is_pinned(&self, reading: &str, text: &str) -> bool {
        !self.token.pins.is_empty()
            && self.token.pins.contains(&PinnedCandidate {
                reading: reading.to_owned(),
                text: text.to_owned(),
            })
    }

    fn word_pin(
        raw: &str,
        spans: &[std::ops::Range<usize>],
        end: usize,
        candidate: &Candidate,
    ) -> Option<PinnedCandidate> {
        let label = candidate.display_text.as_deref()?;
        if label.is_empty() || !label.chars().all(is_han) {
            return None;
        }
        let start = end.checked_sub(label.chars().count())?;
        let reading = raw.get(spans.get(start)?.start..spans.get(end - 1)?.end)?;
        Some(PinnedCandidate {
            reading: reading.to_owned(),
            text: label.to_owned(),
        })
    }

    pub(super) fn mark_word_pins(
        &mut self,
        raw: &str,
        spans: &[std::ops::Range<usize>],
        end: usize,
    ) {
        if self.token.pins.is_empty() {
            return;
        }
        for candidate in &mut self.buffer.state.candidates {
            if candidate.kind == CandidateKind::Chinese && !candidate.is_pinned {
                candidate.is_pinned = Self::word_pin(raw, spans, end, candidate)
                    .is_some_and(|pin| self.token.pins.contains(&pin));
            }
        }
    }

    pub(super) fn middle_candidates(&mut self) {
        self.buffer.state.candidates.clear();
        let Some(cursor) = self.editor.cursor else {
            return;
        };
        let text: Vec<char> = self.buffer.state.preedit.chars().collect();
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
            .decode(&self.buffer.raw[spans[start].start..spans[target].end])
        else {
            return;
        };
        let raw = self.raw_text();
        let personal =
            self.personal_candidates(&raw, &self.buffer.state.preedit, &spans, target + 1);
        self.buffer
            .state
            .candidates
            .extend(personal.iter().cloned());
        let right: String = text[target + 1..].iter().collect();
        for label in decoded.candidate_labels {
            let length = label.chars().count();
            if length == 0 || length > target + 1 - start || !is_traditional_candidate(&label) {
                continue;
            }
            let left: String = text[..target + 1 - length].iter().collect();
            let choice = format!("{left}{label}{right}");
            if self
                .buffer
                .state
                .candidates
                .iter()
                .any(|candidate| candidate.text == choice)
            {
                continue;
            }
            self.buffer.state.candidates.push(Candidate {
                is_pinned: self.token.pins.contains(&PinnedCandidate {
                    reading: self.raw_text(),
                    text: choice.clone(),
                }),
                text: choice,
                display_text: Some(label),
                kind: CandidateKind::Chinese,
            });
        }
        if !self
            .buffer
            .state
            .candidates
            .iter()
            .any(|candidate| candidate.text == self.buffer.state.preedit)
        {
            self.buffer.state.candidates.insert(
                0,
                Candidate {
                    text: self.buffer.state.preedit.clone(),
                    display_text: Some(text[target].to_string()),
                    kind: CandidateKind::Chinese,
                    is_pinned: self.is_pinned(&raw, &self.buffer.state.preedit),
                },
            );
        }
        self.mark_word_pins(&raw, &spans, target + 1);
        self.buffer
            .state
            .candidates
            .sort_by_cached_key(|candidate| {
                let length = candidate
                    .display_text
                    .as_deref()
                    .unwrap_or("")
                    .chars()
                    .count();
                let count = if length > 0 && length <= target + 1 {
                    let reading =
                        raw[spans[target + 1 - length].start..spans[target].end].to_owned();
                    self.token
                        .choices
                        .get(&(reading, candidate.display_text.clone().unwrap_or_default()))
                        .copied()
                        .unwrap_or(0)
                } else {
                    0
                };
                (
                    !candidate.is_pinned,
                    !personal.iter().any(|term| term.text == candidate.text),
                    candidate.text != self.buffer.state.preedit,
                    std::cmp::Reverse(count),
                )
            });
        if let Some(candidate) = self.raw_candidate(&raw, spans[target].clone(), target..target + 1)
        {
            self.buffer.state.candidates.push(candidate);
        }
        self.buffer.state.candidate_reading = Some(raw);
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
        let mut text: String = self
            .buffer
            .state
            .preedit
            .chars()
            .take(characters.start)
            .collect();
        text.push_str(reading);
        text.extend(self.buffer.state.preedit.chars().skip(characters.end));
        Some(Candidate {
            text,
            display_text: Some(reading.to_owned()),
            kind: CandidateKind::Raw,
            is_pinned: false,
        })
    }

    pub(super) fn update_tail_raw_candidate(&mut self, raw: &str) {
        self.buffer
            .state
            .candidates
            .retain(|candidate| candidate.kind != CandidateKind::Raw);
        let end = self.active_raw_end();
        let segment_start = self.literal_segment_start();
        if end == segment_start {
            return;
        }
        let active = self
            .editor
            .insertion
            .as_ref()
            .and_then(|insertion| self.buffer.state.preedit.strip_suffix(&insertion.suffix))
            .unwrap_or(&self.buffer.state.preedit);
        let Some(last) = active.chars().last() else {
            return;
        };
        let characters = active.chars().count();
        let (key_start, character_start) = if is_han(last) && self.buffer.last_syllable_keys > 0 {
            (
                end.saturating_sub(self.buffer.last_syllable_keys)
                    .max(segment_start),
                characters - 1,
            )
        } else if self.buffer.pending_syllable || is_han(last) {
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
            self.buffer.state.candidates.push(candidate);
        }
    }

    pub(super) fn add_emoji_candidates(&mut self) {
        if !self.token.settings.preferences.emoji_enabled
            || self.buffer.pending_syllable
            || self
                .editor
                .cursor
                .is_some_and(|cursor| cursor != self.buffer.state.preedit.chars().count())
            || self.buffer.state.candidates.is_empty()
        {
            return;
        }
        if let Some((prefix, icons)) = crate::suggestions::emoji_suffix(&self.buffer.state.preedit)
        {
            let choices = icons.split_whitespace().map(|icon| Candidate {
                text: format!("{prefix}{icon}"),
                display_text: Some(icon.to_owned()),
                kind: CandidateKind::Emoji,
                is_pinned: false,
            });
            self.buffer.state.candidates.splice(1..1, choices);
        }
    }

    pub(super) fn choose_candidate(&mut self, index: usize) -> EngineResponse {
        let candidate = self.buffer.state.candidates[index].clone();
        if matches!(candidate.kind, CandidateKind::Raw | CandidateKind::Emoji) {
            self.buffer.state.selected_index = Some(index);
            return self.commit(false, true);
        }
        self.finish_inline_insertion();
        if self.editor.cursor.is_none() {
            self.editor.cursor = Some(self.buffer.state.preedit.chars().count());
        }
        self.select_middle_candidate(index)
    }

    fn select_middle_candidate(&mut self, index: usize) -> EngineResponse {
        let candidate = self.buffer.state.candidates[index].clone();
        if let (Some(cursor), Some(label), Some(spans)) = (
            self.editor.cursor,
            candidate.display_text.as_deref(),
            self.character_spans(),
        ) {
            let end = cursor.min(spans.len()).max(1);
            let start = end.saturating_sub(label.chars().count());
            let old: Vec<_> = self.buffer.state.preedit.chars().collect();
            let replacement: Vec<_> = candidate.text.chars().collect();
            if replacement.len() == spans.len() {
                for (position, (before, after)) in old.iter().zip(&replacement).enumerate() {
                    if is_han(*after) && (before != after || (start..end).contains(&position)) {
                        self.editor
                            .manual_choices
                            .insert(spans[position].start, *after);
                        self.ai.choices.remove(&spans[position].start);
                    }
                }
                if start < end && end <= spans.len() {
                    let raw = self.raw_text();
                    let reading = &raw[spans[start].start..spans[end - 1].end];
                    let _ = self.store.record_with_snapshot(
                        reading,
                        label,
                        Some(&mut self.token.choices),
                    );
                }
            }
        }
        self.buffer.state.preedit = candidate.text;
        self.buffer.default_commit = self.buffer.state.preedit.clone();
        self.buffer.state.candidates_visible = false;
        self.buffer.state.selected_index = None;
        self.buffer.state.candidates.clear();
        self.buffer.learnable_candidates = false;
        self.update_edit_caret();
        self.response(true, None)
    }

    pub(super) fn set_pinned_candidate(
        &mut self,
        reading: String,
        text: String,
        pinned: bool,
    ) -> EngineResponse {
        let is_current = !self.buffer.raw.is_empty() && self.raw_text() == reading;
        if pinned
            && is_current
            && self
                .buffer
                .state
                .candidates
                .iter()
                .any(|candidate| candidate.text == text && candidate.kind == CandidateKind::Raw)
        {
            return self.settings_response(Some(EngineError("原文候選不提供置頂".into())));
        }
        let selected = self
            .buffer
            .state
            .selected_index
            .and_then(|index| self.buffer.state.candidates.get(index))
            .map(|candidate| candidate.text.clone())
            .unwrap_or_else(|| self.buffer.default_commit.clone());
        let visible = self.buffer.state.candidates_visible;
        let mut pin = PinnedCandidate { reading, text };
        // Older versions saved the full composition. Keep those entries removable.
        if visible && is_current && (pinned || !self.token.pins.contains(&pin)) {
            if let Some(candidate) = self.buffer.state.candidates.iter().find(|candidate| {
                candidate.kind == CandidateKind::Chinese && candidate.text == pin.text
            }) {
                let spans = self.prefix_spans();
                let end = self.editor.cursor.unwrap_or(spans.len()).max(1);
                if let Some(word) = Self::word_pin(&pin.reading, &spans, end, candidate) {
                    pin = word;
                }
            }
        }
        let result = self.store.set_pinned_candidate(pin, pinned);
        if let Err(error) = result {
            let mut response = self.response(true, None);
            response.error = Some(error.to_string());
            return response;
        }
        if is_current {
            self.token.pins = self.store.pinned_snapshot();
            if self.editor.cursor.is_some() {
                self.middle_candidates();
                if visible {
                    self.add_emoji_candidates();
                }
                self.buffer.state.candidates_visible = visible;
                self.buffer.state.selected_index = if visible {
                    self.buffer
                        .state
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
            self.buffer.state.candidates_visible = visible;
            if visible {
                self.buffer.state.selected_index = self
                    .buffer
                    .state
                    .candidates
                    .iter()
                    .position(|candidate| candidate.text == selected);
                if self.buffer.state.selected_index.is_some() {
                    self.buffer.state.preedit = selected;
                    self.buffer.state.selection_utf16.location =
                        self.buffer.state.preedit.encode_utf16().count();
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

    // Preserve an already ranked term when Chewing resegments a longer sentence.
    pub(super) fn retain_professional_terms(&mut self, raw: &str, result: &mut ZhuyinResult) {
        let mask = self.token.settings.preferences.domain_mask();
        if mask == 0 {
            return;
        }
        let Some(domains) = self.resources.domains() else {
            return;
        };
        // Only standalone terms can override sentence segmentation. Reuse the
        // longest confirmed prefix and avoid rescanning the entire paragraph.
        let checks = &mut self.segments.professional_prefix_checks;
        let Some(term) = self
            .segments
            .completed_prefixes
            .iter()
            .take_while(|(end, _)| *end < raw.len() && *end <= 48)
            .filter_map(|(end, prefix)| {
                let reading = &raw[..*end];
                let matched = match checks.get(end) {
                    Some(check) if check.reading == reading && check.text == *prefix => {
                        check.matched
                    }
                    _ => {
                        let matched = domains.matches(reading, mask).any(|word| word == prefix);
                        checks.insert(
                            *end,
                            super::segments::ProfessionalPrefixCheck {
                                reading: reading.to_owned(),
                                text: prefix.clone(),
                                matched,
                            },
                        );
                        matched
                    }
                };
                matched.then_some(prefix)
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

    pub(super) fn professional_candidates(&self, raw: &str) -> Vec<Candidate> {
        if self.token.settings.preferences.domain_mask() == 0 {
            return Vec::new();
        }
        let Some(domains) = self.resources.domains() else {
            return Vec::new();
        };
        let spans = self.prefix_spans();
        if spans.last().is_none_or(|span| span.end != raw.len()) {
            return Vec::new();
        }
        let mut candidates = Vec::new();
        for start in (spans.len().saturating_sub(12)..spans.len().saturating_sub(1)).rev() {
            let reading = &raw[spans[start].start..];
            if !self.buffer.state.preedit.chars().skip(start).all(is_han) {
                break;
            }
            let words = domains.matches(reading, self.token.settings.preferences.domain_mask());
            for word in words {
                let prefix: String = self.buffer.state.preedit.chars().take(start).collect();
                let text = format!("{prefix}{word}");
                candidates.push(Candidate {
                    is_pinned: self.token.pins.contains(&PinnedCandidate {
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
}
