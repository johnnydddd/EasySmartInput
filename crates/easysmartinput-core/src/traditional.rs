//! Traditional Chinese orthography checks using pinned OpenCC conversion data.
use aho_corasick::{AhoCorasick, MatchKind};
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

struct PhraseMatcher {
    matcher: AhoCorasick,
    replacements: Vec<Option<&'static str>>,
}

fn phrases() -> &'static PhraseMatcher {
    static INDEX: OnceLock<PhraseMatcher> = OnceLock::new();
    INDEX.get_or_init(|| {
        // Identity phrases such as 皇后 protect against an overlapping 后面.
        let (patterns, replacements): (Vec<_>, Vec<_>) = PHRASES
            .lines()
            .filter_map(|line| {
                let (source, values) = line.split_once('\t')?;
                let replacement = values.split_whitespace().next()?;
                let convert = !values.split_whitespace().any(|item| item == source)
                    && source.chars().count() == replacement.chars().count();
                Some((source, convert.then_some(replacement)))
            })
            .unzip();
        let matcher = AhoCorasick::builder()
            .match_kind(MatchKind::LeftmostLongest)
            .build(patterns)
            .expect("bundled OpenCC phrases must compile");
        PhraseMatcher {
            matcher,
            replacements,
        }
    })
}

pub(crate) fn is_traditional_candidate(text: &str) -> bool {
    let index = phrases();
    !text.chars().any(|c| characters().contains_key(&c))
        && !index
            .matcher
            .find_iter(text)
            .any(|m| index.replacements[m.pattern().as_usize()].is_some())
}

fn append_characters(output: &mut String, text: &str) {
    for character in text.chars() {
        if let Some(mapped) = characters().get(&character) {
            output.push_str(mapped);
        } else {
            output.push(character);
        }
    }
}

pub(crate) fn traditional_fallback(text: &str) -> String {
    let index = phrases();
    let mut output = String::with_capacity(text.len());
    let mut start = 0;
    for m in index.matcher.find_iter(text) {
        if let Some(mapped) = index.replacements[m.pattern().as_usize()] {
            append_characters(&mut output, &text[start..m.start()]);
            output.push_str(mapped);
            start = m.end();
        }
    }
    append_characters(&mut output, &text[start..]);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_simplified_forms_and_preserves_shared_characters() {
        assert_eq!(
            traditional_fallback("我在后面等你API里面"),
            "我在後面等你API裏面"
        );
        assert_eq!(traditional_fallback("皇后面前"), "皇后面前");
        assert!(!is_traditional_candidate("我在后面"));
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
