mod common;
use common::*;
use easysmartinput_core::*;

fn append(e: &mut Engine, keys: &str) -> EngineResponse {
    keys.chars()
        .map(|c| e.handle(InputEvent::Key(KeyStroke::character(c))))
        .last()
        .unwrap()
}

#[test]
fn tab_switches_only_the_ambiguous_syllable() {
    let (mut e, _temp) = engine();
    for keys in ["04", "54", "84", "94", "104"] {
        let original = type_text(&mut e, keys).preedit;
        let r = press(&mut e, Key::Tab);
        assert!(r.handled && r.commit_text.is_none());
        assert_eq!(r.preedit, keys);
        assert_eq!(press(&mut e, Key::Tab).preedit, original);
    }
    type_text(&mut e, "su3cl304");
    assert_eq!(press(&mut e, Key::Tab).preedit, "你好04");
    assert_eq!(append(&mut e, "su3").preedit, "你好04你");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("你好04你")
    );
}

#[test]
fn numeric_candidate_is_second_and_keeps_editing() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "04");
    let menu = press(&mut e, Key::Down);
    assert_eq!(menu.candidates[1].kind, CandidateKind::Raw);
    assert_eq!(menu.candidates[1].display_text.as_deref(), Some("04"));
    let r = e.handle(InputEvent::SelectCandidate { index: 1 });
    assert!(r.commit_text.is_none() && !r.candidates_visible);
    assert_eq!(r.preedit, "04");
    assert_eq!(append(&mut e, "-22330454").preedit, "04-22330454");
}

#[test]
fn number_formats_and_context_keep_zhuyin_available() {
    let (mut e, _temp) = engine();
    for keys in ["04-", "04-22330454", "0412", "2027/04/04", "04.5"] {
        assert_eq!(type_text(&mut e, keys).preedit, keys);
    }
    assert_eq!(type_text(&mut e, "045j4").preedit, "按住");
    assert_eq!(type_text(&mut e, "2u04cj8404").preedit, "電話04");
    assert_eq!(press(&mut e, Key::Tab).preedit, "電話按");
    assert_eq!(append(&mut e, "5j4").preedit, "電話按住");
    type_text(&mut e, "04");
    press(&mut e, Key::Tab);
    assert_eq!(press(&mut e, Key::Tab).preedit, "按");
    assert_eq!(append(&mut e, "12").preedit, "按12");
}

#[test]
fn toggle_preserves_right_side_of_inline_edit() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "su3cl3");
    press(&mut e, Key::Left);
    append(&mut e, "04");
    assert_eq!(press(&mut e, Key::Tab).preedit, "你04好");
    assert_eq!(press(&mut e, Key::Tab).preedit, "你按好");
    press(&mut e, Key::Tab);
    assert_eq!(append(&mut e, "su3").preedit, "你04你好");
    type_text(&mut e, "04su3");
    press(&mut e, Key::Left);
    press(&mut e, Key::Left);
    assert_eq!(press(&mut e, Key::Tab).preedit, "04你");
    assert_eq!(press(&mut e, Key::Tab).preedit, "按你");
}

#[test]
fn numeric_choice_preserves_zhuyin_and_snippet_priority() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "04");
    press(&mut e, Key::Down);
    press(&mut e, Key::Down);
    assert_eq!(press(&mut e, Key::Space).preedit, "04");
    assert_eq!(append(&mut e, "5j4").preedit, "04住");
    type_text(&mut e, "04");
    press(&mut e, Key::Tab);
    assert_eq!(press(&mut e, Key::Backspace).preedit, "0");
    assert_eq!(press(&mut e, Key::Backspace).preedit, "");
    e.handle(InputEvent::UpsertSnippet {
        trigger: "id04".into(),
        expansion: "代號".into(),
    });
    type_text(&mut e, "id04");
    assert_eq!(press(&mut e, Key::Tab).commit_text.as_deref(), Some("代號"));
}
