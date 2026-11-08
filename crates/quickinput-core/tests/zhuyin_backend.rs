use quickinput_core::{ChewingBackend, KeyStroke, ZhuyinBackend};
use std::path::PathBuf;

fn resources() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources")
}

fn keys(raw: &str) -> Vec<KeyStroke> {
    raw.chars()
        .map(|c| {
            if c == ' ' {
                KeyStroke::space()
            } else {
                KeyStroke::character(c)
            }
        })
        .collect()
}

#[test]
fn decodes_real_zhuyin() {
    let temp = tempfile::tempdir().unwrap();
    let mut backend = ChewingBackend::open(&resources(), temp.path()).unwrap();
    for (raw, expected) in [
        ("su3", "你"),
        ("g3m/4", "使用"),
        ("d9 z8 ", "開發"),
        ("c.42j0 ", "後端"),
    ] {
        let result = backend.decode(&keys(raw)).unwrap();
        assert!(
            result.candidates.iter().any(|c| c == expected),
            "{raw}: {result:?}"
        );
        assert!(!result.syllable_pending, "{raw}");
    }
}

#[test]
fn phonetic_punctuation_and_tones_remain_phonetic() {
    let temp = tempfile::tempdir().unwrap();
    let mut backend = ChewingBackend::open(&resources(), temp.path()).unwrap();
    for (raw, expected) in [("c.4", "後"), ("m/4", "用"), ("2j0 ", "端")] {
        let result = backend.decode(&keys(raw)).unwrap();
        assert!(
            result.candidates.iter().any(|c| c == expected),
            "{raw}: {result:?}"
        );
    }
    assert!(backend.decode(&keys("su")).unwrap().syllable_pending);
}

#[test]
fn rejects_missing_dictionary() {
    let temp = tempfile::tempdir().unwrap();
    assert!(ChewingBackend::open(&temp.path().join("missing"), temp.path()).is_err());
}

#[test]
fn rejects_corrupt_dictionary_instead_of_using_builtin_mini_dictionary() {
    let temp = tempfile::tempdir().unwrap();
    let dicts = temp.path().join("dictionaries/generated");
    std::fs::create_dir_all(&dicts).unwrap();
    for name in ["tsi.dat", "word.dat", "symbols.dat", "swkb.dat"] {
        std::fs::write(dicts.join(name), b"invalid").unwrap();
    }
    assert!(ChewingBackend::open(temp.path(), temp.path()).is_err());
}
