mod common;
use common::*;
use easysmartinput_core::*;

fn toggle(engine: &mut Engine) -> EngineResponse {
    let event = serde_json::from_value(serde_json::json!({ "type": "toggle_input_mode" }))
        .expect("The input-mode switch must be supported by the event protocol");
    engine.handle(event)
}

#[test]
fn english_mode_sends_even_ambiguous_zhuyin_keys_immediately() {
    let (mut e, _temp) = engine();
    let switched = toggle(&mut e);
    assert!(switched.handled);
    assert_eq!(
        serde_json::to_value(switched).unwrap()["input_mode"],
        "english"
    );
    for c in "su3g3m/4PythonAPIuserId.,;-123".chars() {
        let r = e.handle(InputEvent::Key(KeyStroke::character(c)));
        assert!(r.handled, "{c}");
        assert_eq!(r.commit_text, Some(c.to_string()));
        assert!(r.preedit.is_empty() && r.candidates.is_empty());
        assert!(!r.candidates_visible);
    }
    assert!(e.handle(InputEvent::Commit).commit_text.is_none());
}

#[test]
fn toggling_commits_selected_text_once_and_restores_mixed_input() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "su3");
    press(&mut e, Key::Down);
    press(&mut e, Key::Up); // Select the raw fallback.
    let r = toggle(&mut e);
    assert_eq!(r.commit_text.as_deref(), Some("su3"));
    assert!(r.preedit.is_empty() && r.candidates.is_empty());
    assert!(e.handle(InputEvent::Commit).commit_text.is_none());
    let r = e.handle(InputEvent::Key(KeyStroke::character('g')));
    assert_eq!(r.commit_text.as_deref(), Some("g"));
    assert!(toggle(&mut e).commit_text.is_none());
    let r = type_text(&mut e, "g3m/4");
    assert!(r.candidates.iter().any(|c| c.text == "使用"));
    assert!(r.commit_text.is_none());
}

#[test]
fn english_mode_preserves_shortcuts_navigation_and_literal_symbols() {
    let (mut e, _temp) = engine();
    toggle(&mut e);
    for key in [
        Key::Space,
        Key::Enter,
        Key::Backspace,
        Key::Tab,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Escape,
    ] {
        let r = press(&mut e, key);
        assert!(!r.handled && r.commit_text.is_none(), "{key:?}");
    }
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
        let r = e.handle(InputEvent::Key(KeyStroke {
            key: Key::Character,
            text: "c".into(),
            modifiers,
        }));
        assert!(!r.handled && r.commit_text.is_none());
    }
    let event = serde_json::from_value(serde_json::json!({
        "type": "key", "key": "literal", "text": "[", "modifiers": { "option": true }
    }))
    .unwrap();
    let r = e.handle(event);
    assert!(r.handled);
    assert_eq!(r.commit_text.as_deref(), Some("["));
    assert!(
        !e.handle(InputEvent::Key(KeyStroke::character('😀')))
            .handled
    );
    e.handle(InputEvent::Reset);
    let r = e.handle(InputEvent::Key(KeyStroke::character('s')));
    assert_eq!(
        r.commit_text.as_deref(),
        Some("s"),
        "Reset must retain the current mode"
    );
}
