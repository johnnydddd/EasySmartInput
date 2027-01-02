use super::*;

fn digits(s: &str) -> bool {
    s.len() >= 2 && s.bytes().all(|b| b.is_ascii_digit())
}

fn expects_number(prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches([' ', '：', ':', '為', '是']);
    [
        "電話",
        "手機",
        "分機",
        "區碼",
        "編號",
        "代碼",
        "房號",
        "序號",
        "郵遞區號",
        "日期",
        "時間",
        "金額",
        "價格",
        "台幣",
        "百分之",
        "驗證碼",
        "訂單號",
        "帳號",
    ]
    .iter()
    .any(|word| prefix.ends_with(word))
}

impl Candidate {
    pub(super) fn is_raw_number(&self) -> bool {
        self.kind == CandidateKind::Raw && self.display_text.as_deref().is_some_and(digits)
    }
}

impl Engine {
    // Keep subsequent digits provisional. For example, after Tab selects 04,
    // the next 5 is a digit until 5j4 completes the syllable for 住.
    pub(super) fn continues_number(&self, start: usize, segment: &str) -> bool {
        start > 0
            && self.buffer.raw[start - 1].key == Key::Literal
            && self.buffer.raw[start - 1].text != " "
            && segment
                .bytes()
                .all(|b| b.is_ascii_digit() || b"-/.".contains(&b))
    }

    // A numeric run may start after a tone digit, so use converted syllable
    // boundaries rather than scanning back to the last non-digit key.
    pub(super) fn prefer_number(&mut self) {
        let end = self.active_raw_end();
        if end < 2 || self.buffer.state.snippet_suggestion.is_some() {
            return;
        }
        let last = &self.buffer.raw[end - 1].text;
        if !last
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_digit() || b"-/.".contains(b))
        {
            return;
        }
        let raw = self.raw_text();
        let start = self.literal_segment_start();
        let run = &raw[start..end];
        if run.is_empty() {
            return;
        }
        let prefix = self.segment_prefix(start);
        if self.continues_number(start, run) {
            return;
        }
        // Never make an incomplete Chinese reading such as 1042 (半ㄉ)
        // permanent as a number. The next keys can still form 半導體.
        let number_end = end - usize::from(run.ends_with(['-', '/', '.']));
        let run_start = raw[start..number_end]
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .len()
            + start;
        if number_end - run_start < 2 || self.snippet_prefix(run) {
            return;
        }
        let boundaries = self
            .segments
            .completed_prefixes
            .iter()
            .rev()
            .take_while(|(i, _)| *i >= run_start)
            .filter(|(i, _)| *i > start && *i + 2 <= number_end)
            .map(|(i, t)| (*i, t.as_str()))
            .chain((run_start == start).then_some((start, prefix)));
        for (offset, head) in boundaries {
            let number = &raw[offset..number_end];
            if self
                .editor
                .manual_choices
                .keys()
                .any(|i| (offset..end).contains(i))
            {
                break;
            }
            let context = if head.is_empty() {
                self.context.as_str()
            } else {
                head
            };
            let format = number_end < end || (number.len() >= 4 && !phonetic_sequence(number));
            if format || expects_number(context) {
                self.keep_digits(offset, end, head.to_owned());
                break;
            }
        }
    }

    fn keep_digits(&mut self, start: usize, end: usize, mut prefix: String) {
        self.segments
            .completed_prefixes
            .retain(|(i, _)| *i <= start);
        for i in start..end {
            let k = &mut self.buffer.raw[i];
            k.key = Key::Literal;
            prefix.push_str(&k.text);
            self.segments
                .completed_prefixes
                .push((i + 1, prefix.clone()));
            self.ai.choices.remove(&i);
        }
        self.refresh();
    }

    pub(super) fn toggle_number(&mut self) -> bool {
        if self.input_mode != InputMode::Mixed || self.buffer.pending_syllable {
            return false;
        }
        let end = self.active_raw_end();
        if end < 2 {
            return false;
        }
        let raw = self.raw_text();
        if self.buffer.raw[end - 1].key == Key::Literal
            && self.editor.cursor.is_none_or(|c| {
                c == self.buffer.state.preedit.chars().count() || self.editor.insertion.is_some()
            })
        {
            let start = self.buffer.raw[..end]
                .iter()
                .rposition(|k| k.key != Key::Literal || k.text == " ")
                .map_or(0, |i| i + 1);
            let run = &raw[start..end];
            if !digits(run) || !phonetic_sequence(run) {
                return false;
            }
            let keys: Vec<_> = run.chars().map(KeyStroke::character).collect();
            let Ok(decoded) = self.backend.decode(&keys) else {
                return false;
            };
            if decoded.syllable_pending || decoded.preedit.is_empty() {
                return false;
            }
            self.buffer.raw[start..end].clone_from_slice(&keys);
            self.segments
                .completed_prefixes
                .retain(|(i, _)| *i <= start);
            self.refresh();
            let spans = self.prefix_spans();
            for (span, ch) in spans.iter().zip(self.buffer.state.preedit.chars()) {
                if span.start >= start && span.end <= end && is_han(ch) {
                    self.editor.manual_choices.insert(span.start, ch);
                }
            }
            return true;
        }
        let spans = self.prefix_spans();
        let cursor = self.editor.cursor.unwrap_or(spans.len());
        let Some(target) = cursor.checked_sub(1) else {
            return false;
        };
        let Some(span) = spans.get(target) else {
            return false;
        };
        if !digits(&raw[span.clone()]) {
            return false;
        }
        let head: String = self.buffer.state.preedit.chars().take(target).collect();
        if self.editor.insertion.is_none() && cursor < spans.len() {
            self.begin_inline_insertion_at(cursor);
            if let Some(insertion) = &mut self.editor.insertion {
                insertion.start = span.start;
                insertion.prefix = head.clone();
            }
        } else if self.editor.insertion.is_none() {
            self.editor.cursor = None;
            self.editor.highlight_at_end = false;
        }
        // Restoring the reading should recover the exact character the user saw.
        if let Some(ch) = self
            .buffer
            .state
            .preedit
            .chars()
            .nth(target)
            .filter(|c| is_han(*c))
        {
            self.editor.manual_choices.insert(span.start, ch);
        }
        self.keep_digits(span.start, span.end, head);
        true
    }

    pub(super) fn prioritize_numeric_candidate(&mut self) {
        let candidates = &mut self.buffer.state.candidates;
        if let Some(i) = candidates
            .iter()
            .position(|c| c.is_raw_number() && c.text != self.buffer.state.preedit)
        {
            if i > 1 {
                let raw = candidates.remove(i);
                candidates.insert(1, raw);
            }
        }
    }
}
