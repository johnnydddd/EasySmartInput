use super::*;
#[derive(Default)]
pub(super) struct InlineEditor {
    pub(super) cursor: Option<usize>,
    pub(super) highlight_at_end: bool,
    pub(super) insertion: Option<InlineInsertion>,
    pub(super) manual_choices: HashMap<usize, char>,
}
pub(super) struct InlineInsertion {
    pub(super) start: usize,
    suffix_keys: usize,
    pub(super) prefix: String,
    pub(super) suffix: String,
}

impl Engine {
    // Map the completed composition back to physical keys. Latin letters
    // and numbers consume one literal key; each Han character consumes
    // its completed Zhuyin syllable, including the tone key.
    pub(super) fn character_spans(&self) -> Option<Vec<std::ops::Range<usize>>> {
        let spans = self.prefix_spans();
        (spans.len() == self.buffer.state.preedit.chars().count()
            && spans.last().map_or(0, |span| span.end) == self.buffer.raw.len())
        .then_some(spans)
    }

    pub(super) fn prefix_spans(&self) -> Vec<std::ops::Range<usize>> {
        let raw = self.raw_text();
        let mut offset = 0;
        let mut spans = Vec::new();
        for character in self.buffer.state.preedit.chars() {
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

    pub(super) fn update_edit_caret(&mut self) {
        if let Some(cursor) = self.editor.cursor {
            self.buffer.state.selection_utf16.location = self
                .buffer
                .state
                .preedit
                .chars()
                .take(cursor)
                .map(char::len_utf16)
                .sum();
            self.buffer.state.selection_utf16.length = 0;
        }
    }

    pub(super) fn highlighted_characters(&self) -> Option<std::ops::Range<usize>> {
        let cursor = self.editor.cursor?;
        let state = &self.buffer.state;
        let count = state.preedit.chars().count();
        if self.editor.insertion.is_some()
            || cursor == 0
            || count == 0
            || (cursor >= count && !self.editor.highlight_at_end && !state.candidates_visible)
        {
            return None;
        }
        let end = cursor.min(count);
        let length = if state.candidates_visible {
            state
                .selected_index
                .and_then(|index| state.candidates.get(index))
                .filter(|candidate| candidate.kind != CandidateKind::Raw)
                .and_then(|candidate| candidate.display_text.as_ref())
                .map_or(1, |label| label.chars().count().max(1))
        } else {
            1
        };
        Some(end.saturating_sub(length)..end)
    }

    pub(super) fn edit_boundary(&self) -> Option<usize> {
        self.highlighted_characters()
            .map(|range| range.start)
            .or(self.editor.cursor)
    }

    pub(super) fn move_edit_cursor(&mut self, left: bool) {
        let count = self.buffer.state.preedit.chars().count();
        let current = self.edit_boundary().unwrap_or(count);
        self.finish_inline_insertion();
        let next = if left {
            current.saturating_sub(1)
        } else {
            (current + 1).min(count)
        };
        // Internally the cursor stores the end of the highlighted character.
        self.set_edit_cursor((next + 1).min(count), next + 1 == count);
    }

    pub(super) fn set_edit_cursor(&mut self, cursor: usize, highlight_at_end: bool) {
        self.editor.cursor = Some(cursor);
        self.editor.highlight_at_end = highlight_at_end;
        self.buffer.state.candidates_visible = false;
        self.buffer.state.selected_index = None;
        self.buffer.state.candidates.clear();
        self.buffer.state.snippet_suggestion = None;
        self.token.snippet_dismissed = true;
        self.buffer.default_commit = self.buffer.state.preedit.clone();
        self.buffer.learnable_candidates = false;
        self.update_edit_caret();
    }

    pub(super) fn delete_at_cursor(&mut self) {
        let Some(cursor) = self.editor.cursor else {
            return;
        };
        let boundary = self.edit_boundary().unwrap_or(cursor);
        let Some(index) = boundary.checked_sub(1) else {
            return;
        };
        let Some(spans) = self.character_spans() else {
            return;
        };
        self.delete_character(&spans, index, cursor - 1);
    }

    pub(super) fn delete_character(
        &mut self,
        spans: &[std::ops::Range<usize>],
        index: usize,
        cursor_after_delete: usize,
    ) {
        self.remove_composition_keys(spans[index].clone());
        let mut characters: Vec<char> = self.buffer.state.preedit.chars().collect();
        characters.remove(index);
        if self.buffer.raw.is_empty() {
            self.clear();
            return;
        }
        self.buffer.state.preedit = characters.into_iter().collect();
        self.buffer.default_commit = self.buffer.state.preedit.clone();
        self.rebuild_composition_checkpoints();
        self.set_edit_cursor(cursor_after_delete, self.editor.highlight_at_end);
        self.buffer.state.candidate_reading = Some(self.raw_text());
    }

    fn remove_composition_keys(&mut self, removed: std::ops::Range<usize>) {
        self.buffer.raw.drain(removed.clone());
        self.ai.reviewed.clear();
        for choices in [&mut self.editor.manual_choices, &mut self.ai.choices] {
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
        self.segments.phonetic_boundaries = self
            .segments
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
        self.segments.completed_prefixes.clear();
        // The raw indices can move after a middle edit. Keep the visible text
        // aligned with its readings, including separator spaces.
        let mut prefix = String::new();
        for (span, character) in self
            .prefix_spans()
            .into_iter()
            .zip(self.buffer.state.preedit.chars())
        {
            prefix.push(character);
            if is_han(character) || self.buffer.raw[span.start].key == Key::Literal {
                self.segments
                    .completed_prefixes
                    .push((span.end, prefix.clone()));
            }
        }
    }

    pub(super) fn begin_inline_insertion(&mut self) {
        if self.editor.insertion.is_some() {
            return;
        }
        let Some(cursor) = self.edit_boundary() else {
            return;
        };
        self.begin_inline_insertion_at(cursor);
    }

    pub(super) fn begin_inline_insertion_at(&mut self, cursor: usize) {
        self.editor.cursor = None;
        self.editor.highlight_at_end = false;
        self.buffer.state.candidates_visible = false;
        self.buffer.state.selected_index = None;
        let Some(spans) = self.character_spans() else {
            return;
        };
        let Some(right) = spans.get(cursor) else {
            return;
        };
        let start = right.start;
        let byte = self
            .buffer
            .state
            .preedit
            .char_indices()
            .nth(cursor)
            .unwrap()
            .0;
        let (prefix, suffix) = self.buffer.state.preedit.split_at(byte);
        self.editor.insertion = Some(InlineInsertion {
            start,
            suffix_keys: self.buffer.raw.len() - start,
            prefix: prefix.to_owned(),
            suffix: suffix.to_owned(),
        });
        self.segments
            .completed_prefixes
            .retain(|(end, _)| *end <= start);
        self.ai.reviewed.clear();
    }

    pub(super) fn active_raw_end(&self) -> usize {
        self.buffer.raw.len()
            - self
                .editor
                .insertion
                .as_ref()
                .map_or(0, |insertion| insertion.suffix_keys)
    }

    pub(super) fn insert_composition_key(&mut self, key: KeyStroke) {
        let offset = self.active_raw_end();
        if offset == self.buffer.raw.len() {
            self.buffer.raw.push(key);
            return;
        }
        self.buffer.raw.insert(offset, key);
        for choices in [&mut self.editor.manual_choices, &mut self.ai.choices] {
            *choices = choices
                .drain()
                .map(|(index, c)| (index + usize::from(index >= offset), c))
                .collect();
        }
        self.segments.phonetic_boundaries = self
            .segments
            .phonetic_boundaries
            .iter()
            // A boundary just established at the end of the inserted text stays
            // before its next key. Only shift boundaries in the original suffix.
            .map(|&index| index + usize::from(index > offset))
            .collect();
    }

    pub(super) fn backspace_insertion(&mut self) {
        let insertion = self.editor.insertion.as_ref().unwrap();
        let end = self.active_raw_end();
        let inserted = self
            .buffer
            .state
            .preedit
            .strip_suffix(&insertion.suffix)
            .unwrap_or_default();
        let count = if !self.buffer.pending_syllable && inserted.chars().last().is_some_and(is_han)
        {
            self.buffer.last_syllable_keys.max(1)
        } else {
            1
        };
        let start = end.saturating_sub(count).max(insertion.start);
        self.remove_composition_keys(start..end);
        self.segments
            .completed_prefixes
            .retain(|(offset, _)| *offset <= start);
        self.refresh();
        if self
            .editor
            .insertion
            .as_ref()
            .is_some_and(|insertion| insertion.start == start)
        {
            self.finish_inline_insertion();
        }
    }

    pub(super) fn finish_inline_insertion(&mut self) {
        if self.editor.insertion.take().is_some() {
            self.rebuild_composition_checkpoints();
        }
    }

    pub(super) fn backspace(&mut self) {
        let completed_han = self.input_mode == InputMode::Mixed
            && !self.buffer.pending_syllable
            && self.buffer.last_syllable_keys > 0
            && self.buffer.state.snippet_suggestion.is_none()
            && self.buffer.state.preedit.chars().last().is_some_and(is_han);
        let literal_digit_after_han = !self.buffer.pending_syllable
            && !self
                .segments
                .phonetic_boundaries
                .contains(&self.buffer.raw.len())
            && contains_han(&self.buffer.state.preedit)
            && self
                .buffer
                .state
                .preedit
                .chars()
                .last()
                .is_some_and(|c| c.is_ascii_digit());
        let literal_space = self
            .buffer
            .raw
            .last()
            .is_some_and(|key| key.key == Key::Literal && key.text == " ");
        let preserved = if completed_han || literal_digit_after_han || literal_space {
            let mut text = self.buffer.state.preedit.clone();
            text.pop();
            Some(text)
        } else {
            None
        };
        let keys = if completed_han {
            self.buffer.last_syllable_keys
        } else {
            1
        };
        self.buffer
            .raw
            .truncate(self.buffer.raw.len().saturating_sub(keys));
        self.ai.reviewed.clear();
        self.editor
            .manual_choices
            .retain(|offset, _| *offset < self.buffer.raw.len());
        self.ai
            .choices
            .retain(|offset, _| *offset < self.buffer.raw.len());
        self.segments
            .completed_prefixes
            .retain(|(length, _)| *length <= self.buffer.raw.len());
        self.segments
            .phonetic_boundaries
            .retain(|boundary| *boundary < self.buffer.raw.len());
        self.token.snippet_dismissed = false;
        self.refresh();

        // Preserve the actual Chinese prefix, even if re-decoding the shorter
        // reading changes its best candidate or treats a number as Zhuyin.
        if let Some(text) = preserved {
            if !self.buffer.raw.is_empty() && self.buffer.state.preedit != text {
                if let Some(index) = self
                    .buffer
                    .state
                    .candidates
                    .iter()
                    .position(|c| c.text == text)
                {
                    let candidate = self.buffer.state.candidates.remove(index);
                    self.buffer.state.candidates.insert(0, candidate);
                } else {
                    self.buffer.state.candidates.insert(
                        0,
                        Candidate {
                            text: text.clone(),
                            display_text: text.chars().last().map(|c| c.to_string()),
                            kind: CandidateKind::Chinese,
                            is_pinned: self.is_pinned(&self.raw_text(), &text),
                        },
                    );
                    self.buffer.learnable_candidates = false;
                }
                self.buffer.state.preedit = text.clone();
                self.buffer.default_commit = text.clone();
                self.buffer.pending_syllable = false;
                if !text.chars().last().is_some_and(is_han) {
                    self.buffer.last_syllable_keys = 0;
                }
                self.buffer.state.selection_utf16.location = text.encode_utf16().count();
                if self
                    .segments
                    .completed_prefixes
                    .last()
                    .is_some_and(|(length, _)| *length == self.buffer.raw.len())
                {
                    self.segments.completed_prefixes.pop();
                }
                self.segments
                    .completed_prefixes
                    .push((self.buffer.raw.len(), text));
                self.update_tail_raw_candidate(&self.raw_text());
            }
        }
    }
}
