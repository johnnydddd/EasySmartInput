use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpretation {
    English,
    Zhuyin,
    Ambiguous,
}

/// Recognizes complete and provisional tokens; never returns generated text.
pub fn recognize(raw: &str, terms: &HashSet<String>) -> Interpretation {
    recognize_with(raw, |word| terms.contains(word))
}

pub(crate) fn recognize_with(raw: &str, contains: impl FnOnce(&str) -> bool) -> Interpretation {
    if raw.chars().any(|c| c.is_ascii_uppercase()) {
        return Interpretation::English;
    }
    let phonetic = phonetic_sequence(raw);
    // Explicit tones win over word-list heuristics.
    if phonetic && raw.bytes().any(|b| b"3467 ".contains(&b)) {
        return Interpretation::Zhuyin;
    }
    // A prefix alone is not a complete English token: e.g. g (ㄕ) must
    // remain eligible for first-tone Space even though GitHub starts with g.
    if contains(raw) {
        return Interpretation::English;
    }
    if phonetic {
        Interpretation::Ambiguous
    } else {
        Interpretation::English
    }
}

pub(crate) fn phonetic_sequence(raw: &str) -> bool {
    let mut category = 0;
    let mut any = false;
    for b in raw.bytes() {
        let next = if b"1qaz2wsxedcrfv5tgbyhn".contains(&b) {
            1
        } else if b"ujm".contains(&b) {
            2
        } else if b"8ik,9ol.0p;/-".contains(&b) {
            3
        } else if b"3467 ".contains(&b) {
            if category == 0 {
                return false;
            }
            category = 0;
            any = true;
            continue;
        } else {
            return false;
        };
        if next <= category {
            return false;
        }
        category = next;
        any = true;
    }
    any
}
