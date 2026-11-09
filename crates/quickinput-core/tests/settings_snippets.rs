mod common;
use common::*;
use quickinput_core::*;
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
        json!({"punctuation_width":"half","snippets_enabled":true})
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
