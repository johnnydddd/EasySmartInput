mod common;
use common::*;
use quickinput_core::*;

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
