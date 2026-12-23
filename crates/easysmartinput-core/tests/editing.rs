mod common;
use common::*;
use easysmartinput_core::*;

#[test]
fn backspace_reclassifies_without_duplicating() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "sux");
    press(&mut e, Key::Backspace);
    let r = e.handle(InputEvent::Key(KeyStroke::character('3')));
    assert!(r.candidates.iter().any(|c| c.text == "你"));
    assert!(r.commit_text.is_none());
}

#[test]
fn escape_closes_then_clears() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "su3");
    let preedit = r.preedit;
    assert!(press(&mut e, Key::Down).candidates_visible);
    let r = press(&mut e, Key::Escape);
    assert!(!r.candidates_visible);
    assert_eq!(r.preedit, preedit);
    assert!(press(&mut e, Key::Escape).preedit.is_empty());
}

#[test]
fn first_tone_space_is_not_literal() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "d9");
    let r = press(&mut e, Key::Space);
    assert!(r.commit_text.is_none());
    assert!(r.candidates.iter().any(|c| c.text == "開"));
    let r = press(&mut e, Key::Space);
    assert_eq!(r.commit_text.as_deref(), Some("開 "));
}

#[test]
fn empty_navigation_passes_through() {
    let (mut e, _temp) = engine();
    for k in [
        Key::Space,
        Key::Enter,
        Key::Tab,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Backspace,
    ] {
        assert!(!press(&mut e, k).handled, "{k:?}");
    }
}

#[test]
fn shortcut_commits_once_then_passes_through() {
    let (mut e, _temp) = engine();
    for modifiers in [
        Modifiers {
            command: true,
            ..Default::default()
        },
        Modifiers {
            control: true,
            ..Default::default()
        },
        Modifiers {
            option: true,
            ..Default::default()
        },
    ] {
        type_text(&mut e, "Python");
        let r = e.handle(InputEvent::Key(KeyStroke {
            key: Key::Character,
            text: "c".into(),
            modifiers,
        }));
        assert_eq!(r.commit_text.as_deref(), Some("Python"));
        assert!(!r.handled);
        assert!(e.handle(InputEvent::Commit).commit_text.is_none());
    }
    for key in [Key::Tab, Key::Left, Key::Right] {
        type_text(&mut e, "API");
        let r = press(&mut e, key);
        assert_eq!(r.commit_text.as_deref(), Some("API"));
        assert!(!r.handled);
    }
}

#[test]
fn non_ascii_is_passed_through_after_committing() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "API");
    let r = e.handle(InputEvent::Key(KeyStroke::character('😀')));
    assert_eq!(r.commit_text.as_deref(), Some("API"));
    assert!(!r.handled);
}

#[test]
fn changing_a_suffix_after_backspace_preserves_the_composed_prefix() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "su3cl3su3cl3su3cl4");
    assert!(press(&mut e, Key::Backspace).preedit.ends_with('你'));
    for key in ['c', 'l'] {
        e.handle(InputEvent::Key(KeyStroke::character(key)));
    }
    let r = e.handle(InputEvent::Key(KeyStroke::character('3')));
    assert_eq!(r.preedit, "你好你好你好");
    let index = r
        .candidates
        .iter()
        .position(|c| c.text == "你好你好妳好")
        .unwrap();
    let selected = e.handle(InputEvent::SelectCandidate { index });
    assert!(selected.commit_text.is_none());
    assert_eq!(selected.preedit, "你好你好妳好");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("你好你好妳好")
    );
}

#[test]
fn backspace_in_lowercase_english_suffix_keeps_chinese_prefix() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "g3m/4python");
    assert_eq!(r.preedit, "使用python");
    let r = press(&mut e, Key::Backspace);
    assert_eq!(r.preedit, "使用pytho");
    assert!(r.commit_text.is_none());
    let r = e.handle(InputEvent::Key(KeyStroke::character('n')));
    assert_eq!(r.preedit, "使用python");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("使用python")
    );
}

#[test]
fn typo_and_backspace_do_not_revert_completed_zhuyin_prefix() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "g3m/4").preedit, "使用");
    for c in ['x', 'x'] {
        let r = e.handle(InputEvent::Key(KeyStroke::character(c)));
        assert!(r.preedit.starts_with("使用"), "{r:?}");
    }
    assert!(press(&mut e, Key::Backspace).preedit.starts_with("使用"));
    assert_eq!(press(&mut e, Key::Backspace).preedit, "使用");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("使用")
    );
}

#[test]
fn editing_a_known_english_then_chinese_suffix_retains_conversion() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "APIsu3cl3").preedit, "API你好");
    let r = press(&mut e, Key::Backspace);
    assert_eq!(r.preedit, "API你");
    for key in ['c', 'l'] {
        e.handle(InputEvent::Key(KeyStroke::character(key)));
    }
    let r = e.handle(InputEvent::Key(KeyStroke::character('3')));
    assert_eq!(r.preedit, "API你好");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("API你好")
    );
}

#[test]
fn preserved_prefix_still_allows_explicit_raw_selection_and_reset() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "g3m/4xx");
    assert!(r.preedit.starts_with("使用"));
    let raw = r
        .candidates
        .iter()
        .position(|c| c.kind == CandidateKind::Raw)
        .unwrap();
    assert_eq!(
        e.handle(InputEvent::SelectCandidate { index: raw })
            .commit_text
            .as_deref(),
        Some("g3m/4xx")
    );
    type_text(&mut e, "g3m/4xx");
    for _ in 0..7 {
        press(&mut e, Key::Backspace);
    }
    let r = e.handle(InputEvent::Key(KeyStroke::character('P')));
    assert_eq!(r.preedit, "P");
}

#[test]
fn confirming_an_incomplete_suffix_preserves_completed_chinese() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "g3m/4su");
    assert!(r.preedit.starts_with("使用"));
    let r = press(&mut e, Key::Enter);
    assert!(r.commit_text.as_deref().unwrap().starts_with("使用"));
}

#[test]
fn confirming_incomplete_mixed_tail_keeps_converted_chinese() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "APIsu3cl3").preedit, "API你好");
    assert_eq!(press(&mut e, Key::Backspace).preedit, "API你");
    e.handle(InputEvent::Key(KeyStroke::character('c')));
    let r = e.handle(InputEvent::Key(KeyStroke::character('l')));
    assert_eq!(r.preedit, "API你ㄏㄠ");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("API你ㄏㄠ")
    );
}

#[test]
fn invalid_tail_is_not_learned_as_chinese_candidate() {
    let (mut e, temp) = engine();
    assert_eq!(type_text(&mut e, "g3m/4xx").preedit, "使用xx");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("使用xx")
    );
    let store = UserStore::open(&temp.path().join("user.sqlite3")).unwrap();
    assert_eq!(store.choice_count("g3m/4xx", "使用xx"), 0);
}

#[test]
fn backspace_deletes_one_displayed_han_instead_of_one_phonetic_key() {
    let (mut e, _temp) = engine();
    for (keys, before, after) in [
        ("su3cl3", "你好", "你"),
        ("g3m/4", "使用", "使"),
        ("d9 z8 ", "開發", "開"),
        ("APIsu3cl3", "API你好", "API你"),
        ("ej/412vu;4", "共12項", "共12"),
        ("ej/41vu;4", "共1項", "共1"),
    ] {
        assert_eq!(type_text(&mut e, keys).preedit, before);
        let r = press(&mut e, Key::Backspace);
        assert_eq!(r.preedit, after, "{keys}");
        assert!(r.commit_text.is_none());
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(after)
        );
    }
    assert_eq!(type_text(&mut e, "su3").preedit, "你");
    assert!(press(&mut e, Key::Backspace).preedit.is_empty());
}

#[test]
fn backspace_keeps_editing_unfinished_zhuyin_one_key_at_a_time() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "su3cl").preedit, "你ㄏㄠ");
    assert_eq!(press(&mut e, Key::Backspace).preedit, "你ㄏ");
    assert_eq!(press(&mut e, Key::Backspace).preedit, "你");
    assert!(press(&mut e, Key::Backspace).preedit.is_empty());
}

#[test]
fn repeated_deletion_preserves_numeric_and_chinese_boundaries() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "ej/412vu;4").preedit, "共12項");
    for expected in ["共12", "共1", "共", ""] {
        assert_eq!(press(&mut e, Key::Backspace).preedit, expected);
    }
    let r = type_text(&mut e, "su3");
    let candidate = r.candidates.iter().position(|c| c.text == "你").unwrap();
    assert_eq!(
        e.handle(InputEvent::SelectCandidate { index: candidate })
            .preedit,
        "你"
    );
    assert_eq!(press(&mut e, Key::Enter).commit_text.as_deref(), Some("你"));
    assert!(!press(&mut e, Key::Backspace).handled);
}

#[test]
fn middle_sentence_candidate_selection_keeps_both_sides_editable() {
    let (mut e, _temp) = engine();
    assert_eq!(
        type_text(&mut e, "su3cl3su3cl3su3cl3").preedit,
        "你好你好你好"
    );
    for location in [4, 3, 2] {
        let r = press(&mut e, Key::Left);
        assert!(r.commit_text.is_none());
        assert_eq!(r.selection_utf16.location, location);
        assert_eq!(r.selection_utf16.length, 1);
    }
    let r = press(&mut e, Key::Down);
    let index = r
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("妳") && c.text == "你好妳好你好")
        .unwrap();
    let chosen = e.handle(InputEvent::SelectCandidate { index });
    assert_eq!(chosen.preedit, "你好妳好你好");
    assert!(chosen.commit_text.is_none());
    let r = press(&mut e, Key::Right);
    assert_eq!(r.selection_utf16.location, 3);
    let r = press(&mut e, Key::Down);
    assert!(r
        .candidates
        .iter()
        .all(|c| c.text.starts_with("你好") && c.text.ends_with("你好")));
    assert_eq!(press(&mut e, Key::Escape).preedit, "你好妳好你好");
    assert_eq!(press(&mut e, Key::Right).selection_utf16.location, 4);
    let r = press(&mut e, Key::Down);
    let index = r
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("妳") && c.text == "你好妳好妳好")
        .unwrap();
    assert_eq!(
        e.handle(InputEvent::SelectCandidate { index }).preedit,
        "你好妳好妳好"
    );
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("你好妳好妳好")
    );
}

#[test]
fn middle_selection_in_mixed_text_uses_correct_raw_reading() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "g3m/4APIsu3cl3").preedit, "使用API你好");
    let r = press(&mut e, Key::Left);
    assert_eq!(r.selection_utf16.location, 5);
    assert_eq!(r.selection_utf16.length, 1);
    let r = press(&mut e, Key::Down);
    let index = r
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("妳") && c.text == "使用API妳好")
        .unwrap();
    e.handle(InputEvent::HighlightCandidate { index });
    let r = press(&mut e, Key::Enter);
    assert_eq!(r.preedit, "使用API妳好");
    assert!(r.commit_text.is_none());
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("使用API妳好")
    );
}

#[test]
fn middle_word_highlight_matches_candidate_length() {
    let (mut e, _temp) = engine();
    assert_eq!(
        type_text(&mut e, "su3cl3su3cl3su3cl3").preedit,
        "你好你好你好"
    );
    press(&mut e, Key::Left);
    press(&mut e, Key::Left);
    let r = press(&mut e, Key::Down);
    let index = r
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("妳好"))
        .unwrap();
    let r = e.handle(InputEvent::HighlightCandidate { index });
    assert_eq!(
        (r.selection_utf16.location, r.selection_utf16.length),
        (2, 2)
    );
    let r = press(&mut e, Key::Escape);
    assert_eq!(
        (r.selection_utf16.location, r.selection_utf16.length),
        (3, 1)
    );
}
