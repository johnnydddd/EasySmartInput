use super::*;

impl Engine {
    pub(super) fn key(&mut self, mut key: KeyStroke) -> EngineResponse {
        if self.buffer.state.candidates_visible && self.buffer.state.candidates.is_empty() {
            self.buffer.state.candidates_visible = false;
            self.buffer.state.selected_index = None;
            if matches!(
                key.key,
                Key::Left | Key::Right | Key::PageUp | Key::PageDown
            ) {
                return self.response(true, None);
            }
        }
        if self.buffer.raw.is_empty() && key.key != Key::Character && key.key != Key::Space
            || key.modifiers.command
            || key.modifiers.control
            || key.modifiers.option
        {
            self.context.clear();
        }
        if key.modifiers.command
            || key.modifiers.control
            || (self.buffer.raw.is_empty() && !matches!(key.key, Key::Character | Key::Literal))
        {
            self.punctuation.closing.clear();
        }
        if key.modifiers.command || key.modifiers.control {
            return self.commit(false, false);
        }
        if key.key == Key::Literal
            && key.text == "_"
            && !key.modifiers.option
            && !self.buffer.raw.is_empty()
            && self.interpret(&self.raw_text()[self.literal_segment_start()..self.active_raw_end()])
                == Interpretation::English
        {
            key.key = Key::Character;
        }
        if key.key == Key::Literal
            && !key.modifiers.option
            && self.editor.insertion.is_none()
            && key.text.len() == 1
            && (key.text.as_bytes()[0].is_ascii_punctuation()
                || key.text.as_bytes()[0].is_ascii_digit())
            && !self.buffer.raw.is_empty()
            && self.snippet_prefix(
                &(self.raw_text()[self.literal_segment_start()..self.active_raw_end()].to_owned()
                    + &key.text),
            )
        {
            // Snippet keys are part of the trigger, not literal segment boundaries.
            key.key = Key::Character;
            self.buffer.raw.push(key);
            self.token.snippet_dismissed = false;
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
            } else if self.buffer.raw.is_empty() {
                self.store.preferences().punctuation_width
            } else {
                self.token.settings.preferences.punctuation_width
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
                self.punctuation.convert(symbol, chinese)
            } else {
                self.punctuation.closing.clear();
                width.convert(symbol)
            };
            text.push(mark);
            result.commit_text = Some(text);
            self.context.clear();
            result.handled = true;
            if self.input_mode == InputMode::English {
                self.token.snippet_start_allowed = false;
            }
            return result;
        }
        if key.modifiers.option {
            let result = self.commit(false, false);
            self.token.snippet_start_allowed = false;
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
            && self.buffer.raw.is_empty()
        {
            self.token.snippet_start_allowed = true;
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
                if self.buffer.raw.is_empty() {
                    self.begin_token();
                }
                self.insert_composition_key(key);
                self.token.snippet_dismissed = false;
                self.refresh();
                self.prefer_number();
                self.response(true, None)
            }
            Key::Backspace if !self.buffer.raw.is_empty() => {
                if self.editor.insertion.is_some() {
                    self.backspace_insertion();
                } else if self.editor.cursor.is_some() {
                    self.delete_at_cursor();
                } else {
                    self.backspace();
                }
                self.response(true, None)
            }
            Key::Escape if self.buffer.state.snippet_suggestion.is_some() => {
                self.token.snippet_dismissed = true;
                self.buffer.state.snippet_suggestion = None;
                if self.input_mode == InputMode::English {
                    let response = self.commit(false, true);
                    self.token.snippet_start_allowed = false;
                    response
                } else {
                    self.response(true, None)
                }
            }
            Key::Escape if self.input_mode == InputMode::English && !self.buffer.raw.is_empty() => {
                let response = self.commit(false, true);
                self.token.snippet_start_allowed = false;
                response
            }
            Key::Escape if self.buffer.state.candidates_visible => {
                self.buffer.state.candidates_visible = false;
                self.buffer.state.selected_index = None;
                if self.editor.cursor.is_some() {
                    self.buffer.state.candidates.clear();
                } else {
                    self.refresh();
                }
                self.response(true, None)
            }
            Key::Escape if !self.buffer.raw.is_empty() => {
                self.clear();
                self.response(true, None)
            }
            Key::Space if !self.buffer.raw.is_empty() => {
                if self.buffer.state.candidates_visible {
                    if let Some(index) = self.buffer.state.selected_index {
                        let candidate = &self.buffer.state.candidates[index];
                        if candidate.kind != CandidateKind::Raw
                            || (candidate.is_raw_number()
                                && candidate.text != self.buffer.state.preedit)
                        {
                            return self.choose_candidate(index);
                        }
                        // Selecting the raw candidate with Enter remains an
                        // explicit submission. Space must keep editing active.
                        self.buffer.state.candidates_visible = false;
                        self.buffer.state.selected_index = None;
                    }
                }
                if self.input_mode == InputMode::English {
                    return self.commit(true, true);
                }
                self.begin_inline_insertion();
                if let Some(literal_prefix) = self.pending_english_literal_prefix_before_space() {
                    self.append_literal_space_with_prefix(literal_prefix);
                    self.response(true, None)
                } else if self.buffer.pending_syllable
                    || self.complete_english_first_tone_boundary()
                {
                    self.insert_composition_key(KeyStroke::space());
                    self.refresh();
                    self.response(true, None)
                } else {
                    self.append_literal_space();
                    self.response(true, None)
                }
            }
            Key::Enter if !self.buffer.raw.is_empty() => {
                if self.buffer.state.candidates_visible {
                    if let Some(index) = self.buffer.state.selected_index {
                        return self.choose_candidate(index);
                    }
                }
                self.confirm_sentence(key.modifiers.shift)
            }
            Key::Tab if !key.modifiers.shift && self.buffer.state.snippet_suggestion.is_some() => {
                let trigger = self
                    .buffer
                    .state
                    .snippet_suggestion
                    .as_ref()
                    .unwrap()
                    .trigger
                    .clone();
                self.confirm_snippet(&trigger)
            }
            Key::Tab if !key.modifiers.shift && self.toggle_number() => self.response(true, None),
            Key::PageUp | Key::PageDown if self.buffer.state.candidates_visible => {
                let index = self.buffer.state.selected_index.unwrap_or(0);
                let count = self.buffer.state.candidates.len();
                let page_size = self.store.preferences().candidate_page_size as usize;
                self.buffer.state.selected_index = Some(if key.key == Key::PageUp {
                    index.saturating_sub(page_size)
                } else {
                    (index + page_size).min(count.saturating_sub(1))
                });
                self.response(true, None)
            }
            Key::Left | Key::Right
                if self.buffer.state.candidates_visible
                    && self.store.preferences().candidate_orientation
                        == CandidateOrientation::Horizontal =>
            {
                let count = self.buffer.state.candidates.len();
                let index = self.buffer.state.selected_index.unwrap_or(0);
                self.buffer.state.selected_index = Some(if key.key == Key::Left {
                    (index + count - 1) % count
                } else {
                    (index + 1) % count
                });
                self.response(true, None)
            }
            Key::Home | Key::End | Key::ForwardDelete if !self.buffer.raw.is_empty() => {
                if self.input_mode == InputMode::English || key.modifiers.shift {
                    return self.commit(false, false);
                }
                // An unfinished syllable has no stable character-to-key range.
                if self.buffer.pending_syllable {
                    return self.response(true, None);
                }
                if self.editor.cursor.is_none() && !contains_han(&self.buffer.state.preedit) {
                    return self.commit(false, false);
                }
                let Some(spans) = self.character_spans() else {
                    return self.response(true, None);
                };
                let boundary = self.edit_boundary().unwrap_or(spans.len());
                self.finish_inline_insertion();
                match key.key {
                    Key::Home => self.set_edit_cursor(0, false),
                    Key::End => self.set_edit_cursor(spans.len(), false),
                    Key::ForwardDelete => {
                        if boundary < spans.len() {
                            let next = (boundary + 1).min(spans.len() - 1);
                            self.editor.highlight_at_end = boundary + 2 == spans.len();
                            self.delete_character(&spans, boundary, next);
                        }
                    }
                    _ => unreachable!(),
                }
                self.response(true, None)
            }
            Key::Left | Key::Right
                if self.editor.insertion.is_some() && self.buffer.pending_syllable =>
            {
                self.response(true, None)
            }
            Key::Left | Key::Right
                if !self.buffer.raw.is_empty()
                    && (key.key == Key::Left || self.editor.cursor.is_some())
                    && self.input_mode == InputMode::Mixed
                    && !self.buffer.pending_syllable
                    && (self.editor.cursor.is_some()
                        || contains_han(&self.buffer.state.preedit))
                    && self.character_spans().is_some() =>
            {
                self.move_edit_cursor(key.key == Key::Left);
                self.response(true, None)
            }
            Key::Left | Key::Right | Key::Tab | Key::PageUp | Key::PageDown
                if !self.buffer.raw.is_empty() =>
            {
                self.commit(false, false)
            }
            Key::Up | Key::Down
                if self.input_mode == InputMode::English && !self.buffer.raw.is_empty() =>
            {
                self.commit(false, false)
            }
            Key::Down | Key::Up if !self.buffer.raw.is_empty() => {
                if self.editor.insertion.is_some() && self.buffer.pending_syllable {
                    return self.response(true, None);
                }
                self.finish_inline_insertion();
                if !self.buffer.state.candidates_visible
                    && self.editor.cursor.is_none()
                    && (!self.editor.manual_choices.is_empty() || !self.ai.choices.is_empty())
                    && !self.buffer.pending_syllable
                    && self.character_spans().is_some()
                    && self.buffer.state.preedit.chars().last().is_some_and(is_han)
                {
                    self.editor.cursor = Some(self.buffer.state.preedit.chars().count());
                }
                if self.editor.cursor.is_some() && !self.buffer.state.candidates_visible {
                    self.middle_candidates();
                }
                if !self.buffer.state.candidates_visible {
                    self.add_bopomofo_candidates();
                    self.add_emoji_candidates();
                    self.prioritize_numeric_candidate();
                }
                self.token.snippet_dismissed = true;
                self.buffer.state.snippet_suggestion = None;
                let count = self.buffer.state.candidates.len();
                if count > 0 {
                    let selected = if self.buffer.state.candidates_visible {
                        let index = self.buffer.state.selected_index.unwrap_or(0);
                        if key.key == Key::Down {
                            (index + 1) % count
                        } else {
                            (index + count - 1) % count
                        }
                    } else {
                        0
                    };
                    self.buffer.state.candidates_visible = true;
                    self.buffer.state.selected_index = Some(selected);
                }
                self.response(true, None)
            }
            _ => {
                self.context.clear();
                self.response(false, None)
            }
        }
    }
}
