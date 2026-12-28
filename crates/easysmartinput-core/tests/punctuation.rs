mod common;
use common::*;
use easysmartinput_core::*;

// Literal is a host-normalized keycap event, not native Option-generated text.
fn literal(text: &str, modifiers: Modifiers) -> InputEvent {
    InputEvent::Key(
        serde_json::from_value(serde_json::json!({
            "key": "literal", "text": text, "modifiers": modifiers
        }))
        .expect("The keycap event must be accepted by the event protocol"),
    )
}

#[test]
fn punctuation_commits_chinese_or_english_then_clears_composition() {
    let (mut e, _temp) = engine();
    for (raw, symbol, expected) in [("g3m/4", "<", "使用<"), ("Python", "[", "Python[")] {
        type_text(&mut e, raw);
        let r = e.handle(literal(symbol, Modifiers::default()));
        assert!(r.handled);
        assert_eq!(r.commit_text.as_deref(), Some(expected));
        assert!(r.preedit.is_empty() && r.candidates.is_empty());
        assert!(e.handle(InputEvent::Commit).commit_text.is_none());
    }
}

#[test]
fn punctuation_respects_selected_raw_candidate() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "su3");
    press(&mut e, Key::Up); // The final candidate is the untouched raw input.
    let r = e.handle(literal(
        ",",
        Modifiers {
            option: true,
            ..Default::default()
        },
    ));
    assert_eq!(r.commit_text.as_deref(), Some("su3,"));
    assert!(r.handled && r.preedit.is_empty() && !r.candidates_visible);
}

#[test]
fn invalid_literals_and_command_control_combinations_pass_through() {
    let (mut e, _temp) = engine();
    for text in ["", "ab", "a", "，", "😀", "\n"] {
        type_text(&mut e, "API");
        let r = e.handle(literal(text, Modifiers::default()));
        assert!(!r.handled, "{text:?}");
        assert_eq!(r.commit_text.as_deref(), Some("API"));
    }
    for modifiers in [
        Modifiers {
            command: true,
            option: true,
            shift: true,
            ..Default::default()
        },
        Modifiers {
            control: true,
            option: true,
            shift: true,
            ..Default::default()
        },
    ] {
        type_text(&mut e, "Rust");
        let r = e.handle(literal("!", modifiers));
        assert!(!r.handled);
        assert_eq!(r.commit_text.as_deref(), Some("Rust"));
    }
}

#[test]
fn unmodified_phonetic_punctuation_still_forms_chinese() {
    let (mut e, _temp) = engine();
    for (raw, expected) in [("c.4", "後"), ("m/4", "用")] {
        let r = type_text(&mut e, raw);
        assert!(r.commit_text.is_none());
        assert!(r.candidates.iter().any(|c| c.text == expected));
    }
}

#[test]
fn smart_width_uses_the_last_language_and_keeps_decimals_ascii() {
    let (mut e, _temp) = engine();
    let preferences = InputPreferences {
        punctuation_width: PunctuationWidth::Smart,
        ..Default::default()
    };
    e.handle(InputEvent::UpdatePreferences { preferences });
    for (keys, expected) in [("su3cl3", "你好。"), ("Python", "Python."), ("123", "123.")] {
        type_text(&mut e, keys);
        assert_eq!(
            e.handle(literal(".", Modifiers::default()))
                .commit_text
                .as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn smart_brackets_match_across_language_changes() {
    let (mut e, _temp) = engine();
    let preferences = InputPreferences {
        punctuation_width: PunctuationWidth::Smart,
        ..Default::default()
    };
    e.handle(InputEvent::UpdatePreferences { preferences });
    type_text(&mut e, "su3cl3");
    assert_eq!(
        e.handle(literal("(", Modifiers::default()))
            .commit_text
            .as_deref(),
        Some("你好（")
    );
    for key in "API".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(key)));
    }
    assert_eq!(
        e.handle(literal(")", Modifiers::default()))
            .commit_text
            .as_deref(),
        Some("API）")
    );
}

#[test]
fn smart_mode_adds_punctuation_when_enter_confirms_complete_text() {
    let (mut e, _temp) = engine();
    e.handle(InputEvent::UpdatePreferences {
        preferences: InputPreferences {
            punctuation_width: PunctuationWidth::Smart,
            ..Default::default()
        },
    });
    for (keys, original, expected) in [
        ("su3cl3", "你好", "你好。"),
        ("su3cl3a87", "你好嗎", "你好嗎？"),
        (
            "ji3y94hk4g454cjo4gj bj4y42j/4vm03y4ej/ s/6",
            "我在測試智慧輸入自動選字功能",
            "我在測試智慧輸入自動選字功能。",
        ),
    ] {
        let composing = type_text(&mut e, keys);
        assert_eq!(composing.preedit, original);
        assert!(composing.commit_text.is_none());
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(expected)
        );
    }

    for (keys, original) in [("API", "API"), ("123", "123"), ("gj bj4", "輸入")] {
        assert_eq!(type_text(&mut e, keys).preedit, original);
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(original)
        );
    }

    type_text(&mut e, "su3cl3");
    let mut enter = KeyStroke::named(Key::Enter);
    enter.modifiers.shift = true;
    assert_eq!(
        e.handle(InputEvent::Key(enter)).commit_text.as_deref(),
        Some("你好")
    );

    type_text(&mut e, "su3cl3");
    assert_eq!(
        e.handle(InputEvent::Commit).commit_text.as_deref(),
        Some("你好")
    );

    type_text(&mut e, "su3cl3");
    press(&mut e, Key::Down);
    assert!(press(&mut e, Key::Enter).commit_text.is_none());
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("你好。")
    );
}
