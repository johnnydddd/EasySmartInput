use super::*;
use crate::user_phrases::MAX_PHRASE_LENGTH;
use std::ops::Range;

impl Engine {
    pub(super) fn personal_candidates(
        &self,
        reading: &str,
        text: &str,
        spans: &[Range<usize>],
        end: usize,
    ) -> Vec<Candidate> {
        let phrases = &self.token.settings.user_phrases;
        if phrases.entries.is_empty() || end == 0 {
            return Vec::new();
        }
        let characters: Vec<char> = text.chars().collect();
        let tail: String = characters[end..].iter().collect();
        let mut candidates = Vec::new();
        for start in end.saturating_sub(MAX_PHRASE_LENGTH)..end {
            if !characters[start..end].iter().copied().all(is_han) {
                continue;
            }
            let keys = &reading[spans[start].start..spans[end - 1].end];
            for word in phrases.words(keys) {
                let head: String = characters[..start].iter().collect();
                let text = format!("{head}{word}{tail}");
                candidates.push(Candidate {
                    is_pinned: self.token.pins.contains(&PinnedCandidate {
                        reading: reading.to_owned(),
                        text: text.clone(),
                    }),
                    text,
                    display_text: Some(word.to_owned()),
                    kind: CandidateKind::Chinese,
                });
            }
        }
        candidates
    }

    // Preserve a visible custom phrase when the next keystroke causes Chewing
    // to resegment the sentence. Match both displayed text and the raw range.
    pub(super) fn visible_personal_phrases(
        &self,
        raw: &str,
        active_end: usize,
    ) -> Vec<Range<usize>> {
        let phrases = &self.token.settings.user_phrases;
        if phrases.entries.is_empty() {
            return Vec::new();
        }
        let spans = self.prefix_spans();
        let text = &self.buffer.state.preedit;
        let boundaries: Vec<_> = text
            .char_indices()
            .map(|(index, _)| index)
            .chain(std::iter::once(text.len()))
            .collect();
        let mut ranges = Vec::new();
        let mut start = 0;
        while start < spans.len() {
            let matched = (start + 1..=(start + MAX_PHRASE_LENGTH).min(spans.len()))
                .rev()
                .find(|&end| {
                    let key_end = spans[end - 1].end;
                    key_end <= active_end
                        && raw.get(spans[start].start..key_end).is_some_and(|keys| {
                            let visible = &text[boundaries[start]..boundaries[end]];
                            phrases.words(keys).any(|word| word == visible)
                        })
                });
            if let Some(end) = matched {
                ranges.push(start..end);
                start = end;
            } else {
                start += 1;
            }
        }
        ranges
    }
}

pub(super) fn retain_personal_phrases(
    result: &mut ZhuyinResult,
    before: &str,
    ranges: &[Range<usize>],
) {
    if ranges.is_empty() {
        return;
    }
    let previous: Vec<_> = before.chars().collect();
    for text in std::iter::once(&mut result.preedit).chain(result.candidates.iter_mut()) {
        let mut chars: Vec<_> = text.chars().collect();
        for range in ranges {
            if let Some(span) = chars.get_mut(range.clone()) {
                if span.iter().copied().all(is_han) {
                    span.copy_from_slice(&previous[range.clone()]);
                }
            }
        }
        *text = chars.into_iter().collect();
    }
}
