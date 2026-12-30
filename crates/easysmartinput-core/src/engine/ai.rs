use super::*;
#[derive(Default)]
pub(super) struct AiRankingState {
    pub(super) choices: HashMap<usize, char>,
    pub(super) request: Option<AiRankingRequest>,
    pub(super) punctuation_request: Option<AiPunctuationRequest>,
    pub(super) punctuated: Option<(String, String)>,
    pub(super) punctuation_revision: u64,
    pub(super) target: Option<(usize, usize)>,
    learned_target: bool,
    pub(super) reviewed: HashMap<usize, AiReview>,
    pub(super) revision: u64,
}
pub(super) enum Review {
    Tail,
    Context,
    // Distance from the last character of the current composition.
    Backward(usize),
}

const AI_REVIEW_CONFIDENCE: f64 = 0.90;

pub(super) struct AiReview {
    raw_len: usize,
    right_count: usize,
    character: char,
    confidence: f64,
}

impl Engine {
    pub(super) fn prepare_ai_request(&mut self, review: Review) -> EngineResponse {
        if !self.store.preferences().ai_candidate_ranking_enabled
            || self.input_mode != InputMode::Mixed
            || self.editor.insertion.is_some()
            || self.buffer.state.candidates_visible
            || self.buffer.pending_syllable
            || self.buffer.state.snippet_suggestion.is_some()
        {
            return self.response(true, None);
        }
        let Some(spans) = self.character_spans() else {
            return self.response(true, None);
        };
        let chars: Vec<_> = self.buffer.state.preedit.chars().collect();
        let tail_only = matches!(review, Review::Tail);
        let single = matches!(review, Review::Backward(_));
        // A phrase score is not evidence for each of its characters. Use the
        // original syllable even if the segmenter grouped it with a neighbor.
        let ends = if let Review::Backward(distance) = review {
            if distance == 0 || distance >= chars.len() || !chars.last().is_some_and(|c| is_han(*c))
            {
                return self.response(true, None);
            }
            vec![chars.len() - distance]
        } else {
            let review_at = |end: usize| {
                self.ai
                    .reviewed
                    .get(&spans[end - 1].end)
                    .filter(|review| review.character == chars[end - 1])
            };
            let mut ends: Vec<usize> = (1..=chars.len())
                .filter(|&end| {
                    if (tail_only && end != chars.len())
                        || !is_han(chars[end - 1])
                        || self
                            .editor
                            .manual_choices
                            .contains_key(&spans[end - 1].start)
                    {
                        return false;
                    }
                    let Some(review) = review_at(end) else {
                        return true;
                    };
                    if review.raw_len == self.buffer.raw.len() {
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
            ends
        };
        let raw = self.raw_text();
        let personal = self.visible_personal_phrases(&raw, raw.len());
        let mut remaining_decodes = 8;
        for end in ends {
            // Try a complete dictionary phrase before a single character.
            // Phrase labels must cover the entire proposed span; suffix-only
            // candidates never become arbitrary multi-character combinations.
            let max_length = if single { 1 } else { end.min(3) };
            for length in (1..=max_length).rev() {
                let start = end - length;
                if personal
                    .iter()
                    .any(|range| range.start < end && start < range.end)
                    || !chars[start..end].iter().all(|c| is_han(*c))
                    || spans[start..end]
                        .iter()
                        .any(|span| self.editor.manual_choices.contains_key(&span.start))
                {
                    continue;
                }
                let range = spans[start].start..spans[end - 1].end;
                let reading = &raw[range.clone()];
                if self
                    .token
                    .pins
                    .iter()
                    .any(|pin| pin.reading == reading || pin.reading == raw)
                {
                    continue;
                }
                let current: String = chars[start..end].iter().collect();
                // Past frequency is a preference, not a manual selection in
                // this composition. Reconsider it only with new right context.
                let contextual = single && chars.len() - end >= 2;
                let learned = self
                    .token
                    .choices
                    .contains_key(&(reading.to_owned(), current.clone()));
                if !is_traditional_candidate(&current) || (learned && !contextual) {
                    continue;
                }
                if remaining_decodes == 0 {
                    return self.response(true, None);
                }
                remaining_decodes -= 1;
                let Ok(decoded) = self.backend.decode(&self.buffer.raw[range]) else {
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
                        && label.chars().all(|character| {
                            self.resources.ai_phrase_characters.contains(&character)
                        })
                        && !options.contains(&label)
                        && (contextual
                            || !self
                                .token
                                .choices
                                .contains_key(&(reading.to_owned(), label.clone())))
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
                self.ai.revision = self.ai.revision.wrapping_add(1);
                let request = AiRankingRequest {
                    revision: self.ai.revision,
                    left,
                    right,
                    options,
                };
                self.ai.request = Some(request.clone());
                self.ai.target = Some((start, end));
                self.ai.learned_target = learned;
                let mut response = self.response(true, None);
                response.ai_ranking_request = Some(request);
                return response;
            }
        }
        self.response(true, None)
    }

    pub(super) fn apply_ai_choice(
        &mut self,
        revision: u64,
        choice: usize,
        probability: f64,
        margin: f64,
    ) -> EngineResponse {
        if revision != self.ai.revision {
            return self.response(true, None);
        }
        let Some(request) = self.ai.request.take() else {
            return self.response(true, None);
        };
        if revision != request.revision
            || !self.store.preferences().ai_candidate_ranking_enabled
            || self.buffer.state.candidates_visible
            || !(0.0..=1.0).contains(&probability)
            || !(0.0..=1.0).contains(&margin)
        {
            return self.response(true, None);
        }
        let (Some((start, end)), Some(label), Some(spans)) = (
            self.ai.target,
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
                    .all(|character| self.resources.ai_phrase_characters.contains(&character)))
            || spans[start..end]
                .iter()
                .any(|span| self.editor.manual_choices.contains_key(&span.start))
        {
            return self.response(true, None);
        }
        let preedit_chars: Vec<char> = self.buffer.state.preedit.chars().collect();
        let previous: String = preedit_chars[start..end].iter().collect();
        // Preserve a recognized developer term against a replacement that
        // changes only part of it. Whole-word alternatives may still compete.
        let splits_technical_word = self.resources.technical_words.iter().any(|word| {
            self.buffer
                .state
                .preedit
                .match_indices(word)
                .any(|(offset, _)| {
                    let word_start = self.buffer.state.preedit[..offset].chars().count();
                    let word_end = word_start + word.chars().count();
                    start < word_end && end > word_start && (start > word_start || end < word_end)
                })
        });
        // 保護字典已成詞的完整多字詞（例如「詳細」、「資訊」），禁止單字 AI 將其拆成無意義非詞組合（如「降細」、「資迅」）。
        let splits_phrase = end - start == 1
            && choice != 0
            && label
                .chars()
                .next()
                .is_some_and(|ch| self.splits_dictionary_phrase(&preedit_chars, &spans, start, ch));
        let kind = if choice != 0
            && (!self.ai.learned_target || (probability >= 0.95 && margin >= 0.70))
            && sufficient_ai_confidence(
                label.chars().count(),
                semantic_unit_count(&request.left),
                semantic_unit_count(&request.right),
                probability,
                margin,
            )
            && previous != *label
            && !splits_technical_word
            && !splits_phrase
        {
            for (span, character) in spans[start..end].iter().zip(label.chars()) {
                self.ai.choices.insert(span.start, character);
            }
            self.restore_choices();
            self.ai.punctuated = None;
            self.ai.punctuation_request = None;
            self.buffer.learnable_candidates = false;
            AiSelectionKind::Selected
        } else if choice == 0 && probability >= 0.75 {
            AiSelectionKind::Confirmed
        } else {
            AiSelectionKind::Retained
        };
        let selected: String = self
            .buffer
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
            self.ai.reviewed.insert(
                span.end,
                AiReview {
                    raw_len: self.buffer.raw.len(),
                    right_count: request.right.chars().count() + end - start - index - 1,
                    character,
                    confidence,
                },
            );
        }
        let location = self
            .buffer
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

    /// 在組字空檔為靜態規則尚未涵蓋的完整句子預先建立 AI 智慧標點請求。
    pub(super) fn prepare_ai_punctuation_request(&mut self) -> EngineResponse {
        let prefs = self.store.preferences();
        if !prefs.ai_candidate_ranking_enabled
            || self.input_mode != InputMode::Mixed
            || self.token.settings.preferences.punctuation_width != PunctuationWidth::Smart
            || self.editor.insertion.is_some()
            || self.buffer.state.candidates_visible
            || self.buffer.pending_syllable
            || self.buffer.state.snippet_suggestion.is_some()
        {
            return self.response(true, None);
        }
        let text = self.buffer.state.preedit.clone();
        if self
            .ai
            .punctuated
            .as_ref()
            .is_some_and(|(original, _)| original == &text)
            || !super::punctuation::accepts_ai_punctuation(&text)
        {
            return self.response(true, None);
        }
        self.ai.punctuation_revision = self.ai.punctuation_revision.wrapping_add(1);
        let request = AiPunctuationRequest {
            revision: self.ai.punctuation_revision,
            text,
        };
        self.ai.punctuation_request = Some(request.clone());
        let mut response = self.response(true, None);
        response.ai_punctuation_request = Some(request);
        response
    }

    /// 驗證並快取本機 Core ML 模型回傳的智慧標點結果，不提前改動組字顯示。
    pub(super) fn apply_ai_punctuation(
        &mut self,
        revision: u64,
        punctuated: String,
    ) -> EngineResponse {
        let Some(request) = self.ai.punctuation_request.take() else {
            return self.response(true, None);
        };
        let prefs = self.store.preferences();
        if revision != self.ai.punctuation_revision
            || revision != request.revision
            || !prefs.ai_candidate_ranking_enabled
            || self.token.settings.preferences.punctuation_width != PunctuationWidth::Smart
            || self.buffer.state.candidates_visible
            || self.buffer.pending_syllable
            || self.buffer.state.preedit != request.text
        {
            return self.response(true, None);
        }
        if super::punctuation::is_valid_ai_punctuation(&request.text, &punctuated) {
            self.ai.punctuated = Some((request.text, punctuated));
        }
        self.response(true, None)
    }

    /// 檢查指定多字視窗的文字是否確實收錄於詞庫（完整詞彙而非零散拼字）。
    pub(super) fn is_dictionary_phrase(
        &mut self,
        spans: &[std::ops::Range<usize>],
        start: usize,
        end: usize,
        text: &str,
    ) -> bool {
        if end <= start + 1 || end > spans.len() {
            return false;
        }
        let range = spans[start].start..spans[end - 1].end;
        let Ok(decoded) = self.backend.decode(&self.buffer.raw[range]) else {
            return false;
        };
        decoded.candidate_labels.iter().any(|label| label == text)
    }

    /// 判斷將 `pos` 的單字替換成 `replacement` 是否會拆毀既有完整字典多字詞且未形成新詞。
    pub(super) fn splits_dictionary_phrase(
        &mut self,
        chars: &[char],
        spans: &[std::ops::Range<usize>],
        pos: usize,
        replacement: char,
    ) -> bool {
        if pos >= chars.len() || spans.len() < chars.len() || chars[pos] == replacement {
            return false;
        }
        // 常見單字文法／功能同音字（如「在／再」、「的／得／地」、「未／衛」）允許依語境切換。
        if is_function_homophone(chars[pos]) || is_function_homophone(replacement) {
            return false;
        }
        let mut intact_windows: Vec<(usize, usize)> = Vec::new();
        for len in [2usize, 3] {
            let min_start = pos.saturating_sub(len - 1);
            let max_start = pos.min(chars.len().saturating_sub(len));
            for w_start in min_start..=max_start {
                let w_end = w_start + len;
                if w_end > chars.len() || !chars[w_start..w_end].iter().all(|c| is_han(*c)) {
                    continue;
                }
                let word: String = chars[w_start..w_end].iter().collect();
                if self.is_dictionary_phrase(spans, w_start, w_end, &word) {
                    intact_windows.push((w_start, w_end));
                }
            }
        }
        if intact_windows.is_empty() {
            return false;
        }
        // 若替換後能維持原本視窗為合法詞，或與鄰字組成新的合法多字詞，則允許替換。
        for len in [2usize, 3] {
            let min_start = pos.saturating_sub(len - 1);
            let max_start = pos.min(chars.len().saturating_sub(len));
            for w_start in min_start..=max_start {
                let w_end = w_start + len;
                if w_end > chars.len() || !chars[w_start..w_end].iter().all(|c| is_han(*c)) {
                    continue;
                }
                let mut mutated: String = String::with_capacity((w_end - w_start) * 3);
                for (idx, &ch) in chars[w_start..w_end].iter().enumerate() {
                    mutated.push(if w_start + idx == pos {
                        replacement
                    } else {
                        ch
                    });
                }
                if self.is_dictionary_phrase(spans, w_start, w_end, &mutated) {
                    return false;
                }
            }
        }
        true
    }
}

/// 計算脈絡的語意單位數：每個漢字算 1 單位，每段連續 ASCII 英文／數字詞算 1 單位，忽略空白。
/// 避免單一英文前綴（如「API 」）被誤計為 4 個字元而提前觸發高風險單字替換。
fn semantic_unit_count(text: &str) -> usize {
    let mut units = 0;
    let mut in_ascii_word = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            in_ascii_word = false;
        } else if ch.is_ascii_alphanumeric() {
            if !in_ascii_word {
                units += 1;
                in_ascii_word = true;
            }
        } else {
            in_ascii_word = false;
            units += 1;
        }
    }
    units
}

fn is_function_homophone(ch: char) -> bool {
    matches!(
        ch,
        '的' | '得'
            | '地'
            | '在'
            | '再'
            | '已'
            | '以'
            | '未'
            | '不'
            | '沒'
            | '做'
            | '作'
            | '像'
            | '向'
            | '那'
            | '哪'
            | '他'
            | '她'
            | '它'
            | '牠'
    )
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
