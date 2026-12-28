//! Keyboard-independent Zhuyin readings. Syllables are space-delimited,
//! first tone is unmarked, and the neutral-tone dot follows the phonemes.

const KEYS: &[u8] = b"1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/- 6347";
const SYMBOLS: &[char] = &[
    'ㄅ', 'ㄆ', 'ㄇ', 'ㄈ', 'ㄉ', 'ㄊ', 'ㄋ', 'ㄌ', 'ㄍ', 'ㄎ', 'ㄏ', 'ㄐ', 'ㄑ', 'ㄒ', 'ㄓ', 'ㄔ',
    'ㄕ', 'ㄖ', 'ㄗ', 'ㄘ', 'ㄙ', 'ㄧ', 'ㄨ', 'ㄩ', 'ㄚ', 'ㄛ', 'ㄜ', 'ㄝ', 'ㄞ', 'ㄟ', 'ㄠ', 'ㄡ',
    'ㄢ', 'ㄣ', 'ㄤ', 'ㄥ', 'ㄦ', 'ˉ', 'ˊ', 'ˇ', 'ˋ', '˙',
];

const fn dachen_symbols() -> [char; 128] {
    let mut symbols = ['\0'; 128];
    let mut i = 0;
    while i < KEYS.len() {
        symbols[KEYS[i] as usize] = SYMBOLS[i];
        i += 1;
    }
    symbols
}

const DACHEN_SYMBOLS: [char; 128] = dachen_symbols();

fn component(symbol: char) -> Option<u8> {
    match symbol {
        'ㄅ'..='ㄙ' => Some(1),
        'ㄧ'..='ㄩ' => Some(2),
        'ㄚ'..='ㄦ' => Some(3),
        'ˉ' | 'ˊ' | 'ˇ' | 'ˋ' | '˙' => Some(4),
        _ => None,
    }
}

/// Accept spaces or hyphens, and recognize the neutral dot at either end.
pub fn normalize_zhuyin(input: &str) -> Option<String> {
    let mut output = String::with_capacity(input.len());
    for syllable in input.split(|ch: char| ch.is_whitespace() || ch == '-') {
        if syllable.is_empty() {
            continue;
        }
        let (body, leading_neutral) = match syllable.strip_prefix('˙') {
            Some(rest) => (rest, true),
            None => (syllable, false),
        };
        if !output.is_empty() {
            output.push(' ');
        }
        let mut previous = 0;
        for symbol in body.chars() {
            let kind = component(symbol)?;
            if kind <= previous || (kind == 4 && (previous == 0 || leading_neutral)) {
                return None;
            }
            previous = kind;
            if symbol != 'ˉ' {
                output.push(symbol);
            }
        }
        if previous == 0 {
            return None;
        }
        if leading_neutral {
            output.push('˙');
        }
    }
    (!output.is_empty()).then_some(output)
}

/// Convert a Zhuyin reading to Dachen, including the first-tone Space.
pub fn zhuyin_to_dachen_keys(zhuyin: &str) -> Option<String> {
    let normalized = normalize_zhuyin(zhuyin)?;
    let mut output = String::with_capacity(normalized.len());
    for syllable in normalized.split(' ') {
        for symbol in syllable.chars() {
            let index = SYMBOLS.iter().position(|&value| value == symbol)?;
            output.push(KEYS[index] as char);
        }
        if !syllable.ends_with(['ˊ', 'ˇ', 'ˋ', '˙']) {
            output.push(' ');
        }
    }
    Some(output)
}

/// Convert complete Dachen syllables to canonical Zhuyin.
pub fn dachen_keys_to_zhuyin(keys: &str) -> Option<String> {
    let mut output = String::with_capacity(keys.len());
    emit_dachen_reading(keys, |symbol| {
        output.push(symbol);
        Some(())
    })?;
    Some(output)
}

// Lookups in the domain index use this same encoder with an inline UTF-8
// buffer to avoid allocating for every suffix on a keystroke.
pub(crate) fn emit_dachen_reading(
    keys: &str,
    mut emit: impl FnMut(char) -> Option<()>,
) -> Option<()> {
    let mut previous = 0;
    let mut separated = false;
    for key in keys.bytes() {
        let symbol = *DACHEN_SYMBOLS.get(key as usize)?;
        let kind = component(symbol)?;
        if kind == 4 {
            if previous == 0 {
                return None;
            }
            if symbol != 'ˉ' {
                emit(symbol)?;
            }
            previous = 0;
            separated = true;
        } else {
            if kind <= previous {
                return None;
            }
            if separated {
                emit(' ')?;
                separated = false;
            }
            emit(symbol)?;
            previous = kind;
        }
    }
    separated.then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_and_zhuyin_round_trip() {
        for reading in [
            "ㄋㄧˇ ㄏㄠˇ",
            "ㄅㄨˋ ㄕㄨˇ",
            "ㄐㄧ ㄑㄧˋ",
            "ㄏㄞˊ ㄗ˙",
            "ㄦ",
        ] {
            let keys = zhuyin_to_dachen_keys(reading).unwrap();
            assert_eq!(dachen_keys_to_zhuyin(&keys).as_deref(), Some(reading));
        }
        assert_eq!(
            normalize_zhuyin(" ㄏㄞˊ-˙ㄗ \tㄧㄣˉ ").as_deref(),
            Some("ㄏㄞˊ ㄗ˙ ㄧㄣ")
        );
        assert_eq!(
            zhuyin_to_dachen_keys("ㄋㄧˇ ㄏㄠˇ").as_deref(),
            Some("su3cl3")
        );
    }

    #[test]
    fn rejects_malformed_and_partial_readings() {
        for reading in [
            "",
            "su3",
            "˙",
            "ㄅㄆ",
            "ㄚㄧ",
            "ㄋˇㄧ",
            "ㄋㄧ˙˙",
            "˙ㄋㄧˇ",
            "ㄋㄧ 早",
        ] {
            assert!(normalize_zhuyin(reading).is_none(), "{reading}");
        }
        for keys in ["", "su", "s1u3", "su33", "su3 cl3", "@3"] {
            assert!(dachen_keys_to_zhuyin(keys).is_none(), "{keys}");
        }
    }
}
