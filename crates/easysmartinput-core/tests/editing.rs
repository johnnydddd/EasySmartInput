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
    assert!(r.commit_text.is_none());
    assert_eq!(r.preedit, "開 ");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("開 ")
    );
}

#[test]
fn literal_spaces_keep_mixed_composition_editable() {
    let (mut e, _temp) = engine();
    for c in "g3m/4 Python d9 z8  c.42j0  API".chars() {
        let result = e.handle(InputEvent::Key(if c == ' ' {
            KeyStroke::space()
        } else {
            KeyStroke::character(c)
        }));
        assert!(result.commit_text.is_none(), "{c}: {result:?}");
    }
    assert_eq!(
        press(&mut e, Key::Space).preedit,
        "使用 Python 開發 後端 API "
    );
    assert_eq!(
        press(&mut e, Key::Backspace).preedit,
        "使用 Python 開發 後端 API"
    );
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("使用 Python 開發 後端 API")
    );
}

#[test]
fn literal_spaces_allow_repeated_spaces_and_chinese_after_english() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "Python");
    for expected in ["Python ", "Python  "] {
        let response = press(&mut e, Key::Space);
        assert!(response.commit_text.is_none());
        assert_eq!(response.preedit, expected);
    }
    for c in "su3cl3".chars() {
        assert!(e
            .handle(InputEvent::Key(KeyStroke::character(c)))
            .commit_text
            .is_none());
    }
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("Python  你好")
    );
}

#[test]
fn space_on_highlighted_raw_candidate_does_not_submit() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "su3").preedit, "你");
    press(&mut e, Key::Down);
    let response = press(&mut e, Key::Up);
    assert_eq!(
        response.candidates[response.selected_index.unwrap()].kind,
        CandidateKind::Raw
    );
    let response = press(&mut e, Key::Space);
    assert!(response.commit_text.is_none());
    assert_eq!(response.preedit, "你 ");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("你 ")
    );
}

#[test]
fn middle_deletion_keeps_later_literal_space_checkpoint() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "su3cl3 Python su3cl3");
    for _ in 0..9 {
        press(&mut e, Key::Left);
    }
    assert_eq!(press(&mut e, Key::Backspace).preedit, "你好Python 你好");
    for c in "su3cl3".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("你好你好Python 你好")
    );
}

#[test]
fn typing_at_middle_cursor_inserts_before_the_highlighted_word() {
    let (mut e, _temp) = engine();
    assert_eq!(
        type_text(&mut e, "ji3y/ ru8 u 2j04jp6y4").preedit,
        "我增加一段文字"
    );
    for _ in 0..6 {
        press(&mut e, Key::Left);
    }
    let position = e.handle(InputEvent::GetPreferences);
    assert_eq!(
        (
            position.selection_utf16.location,
            position.selection_utf16.length
        ),
        (1, 1)
    );
    for key in "vu;".chars() {
        let response = e.handle(InputEvent::Key(KeyStroke::character(key)));
        assert!(response.commit_text.is_none());
        assert!(response.preedit.ends_with("增加一段文字"));
    }
    let response = e.handle(InputEvent::Key(KeyStroke::character('3')));
    assert_eq!(response.preedit, "我想增加一段文字");
    assert_eq!(response.selection_utf16.location, 2);
    assert!(response.commit_text.is_none());
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("我想增加一段文字")
    );
}

#[test]
fn middle_insertion_completes_first_tone_and_can_be_deleted() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "su3cl3");
    press(&mut e, Key::Left);
    for key in "d9".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(key)));
    }
    let response = press(&mut e, Key::Backspace);
    assert_eq!(response.preedit, "你ㄎ好");
    let response = e.handle(InputEvent::Key(KeyStroke::character('9')));
    assert_eq!(response.preedit, "你ㄎㄞ好");
    let response = press(&mut e, Key::Space);
    assert_eq!(response.preedit, "你開好");
    assert!(response.commit_text.is_none());
    assert_eq!(press(&mut e, Key::Backspace).preedit, "你好");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("你好")
    );
}

#[test]
fn middle_insertion_can_continue_with_a_word_and_move_to_another_position() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "su3cl3");
    press(&mut e, Key::Left);
    for c in "g3m/4".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    let response = press(&mut e, Key::Right);
    assert_eq!(response.preedit, "你使用好");
    assert!(response.commit_text.is_none());
    for c in "su3cl3".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("你使用好你好")
    );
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
    assert_eq!(r.candidates[raw].display_text.as_deref(), Some("xx"));
    assert_eq!(
        e.handle(InputEvent::SelectCandidate { index: raw })
            .commit_text
            .as_deref(),
        Some("使用xx")
    );
    type_text(&mut e, "g3m/4xx");
    for _ in 0..7 {
        press(&mut e, Key::Backspace);
    }
    let r = e.handle(InputEvent::Key(KeyStroke::character('P')));
    assert_eq!(r.preedit, "P");
}

#[test]
fn raw_candidate_in_middle_shows_and_replaces_only_the_target() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "g3m/4APIsu3cl3").preedit, "使用API你好");
    press(&mut e, Key::Left);
    press(&mut e, Key::Left);
    let response = press(&mut e, Key::Down);
    let raw = response
        .candidates
        .iter()
        .position(|candidate| candidate.kind == CandidateKind::Raw)
        .unwrap();
    assert_eq!(
        response.candidates[raw].display_text.as_deref(),
        Some("su3")
    );
    assert_eq!(
        e.handle(InputEvent::SelectCandidate { index: raw })
            .commit_text
            .as_deref(),
        Some("使用APIsu3好")
    );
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
    for location in [5, 4, 3, 2] {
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
    press(&mut e, Key::Left);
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

#[test]
fn backspace_deletes_before_the_entire_highlighted_word() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "su3cl3su3cl3su3cl3");
    press(&mut e, Key::Left);
    press(&mut e, Key::Left);
    press(&mut e, Key::Left);
    let candidates = press(&mut e, Key::Down);
    let index = candidates
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("妳好"))
        .unwrap();
    e.handle(InputEvent::HighlightCandidate { index });
    let result = press(&mut e, Key::Backspace);
    assert_eq!(result.preedit, "你你好你好");
    assert!(!result.candidates_visible && result.commit_text.is_none());
    assert_eq!(
        (
            result.selection_utf16.location,
            result.selection_utf16.length
        ),
        (2, 1)
    );
}

#[test]
fn edit_every_boundary_without_sending_text_to_the_host() {
    let (mut engine, _temp) = engine();
    let mut cases = 0;
    for raw in [
        "su3cl3",
        "g3m/4APIsu3cl3",
        "APIsu3cl3",
        "su3cl3Python",
        "g3m/4Pythonru03gl3APIz8 g/ ",
        "ej/412.5vu;4",
        "su3cl3  su3cl3",
        "ji3y/ ru8 u 2j04jp6y4",
        "g3m/4su3cl3g3m/4",
        "5j/ jp6english",
    ] {
        let original = type_text(&mut engine, raw).preedit;
        let count = original.chars().count();
        for position in 0..=count {
            for key in [Key::Backspace, Key::ForwardDelete] {
                let start = type_text(&mut engine, raw);
                assert_eq!(start.preedit, original);
                let home = press(&mut engine, Key::Home);
                assert!(home.handled && home.commit_text.is_none(), "{raw}");
                for _ in 0..position {
                    assert!(press(&mut engine, Key::Right).commit_text.is_none());
                }
                let mut expected: Vec<_> = original.chars().collect();
                let index = if key == Key::Backspace {
                    position.checked_sub(1)
                } else {
                    (position < count).then_some(position)
                };
                if let Some(index) = index {
                    expected.remove(index);
                }
                let result = press(&mut engine, key);
                let expected: String = expected.into_iter().collect();
                assert_eq!(result.preedit, expected, "{raw} {position} {key:?}");
                assert!(result.handled && result.commit_text.is_none());
                let end = press(&mut engine, Key::End);
                assert_eq!(
                    end.selection_utf16.location + end.selection_utf16.length,
                    expected.encode_utf16().count()
                );
                assert_eq!(
                    press(&mut engine, Key::Enter).commit_text.as_deref(),
                    Some(expected.as_str())
                );
                cases += 1;
            }
        }
    }
    assert!(cases >= 100);
    println!("Checked {cases} editing sequences");
}

#[test]
fn emoji_is_explicit_and_replaces_only_the_trigger() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "ji3d9 vup ").preedit, "我開心");
    let menu = press(&mut e, Key::Down);
    assert_eq!(menu.candidates[1].text, "我😊");
    assert_eq!(menu.candidates[1].kind, CandidateKind::Emoji);
    press(&mut e, Key::Escape);
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("我開心")
    );
    type_text(&mut e, "d9 vup ");
    press(&mut e, Key::Down);
    press(&mut e, Key::Down);
    assert_eq!(press(&mut e, Key::Enter).commit_text.as_deref(), Some("😊"));
    assert!(e.handle(InputEvent::Commit).commit_text.is_none());
}

#[test]
fn both_arrows_open_first_page_for_the_last_character_or_a_middle_character() {
    let (mut engine, _temp) = engine();
    assert!(engine
        .handle(InputEvent::UpsertUserPhrase {
            reading: "ㄍㄜˋ ㄗˋ".into(),
            text: "個字".into(),
        })
        .error
        .is_none());
    for (raw, expected, moves, target) in [
        ("u/ e9 g4yjo4c.4u6ek4y4", "應該是最後一個字", 1, "y4"),
        ("g3m/4APIsu3cl3", "使用API你好", 2, "su3"),
    ] {
        let original = type_text(&mut engine, raw).preedit;
        assert_eq!(original, expected);
        let mut left = press(&mut engine, Key::Left);
        for _ in 1..moves {
            left = press(&mut engine, Key::Left);
        }
        let expected_location = original.chars().count() - moves;
        assert!(!left.candidates_visible && left.commit_text.is_none());
        assert_eq!(
            (left.selection_utf16.location, left.selection_utf16.length),
            (expected_location, 1)
        );
        let up = press(&mut engine, Key::Up);
        press(&mut engine, Key::Escape);
        let down = press(&mut engine, Key::Down);
        assert!(up.candidates_visible && down.candidates_visible && down.commit_text.is_none());
        assert_eq!(down.preedit, original);
        assert_eq!(up.selected_index, Some(0));
        assert_eq!(down.selected_index, Some(0));
        assert!(down.candidates.iter().any(|candidate| {
            candidate.kind == CandidateKind::Raw
                && candidate.display_text.as_deref() == Some(target)
        }));
        assert_eq!(press(&mut engine, Key::Down).selected_index, Some(1));
        assert_eq!(press(&mut engine, Key::Up).selected_index, Some(0));
    }
    type_text(&mut engine, "g4");
    for key in [Key::Up, Key::Down] {
        let opened = press(&mut engine, key);
        assert!(opened.candidates_visible && opened.candidates.len() > 12);
        assert_eq!(opened.selected_index, Some(0));
        let last = press(&mut engine, Key::Up);
        assert_eq!(last.selected_index, Some(opened.candidates.len() - 1));
        press(&mut engine, Key::Escape);
    }
}

#[test]
fn down_arrow_offers_pure_bopomofo_symbols_and_tone_marks() {
    let (mut e, _temp) = engine();

    // 驗證全部 37 個大千式注音符號皆可於未輸入聲調時按 ↓ 選出純注音符號
    let keys = "1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-";
    let symbols = [
        'ㄅ', 'ㄆ', 'ㄇ', 'ㄈ', 'ㄉ', 'ㄊ', 'ㄋ', 'ㄌ', 'ㄍ', 'ㄎ', 'ㄏ', 'ㄐ', 'ㄑ', 'ㄒ', 'ㄓ',
        'ㄔ', 'ㄕ', 'ㄖ', 'ㄗ', 'ㄘ', 'ㄙ', 'ㄧ', 'ㄨ', 'ㄩ', 'ㄚ', 'ㄛ', 'ㄜ', 'ㄝ', 'ㄞ', 'ㄟ',
        'ㄠ', 'ㄡ', 'ㄢ', 'ㄣ', 'ㄤ', 'ㄥ', 'ㄦ',
    ];
    for (k, expected) in keys.chars().zip(symbols) {
        let key_str = k.to_string();
        assert_eq!(type_text(&mut e, &key_str).preedit, expected.to_string());
        let menu = press(&mut e, Key::Down);
        assert!(menu.candidates_visible, "key {k} should open candidates");
        assert_eq!(menu.selected_index, Some(0));
        assert_eq!(menu.candidates[0].kind, CandidateKind::Symbol);
        assert_eq!(menu.candidates[0].text, expected.to_string());
        assert_eq!(
            menu.candidates[0].display_text.as_deref(),
            Some(expected.to_string().as_str())
        );
        assert_eq!(menu.candidates[1].kind, CandidateKind::Raw);
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(expected.to_string().as_str())
        );
    }

    // 驗證未完成多注音組合（如 ㄎㄨ）、按空白鍵確認與 Esc 取消行為
    assert_eq!(type_text(&mut e, "dj").preedit, "ㄎㄨ");
    let menu = press(&mut e, Key::Down);
    assert_eq!(menu.candidates[0].text, "ㄎㄨ");
    assert_eq!(menu.candidates[0].kind, CandidateKind::Symbol);
    let escaped = press(&mut e, Key::Escape);
    assert!(!escaped.candidates_visible);
    assert_eq!(escaped.preedit, "ㄎㄨ");
    press(&mut e, Key::Down);
    assert_eq!(
        press(&mut e, Key::Space).commit_text.as_deref(),
        Some("ㄎㄨ")
    );

    // 驗證 4 個獨立聲調鍵（6→ˊ、3→ˇ、4→ˋ、7→˙）按 ↓ 可選純聲調，直接 Enter 仍維持數字
    for (key, tone) in [('6', "ˊ"), ('3', "ˇ"), ('4', "ˋ"), ('7', "˙")] {
        let key_str = key.to_string();
        type_text(&mut e, &key_str);
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(key_str.as_str())
        );

        type_text(&mut e, &key_str);
        let menu = press(&mut e, Key::Down);
        assert!(menu.candidates_visible);
        assert_eq!(menu.candidates[0].kind, CandidateKind::Symbol);
        assert_eq!(menu.candidates[0].text, tone);
        assert_eq!(menu.candidates[0].display_text.as_deref(), Some(tone));
        assert_eq!(menu.candidates[1].kind, CandidateKind::Raw);
        assert_eq!(press(&mut e, Key::Enter).commit_text.as_deref(), Some(tone));
    }

    // 多位數字或英數結尾（如 23、mp4）按 ↓ 不應誤出聲調符號
    for literal in ["23", "mp4"] {
        type_text(&mut e, literal);
        let menu = press(&mut e, Key::Down);
        assert!(
            menu.candidates
                .iter()
                .all(|c| c.kind != CandidateKind::Symbol),
            "literal {literal} should not offer tone symbol"
        );
        press(&mut e, Key::Escape);
        press(&mut e, Key::Escape);
    }

    // 句尾接未完成注音（我ㄅ）按 ↓ 應保留前文並可送出「我ㄅ」或選第二項原文「我1」
    assert_eq!(type_text(&mut e, "ji31").preedit, "我ㄅ");
    let menu = press(&mut e, Key::Down);
    assert_eq!(menu.candidates[0].text, "我ㄅ");
    assert_eq!(menu.candidates[0].display_text.as_deref(), Some("ㄅ"));
    assert_eq!(menu.candidates[1].text, "我1");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("我ㄅ")
    );

    // 模擬以本輸入法直接拼出中文詞庫讀音「ㄎㄨˋ ㄧㄣ」並通過詞庫驗證
    let mut reading = String::new();
    for (seq, expect_tone) in [("dj", false), ("4", true)] {
        type_text(&mut e, seq);
        let menu = press(&mut e, Key::Down);
        assert_eq!(menu.candidates[0].kind, CandidateKind::Symbol);
        if expect_tone {
            assert_eq!(menu.candidates[0].text, "ˋ");
        }
        reading.push_str(&press(&mut e, Key::Enter).commit_text.unwrap());
    }
    reading.push(' ');
    type_text(&mut e, "up");
    press(&mut e, Key::Down);
    reading.push_str(&press(&mut e, Key::Enter).commit_text.unwrap());
    assert_eq!(reading, "ㄎㄨˋ ㄧㄣ");
    assert!(e
        .handle(InputEvent::ValidateUserPhrase {
            reading,
            text: "酷音".into(),
        })
        .error
        .is_none());
}

#[test]
fn phrase_candidates_stay_on_top_while_keeping_single_character_selectable() {
    let (mut e, _temp) = engine();
    assert_eq!(
        type_text(&mut e, "ul4q042j042k7so4bj/6").preedit,
        "要判斷的內容"
    );

    // 1. 句尾直接按 ↓：詞「內容」在上方，同時保留單字「容」可供選取
    let tail_menu = press(&mut e, Key::Down);
    let phrase_pos = tail_menu
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("內容"))
        .expect("should contain phrase 內容");
    let char_pos = tail_menu
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("容") && c.text == "要判斷的內容")
        .expect("should also contain single char 容");
    assert_eq!(phrase_pos, 0);
    assert!(phrase_pos < char_pos);
    press(&mut e, Key::Escape);

    // 2. 按 ← 標示「容」再按 ↓（句中選字路徑）：詞「內容」仍在上方，單字「容」亦可選取
    press(&mut e, Key::Left);
    let end_char_menu = press(&mut e, Key::Down);
    let mid_phrase_pos = end_char_menu
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("內容"))
        .expect("middle menu should contain phrase 內容");
    let mid_char_pos = end_char_menu
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("容") && c.text == "要判斷的內容")
        .expect("middle menu should also contain single char 容");
    assert_eq!(mid_phrase_pos, 0);
    assert!(mid_phrase_pos < mid_char_pos);
    let picked = e.handle(InputEvent::SelectCandidate {
        index: mid_char_pos,
    });
    assert_eq!(picked.preedit, "要判斷的內容");
    assert!(!picked.candidates_visible);

    // 3. 游標移到句中「斷」再按 ↓：詞「判斷」在上方，單字「斷」亦可選取
    for _ in 0..3 {
        press(&mut e, Key::Left);
    }
    let middle_menu = press(&mut e, Key::Down);
    let duan_phrase = middle_menu
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("判斷"))
        .expect("middle menu should contain phrase 判斷");
    let duan_char = middle_menu
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("斷") && c.text == "要判斷的內容")
        .expect("middle menu should also contain single char 斷");
    assert_eq!(duan_phrase, 0);
    assert!(duan_phrase < duan_char);
}

#[test]
fn common_colloquial_phrase_prevents_buxiao_xinjiu_mis_segmentation() {
    let (mut e, _temp) = engine();
    assert_eq!(
        type_text(&mut e, "1j4vul3vup ru.4nj/4tj xk7").preedit,
        "不小心就送出了"
    );
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("不小心就送出了")
    );
}

#[test]
fn caret_and_insertion_precede_wen_in_unconfirmed_text() {
    let (mut e, _temp) = engine();
    e.handle(InputEvent::UpsertUserPhrase {
        reading: "ㄊㄜˋ ㄕㄨˊ".into(),
        text: "特殊".into(),
    });
    assert_eq!(type_text(&mut e, "wk4gj62k7jp6y4").preedit, "特殊的文字");
    press(&mut e, Key::Left);
    let focus = press(&mut e, Key::Left);
    assert_eq!(focus.selection_utf16.location, 3);
    assert_eq!(focus.selection_utf16.length, 1);
    assert_eq!(focus.preedit, "特殊的文字");
    for c in "5j/ ".chars() {
        let key = if c == ' ' {
            KeyStroke::space()
        } else {
            KeyStroke::character(c)
        };
        assert!(e.handle(InputEvent::Key(key)).commit_text.is_none());
    }
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("特殊的中文字")
    );
}
