mod common;
use common::*;
use quickinput_core::*;

#[test]
fn preserves_english_exactly() {
    let (mut e, _temp) = engine();
    for text in [
        "Python",
        "python",
        "API",
        "api",
        "userId",
        "getUserById",
        "main.py",
        "/api/users",
        "v1.2.3",
        "xqcustom",
    ] {
        type_text(&mut e, text);
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(text),
            "{text}"
        );
    }
}

#[test]
fn never_completes_prefix() {
    let (mut e, _temp) = engine();
    let mut raw = String::new();
    for c in "Pyt".chars() {
        raw.push(c);
        let response = e.handle(InputEvent::Key(KeyStroke::character(c)));
        assert_eq!(response.preedit, raw);
        for candidate in response
            .candidates
            .iter()
            .filter(|c| c.kind == CandidateKind::Raw)
        {
            assert_eq!(candidate.text, raw);
        }
        assert!(!response.candidates.iter().any(|c| c.text == "Python"));
    }
}

#[test]
fn replays_developer_sentence() {
    let (mut e, _temp) = engine();
    let mut output = String::new();
    let mut choose = |e: &mut Engine, raw: &str, text: &str| {
        let r = type_text(e, raw);
        let index = r
            .candidates
            .iter()
            .position(|c| c.text == text)
            .expect("real Chinese candidate");
        let r = e.handle(InputEvent::SelectCandidate { index });
        output.push_str(r.commit_text.as_deref().unwrap());
    };
    choose(&mut e, "g3m/4", "使用");
    output.push(' ');
    type_text(&mut e, "Python");
    output.push_str(press(&mut e, Key::Space).commit_text.as_deref().unwrap());
    // Chinese phrases may be confirmed through normal candidate selection.
    for (raw, text) in [("d9 z8 ", "開發"), ("c.42j0 ", "後端")] {
        let r = type_text(&mut e, raw);
        let index = r.candidates.iter().position(|c| c.text == text).unwrap();
        output.push_str(
            e.handle(InputEvent::SelectCandidate { index })
                .commit_text
                .as_deref()
                .unwrap(),
        );
    }
    output.push(' ');
    type_text(&mut e, "API");
    output.push_str(press(&mut e, Key::Enter).commit_text.as_deref().unwrap());
    assert_eq!(output, "使用 Python 開發後端 API");
}

#[test]
fn phonetic_punctuation_keeps_zhuyin() {
    let (mut e, _temp) = engine();
    for (raw, text) in [("su3", "你"), ("c.4", "後"), ("m/4", "用"), ("2j0 ", "端")] {
        let r = type_text(&mut e, raw);
        assert!(
            r.candidates
                .iter()
                .any(|c| c.kind == CandidateKind::Chinese && c.text == text),
            "{raw}: {r:?}"
        );
    }
}

#[test]
fn chinese_cursor_is_utf16_not_utf8() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "g3m/4");
    assert_eq!(r.preedit, "使用");
    assert_eq!(r.selection_utf16.location, 2);
    assert_eq!(r.selection_utf16.length, 0);
}
