mod common;
use common::*;
use easysmartinput_core::*;
use serde_json::{json, Value};
use std::path::Path;

fn send(e: &mut Engine, value: Value) -> EngineResponse {
    e.handle(serde_json::from_value(value).expect("Settings/snippet event must be supported"))
}
fn settings(e: &mut Engine) -> Value {
    serde_json::to_value(send(e, json!({"type":"get_settings"}))).unwrap()
}
fn preferences(e: &mut Engine, width: &str, enabled: bool) {
    let r = send(
        e,
        json!({"type":"update_preferences", "preferences": {
            "punctuation_width":width,"snippets_enabled":enabled
        }}),
    );
    assert!(r.error.is_none(), "{:?}", r.error);
}
fn snippet(e: &mut Engine, trigger: &str, expansion: &str) -> EngineResponse {
    send(
        e,
        json!({"type":"upsert_snippet","trigger":trigger,"expansion":expansion}),
    )
}
fn literal(e: &mut Engine, text: &str) -> EngineResponse {
    send(
        e,
        json!({"type":"key","key":"literal","text":text,"modifiers":{"option":true}}),
    )
}
fn reopen(path: &Path) -> Engine {
    Engine::new(EngineConfig {
        resource_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
        user_data_dir: path.to_owned(),
    })
    .unwrap()
}

#[test]
fn settings_migrate_legacy_data_with_safe_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(temp.path().join("user.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE english_terms(term TEXT NOT NULL, normalized TEXT PRIMARY KEY);
        CREATE TABLE choices(reading TEXT NOT NULL,text TEXT NOT NULL,count INTEGER NOT NULL,last_used INTEGER NOT NULL,PRIMARY KEY(reading,text));
        INSERT INTO english_terms VALUES('MyTerm','myterm');
        INSERT INTO choices VALUES('su3','你',4,0);").unwrap();
    drop(db);
    let mut e = reopen(temp.path());
    let r = settings(&mut e);
    assert_eq!(
        r["preferences"],
        serde_json::to_value(InputPreferences::default()).unwrap()
    );
    assert_eq!(r["snippets"], json!([]));
    assert_eq!(r["english_terms"], json!(["MyTerm"]));
    assert_eq!(
        UserStore::open(&temp.path().join("user.sqlite3"))
            .unwrap()
            .choice_count("su3", "你"),
        4
    );
}

#[test]
fn settings_and_snippet_edits_validate_and_persist() {
    let (mut e, temp) = engine();
    preferences(&mut e, "full", false);
    assert!(
        snippet(&mut e, "apiurl", "https://api.example.com/\n路徑😀")
            .error
            .is_none()
    );
    assert!(snippet(&mut e, "apiurl", "changed\n\t😀").error.is_none());
    assert_eq!(
        settings(&mut e)["snippets"],
        json!([{"trigger":"apiurl","expansion":"changed\n\t😀"}])
    );
    for trigger in ["", "1api", "api url", "中文", "a/b", &"a".repeat(65)] {
        assert!(
            snippet(&mut e, trigger, "valid").error.is_some(),
            "{trigger:?}"
        );
    }
    for expansion in ["", "\0", "\u{1}", &"x".repeat(8193)] {
        assert!(snippet(&mut e, "bad", expansion).error.is_some());
    }
    drop(e);
    let mut e = reopen(temp.path());
    let r = settings(&mut e);
    assert_eq!(r["preferences"]["punctuation_width"], "full");
    assert_eq!(r["preferences"]["snippets_enabled"], false);
    assert_eq!(
        r["snippets"],
        json!([{"trigger":"apiurl","expansion":"changed\n\t😀"}])
    );
    let r = send(&mut e, json!({"type":"remove_snippet","trigger":"apiurl"}));
    assert!(r.error.is_none());
    drop(e);
    assert_eq!(settings(&mut reopen(temp.path()))["snippets"], json!([]));
}

#[test]
fn settings_fallback_is_shared_and_preserves_storage_warning() {
    let temp = tempfile::tempdir().unwrap();
    let blocked = temp.path().join("blocked");
    std::fs::write(&blocked, "not a directory").unwrap();
    let mut a = reopen(&blocked);
    let mut b = reopen(&blocked);
    let r = send(
        &mut a,
        json!({"type":"update_preferences","preferences":{"punctuation_width":"full","snippets_enabled":true}}),
    );
    assert!(r.error.is_some());
    assert!(snippet(&mut a, "sig", "您好😀").error.is_some());
    let r = settings(&mut b);
    assert!(r["error"].is_string());
    assert_eq!(r["preferences"]["punctuation_width"], "full");
    assert_eq!(
        r["snippets"],
        json!([{"trigger":"sig","expansion":"您好😀"}])
    );
}

#[test]
fn chinese_punctuation_respects_mode_digits_and_composition() {
    let (mut e, _temp) = engine();
    preferences(&mut e, "full", true);
    type_text(&mut e, "g3m/4");
    assert_eq!(literal(&mut e, "[").commit_text.as_deref(), Some("使用「"));
    for (raw, expected) in [
        (".", "。"),
        (",", "，"),
        ("!", "！"),
        ("?", "？"),
        ("[", "「"),
        ("]", "」"),
        ("{", "『"),
        ("}", "』"),
        ("<", "〈"),
        (">", "〉"),
        ("(", "（"),
        (")", "）"),
        (";", "；"),
        (":", "："),
        ("\"", "＂"),
        ("'", "＇"),
        ("9", "9"),
    ] {
        assert_eq!(
            literal(&mut e, raw).commit_text.as_deref(),
            Some(expected),
            "{raw}"
        );
    }
    assert!(type_text(&mut e, "c.4")
        .candidates
        .iter()
        .any(|c| c.text == "後"));
    type_text(&mut e, "main.py");
    assert_eq!(
        e.handle(InputEvent::Commit).commit_text.as_deref(),
        Some("main.py")
    );
    e.handle(InputEvent::ToggleInputMode);
    for raw in [".", ",", "[", "]", "<", "9"] {
        assert_eq!(literal(&mut e, raw).commit_text.as_deref(), Some(raw));
    }
}

#[test]
fn snippet_suggests_only_exact_trigger_and_tab_commits_once() {
    let (mut e, _temp) = engine();
    snippet(&mut e, "apiurl", "https://api.example.com/\n路徑😀");
    let r = type_text(&mut e, "api");
    assert!(r.snippet_suggestion.is_none());
    let r = type_text(&mut e, "apiurl");
    assert_eq!(
        r.snippet_suggestion.unwrap().expansion,
        "https://api.example.com/\n路徑😀"
    );
    let r = press(&mut e, Key::Tab);
    assert!(r.handled);
    assert_eq!(
        r.commit_text.as_deref(),
        Some("https://api.example.com/\n路徑😀")
    );
    assert!(r.preedit.is_empty() && r.snippet_suggestion.is_none());
    assert!(!press(&mut e, Key::Tab).handled);
    assert!(e.handle(InputEvent::Commit).commit_text.is_none());
    assert!(type_text(&mut e, "APIURL").snippet_suggestion.is_none());
    assert!(type_text(&mut e, "apiurlx").snippet_suggestion.is_none());
}

#[test]
fn snippet_dismissal_editing_and_normal_keys_never_auto_expand() {
    let (mut e, _temp) = engine();
    snippet(&mut e, "apiurl", "EXPANDED");
    for key in [Key::Enter, Key::Space, Key::Left, Key::Right] {
        type_text(&mut e, "apiurl");
        let r = press(&mut e, key);
        assert!(!r.commit_text.unwrap_or_default().contains("EXPANDED"));
    }
    type_text(&mut e, "apiurl");
    let r = press(&mut e, Key::Escape);
    assert!(r.snippet_suggestion.is_none());
    assert_eq!(r.preedit, "apiurl");
    assert_eq!(
        press(&mut e, Key::Tab).commit_text.as_deref(),
        Some("apiurl")
    );
    type_text(&mut e, "apiurl");
    assert!(press(&mut e, Key::Backspace).snippet_suggestion.is_none());
    let r = e.handle(InputEvent::Key(KeyStroke::character('l')));
    assert!(r.snippet_suggestion.is_some());
    let r = send(
        &mut e,
        json!({"type":"key","key":"tab","modifiers":{"shift":true}}),
    );
    assert!(!r.handled);
    assert_eq!(r.commit_text.as_deref(), Some("apiurl"));
    type_text(&mut e, "apiurl");
    let r = press(&mut e, Key::Down);
    assert!(r.candidates_visible && r.snippet_suggestion.is_none());
    assert!(!press(&mut e, Key::Tab).handled);
}

#[test]
fn snippet_after_unconfirmed_space_preserves_prefix() {
    let (mut e, _temp) = engine();
    snippet(&mut e, "apiurl", "URL");
    let result = type_text(&mut e, "su3cl3 apiurl");
    assert_eq!(result.preedit, "你好 apiurl");
    assert!(result.snippet_suggestion.is_some());
    assert_eq!(
        press(&mut e, Key::Tab).commit_text.as_deref(),
        Some("你好 URL")
    );
}

#[test]
fn english_snippet_probe_preserves_diverging_words_and_boundaries() {
    let (mut e, _temp) = engine();
    snippet(&mut e, "apiurl", "URL");
    e.handle(InputEvent::ToggleInputMode);
    let r = type_text(&mut e, "apiurl");
    assert!(r.snippet_suggestion.is_some());
    assert_eq!(r.preedit, "apiurl");
    assert_eq!(press(&mut e, Key::Tab).commit_text.as_deref(), Some("URL"));
    let r = type_text(&mut e, "apiX");
    assert_eq!(r.commit_text.as_deref(), Some("apiX"));
    assert!(r.preedit.is_empty());
    // A configured trigger must never match a suffix of a directly committed word.
    e.handle(InputEvent::Reset);
    let mut output = String::new();
    for c in "myapiurl".chars() {
        let r = e.handle(InputEvent::Key(KeyStroke::character(c)));
        assert!(r.snippet_suggestion.is_none());
        output.push_str(r.commit_text.as_deref().unwrap_or(""));
    }
    assert_eq!(output, "myapiurl");
    assert!(!press(&mut e, Key::Tab).handled);
    press(&mut e, Key::Space);
    for c in "apiurl".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    let r = press(&mut e, Key::Escape);
    assert_eq!(r.commit_text.as_deref(), Some("apiurl"));
    assert!(r.preedit.is_empty() && r.snippet_suggestion.is_none());
    for c in "apiurl".chars() {
        let r = e.handle(InputEvent::Key(KeyStroke::character(c)));
        assert!(
            r.snippet_suggestion.is_none(),
            "Esc allowed a suffix match after the preserved trigger"
        );
    }
}

#[test]
fn snippet_settings_snapshots_and_stale_confirmations_are_safe() {
    let (mut e, _temp) = engine();
    snippet(&mut e, "apiurl", "OLD");
    type_text(&mut e, "api");
    snippet(&mut e, "apiurl", "NEW");
    preferences(&mut e, "full", false);
    for c in "url".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    assert_eq!(press(&mut e, Key::Tab).commit_text.as_deref(), Some("OLD"));
    assert!(type_text(&mut e, "apiurl").snippet_suggestion.is_none());
    preferences(&mut e, "full", true);
    type_text(&mut e, "apiurl");
    let r = send(&mut e, json!({"type":"confirm_snippet","trigger":"other"}));
    assert!(!r.handled && r.commit_text.is_none());
    assert_eq!(r.preedit, "apiurl");
    let r = send(&mut e, json!({"type":"confirm_snippet","trigger":"apiurl"}));
    assert_eq!(r.commit_text.as_deref(), Some("NEW"));
    assert!(!send(&mut e, json!({"type":"confirm_snippet","trigger":"apiurl"})).handled);
    type_text(&mut e, "g3m/4");
    preferences(&mut e, "half", true);
    assert_eq!(literal(&mut e, ".").commit_text.as_deref(), Some("使用。"));
    assert_eq!(literal(&mut e, ".").commit_text.as_deref(), Some("."));
    assert!(type_text(&mut e, "su3")
        .candidates
        .iter()
        .any(|c| c.text == "你"));
}

#[test]
fn snippet_identifiers_accept_typed_underscore_but_not_invalid_literal_events() {
    let (mut e, _temp) = engine();
    snippet(&mut e, "user_id", "VALUE");
    for english in [false, true] {
        if english {
            e.handle(InputEvent::ToggleInputMode);
        }
        type_text(&mut e, "user");
        let r = send(
            &mut e,
            json!({"type":"key","key":"literal","text":"_","modifiers":{"shift":true}}),
        );
        assert!(r.commit_text.is_none());
        for c in "id".chars() {
            e.handle(InputEvent::Key(KeyStroke::character(c)));
        }
        assert_eq!(
            press(&mut e, Key::Tab).commit_text.as_deref(),
            Some("VALUE")
        );
        type_text(&mut e, "user");
        let r = send(&mut e, json!({"type":"key","key":"literal","text":""}));
        assert!(!r.handled && r.commit_text.as_deref() == Some("user"));
    }
}

#[test]
fn fullwidth_punctuation_keeps_shift_underscore_inside_english_identifiers() {
    let (mut e, _temp) = engine();
    preferences(&mut e, "full", true);
    type_text(&mut e, "main");
    let r = send(
        &mut e,
        json!({"type":"key","key":"literal","text":"_","modifiers":{"shift":true}}),
    );
    assert!(r.commit_text.is_none());
    assert_eq!(r.preedit, "main_");
    for c in "id".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    assert_eq!(
        e.handle(InputEvent::Commit).commit_text.as_deref(),
        Some("main_id")
    );
    type_text(&mut e, "main");
    let r = send(
        &mut e,
        json!({"type":"key","key":"literal","text":"_","modifiers":{"option":true,"shift":true}}),
    );
    assert_eq!(r.commit_text.as_deref(), Some("main＿"));
}

#[test]
fn english_probe_restarts_after_external_commit_or_mode_change() {
    let (mut e, _temp) = engine();
    snippet(&mut e, "apiurl", "URL");
    e.handle(InputEvent::ToggleInputMode);
    for c in "ordinary".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    // IMK commit callbacks and Preview mouse clicks can arrive without marked text.
    assert!(e.handle(InputEvent::Commit).commit_text.is_none());
    let mut r = EngineResponse::default();
    for c in "apiurl".chars() {
        r = e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    assert!(
        r.snippet_suggestion.is_some(),
        "External commit did not start a new input boundary"
    );
    e.handle(InputEvent::Commit);
    for c in "ordinary".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    e.handle(InputEvent::ToggleInputMode);
    e.handle(InputEvent::ToggleInputMode);
    for c in "apiurl".chars() {
        r = e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    assert!(
        r.snippet_suggestion.is_some(),
        "Mode change retained the previous English word boundary"
    );
}
