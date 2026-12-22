//! Traditional Chinese orthography checks using pinned OpenCC conversion data.
use crate::engine::is_han;
use std::{collections::HashMap, sync::OnceLock};

const CHARACTERS: &str = include_str!("../../../resources/dictionaries/opencc/STCharacters.txt");
const PHRASES: &str = include_str!("../../../resources/dictionaries/opencc/STPhrases.txt");

fn exclusive_mappings(data: &'static str) -> HashMap<&'static str, &'static str> {
    data.lines()
        .filter_map(|line| {
            let (source, values) = line.split_once('\t')?;
            let mut variants = values.split_whitespace();
            let first = variants.next()?;
            // Shared characters (e.g. 后, 干, 台) are legitimate traditional
            // forms in some contexts. Never reject them merely for overlap.
            if first == source || variants.any(|value| value == source) {
                None
            } else {
                Some((source, first))
            }
        })
        .collect()
}

fn characters() -> &'static HashMap<char, &'static str> {
    static MAP: OnceLock<HashMap<char, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| {
        exclusive_mappings(CHARACTERS)
            .into_iter()
            .filter_map(|(key, value)| {
                let mut chars = key.chars();
                let first = chars.next()?;
                chars.next().is_none().then_some((first, value))
            })
            .collect()
    })
}

fn phrases() -> &'static HashMap<&'static str, &'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| exclusive_mappings(PHRASES))
}

pub(crate) fn is_traditional_candidate(text: &str) -> bool {
    !text
        .split(|character| !is_han(character))
        .any(|word| phrases().contains_key(word))
        && !text.chars().any(|c| characters().contains_key(&c))
}

fn append_traditional_word(output: &mut String, word: &str) {
    if let Some(phrase) = phrases().get(word) {
        if phrase.chars().count() == word.chars().count() {
            output.push_str(phrase);
            return;
        }
    }
    for character in word.chars() {
        if let Some(mapped) = characters().get(&character) {
            output.push_str(mapped);
        } else {
            output.push(character);
        }
    }
}

pub(crate) fn traditional_fallback(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut start = 0;
    for (offset, character) in text.char_indices() {
        if !is_han(character) {
            append_traditional_word(&mut result, &text[start..offset]);
            result.push(character);
            start = offset + character.len_utf8();
        }
    }
    append_traditional_word(&mut result, &text[start..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_simplified_forms_and_preserves_shared_characters() {
        for word in [
            "开发",
            "后端测试",
            "数据库",
            "简体中文",
            "发",
            "测试",
            "Python后端API",
        ] {
            assert!(!is_traditional_candidate(word), "{word}");
        }
        for word in [
            "開發",
            "後端測試",
            "資料庫",
            "繁體中文",
            "發",
            "測試",
            "皇后",
            "乾杯",
            "台灣",
            "Python API",
        ] {
            assert!(is_traditional_candidate(word), "{word}");
        }
        assert_eq!(
            traditional_fallback("开发Python后端API"),
            "開發Python後端API"
        );
    }
}
