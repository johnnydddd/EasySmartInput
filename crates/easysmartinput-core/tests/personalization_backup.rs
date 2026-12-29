mod common;
use common::*;
use easysmartinput_core::*;
use serde_json::{json, Value};
use std::path::Path;

fn send(engine: &mut Engine, event: Value) -> EngineResponse {
    engine.handle(serde_json::from_value(event).expect("Personalization event must be supported"))
}
fn settings(engine: &mut Engine) -> Value {
    serde_json::to_value(engine.handle(InputEvent::GetSettings)).unwrap()
}
fn backup(engine: &mut Engine) -> Value {
    let response = serde_json::to_value(send(engine, json!({"type":"get_backup"}))).unwrap();
    assert!(response["backup"].is_object(), "{response}");
    response["backup"].clone()
}
fn import(engine: &mut Engine, document: &Value, path: &Path) -> EngineResponse {
    std::fs::write(path, serde_json::to_vec(document).unwrap()).unwrap();
    send(engine, json!({"type":"import_backup","path":path}))
}
fn change_preferences(engine: &mut Engine, edits: Value) -> EngineResponse {
    let mut preferences = settings(engine)["preferences"].clone();
    for (key, value) in edits.as_object().unwrap() {
        preferences[key] = value.clone();
    }
    send(
        engine,
        json!({"type":"update_preferences","preferences":preferences}),
    )
}

#[test]
fn extended_preferences_validate_and_survive_reopen() {
    let (mut engine, temp) = engine();
    let result = change_preferences(
        &mut engine,
        json!({
            "show_mode_hint":false,"show_ai_hint":false,"mode_hint_duration_ms":1800,
            "candidate_font_size":24,"candidate_page_size":5,"candidate_orientation":"horizontal",
            "shortcuts":{"toggle_punctuation_width":{"key_code":35,"control":true,"option":true,"command":false,"shift":false}}
        }),
    );
    assert!(result.error.is_none(), "{:?}", result.error);
    let preferences = settings(&mut engine)["preferences"].clone();
    assert_eq!(preferences["show_mode_hint"], false);
    assert_eq!(preferences["show_ai_hint"], false);
    assert_eq!(preferences["candidate_font_size"], 24);
    assert_eq!(preferences["candidate_orientation"], "horizontal");
    UserStore::open(&temp.path().join("user.sqlite3"))
        .unwrap()
        .flush()
        .unwrap();
    drop(engine);
    let mut reopened = Engine::new(EngineConfig {
        resource_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
        user_data_dir: temp.path().to_owned(),
    })
    .unwrap();
    assert_eq!(settings(&mut reopened)["preferences"], preferences);
}

#[test]
fn invalid_preferences_and_duplicate_shortcuts_leave_settings_unchanged() {
    let (mut engine, _temp) = engine();
    let before = settings(&mut engine)["preferences"].clone();
    let binding = json!({"key_code":35,"control":true,"option":true,"command":false,"shift":false});
    for edits in [
        json!({"candidate_font_size":11}),
        json!({"candidate_font_size":33}),
        json!({"candidate_page_size":2}),
        json!({"candidate_page_size":13}),
        json!({"mode_hint_duration_ms":499}),
        json!({"mode_hint_duration_ms":3001}),
        json!({"shortcuts":{"open_settings":binding,"toggle_snippets":binding}}),
        json!({"shortcuts":{"open_settings":{"key_code":35,"control":false,"option":false,"command":true,"shift":false}}}),
        json!({"shortcuts":{"open_settings":{"key_code":48,"control":true,"option":true,"command":false,"shift":false}}}),
    ] {
        assert!(
            change_preferences(&mut engine, edits.clone())
                .error
                .is_some(),
            "{edits}"
        );
        assert_eq!(settings(&mut engine)["preferences"], before);
    }
}

#[test]
fn pinning_reorders_without_committing_and_applies_on_next_token() {
    let (mut engine, _temp) = engine();
    let original = type_text(&mut engine, "su3");
    let pinned = original
        .candidates
        .iter()
        .find(|c| c.kind == CandidateKind::Chinese && c.text != original.preedit)
        .unwrap()
        .text
        .clone();
    press(&mut engine, Key::Down);
    let response = send(
        &mut engine,
        json!({"type":"set_pinned_candidate","reading":"su3","text":pinned,"pinned":true}),
    );
    assert!(response.commit_text.is_none() && response.candidates_visible);
    assert_eq!(response.candidates[0].text, pinned);
    assert_eq!(response.preedit, original.preedit);
    assert_eq!(
        response.candidates[response.selected_index.unwrap()].text,
        original.preedit
    );
    let next = type_text(&mut engine, "su3");
    assert_eq!(next.preedit, pinned);
    let value = serde_json::to_value(&next).unwrap();
    assert_eq!(value["candidates"][0]["is_pinned"], true);
    assert_eq!(value["candidate_reading"], "su3");
    let result = send(
        &mut engine,
        json!({"type":"set_pinned_candidate","reading":"su3","text":pinned,"pinned":false}),
    );
    assert!(result.commit_text.is_none());
    assert_eq!(type_text(&mut engine, "su3").preedit, original.preedit);
    assert_eq!(settings(&mut engine)["pinned_candidates"], json!([]));
}

#[test]
fn horizontal_and_page_navigation_only_moves_open_candidates() {
    let (mut engine, _temp) = engine();
    assert!(change_preferences(
        &mut engine,
        json!({"candidate_page_size":3,"candidate_orientation":"horizontal"})
    )
    .error
    .is_none());
    type_text(&mut engine, "su3");
    let first = press(&mut engine, Key::Down);
    let down = send(&mut engine, json!({"type":"key","key":"page_down"}));
    let expected = 3.min(first.candidates.len() - 1);
    assert_eq!(down.selected_index, Some(expected));
    assert!(down.commit_text.is_none());
    let left = press(&mut engine, Key::Left);
    assert!(left.handled && left.commit_text.is_none());
    assert_eq!(left.selected_index, Some(expected.saturating_sub(1)));
    let up = send(&mut engine, json!({"type":"key","key":"page_up"}));
    assert_eq!(up.selected_index, Some(0));
    let highlight = send(&mut engine, json!({"type":"highlight_candidate","index":1}));
    assert_eq!(highlight.selected_index, Some(1));
    assert!(highlight.commit_text.is_none());
    press(&mut engine, Key::Escape);
    assert!(press(&mut engine, Key::Right).commit_text.is_some());
    assert!(!send(&mut engine, json!({"type":"key","key":"page_down"})).handled);
}

#[test]
fn backup_restores_every_customized_section_and_persists_atomically() {
    let (mut source, source_dir) = engine();
    source.handle(InputEvent::AddEnglishTerm {
        term: "ZBackend".into(),
    });
    send(
        &mut source,
        json!({"type":"upsert_snippet","trigger":"apiurl","expansion":"你好😀\nAPI"}),
    );
    change_preferences(
        &mut source,
        json!({"punctuation_width":"full","candidate_font_size":22}),
    );
    send(
        &mut source,
        json!({"type":"set_pinned_candidate","reading":"su3","text":"你","pinned":true}),
    );
    let store = UserStore::open(&source_dir.path().join("user.sqlite3")).unwrap();
    store.record_choice("su3", "你").unwrap();
    store.record_choice("su3", "你").unwrap();
    let document = backup(&mut source);
    assert_eq!(document["format"], "EasySmartInputBackup");
    assert_eq!(document["version"], 1);
    let (mut target, target_dir) = engine();
    target.handle(InputEvent::AddEnglishTerm {
        term: "Replaced".into(),
    });
    let result = import(
        &mut target,
        &document,
        &target_dir.path().join("backup.json"),
    );
    assert!(result.error.is_none(), "{:?}", result.error);
    assert_eq!(backup(&mut target), document);
    let db = rusqlite::Connection::open(target_dir.path().join("user.sqlite3")).unwrap();
    let count: i64 = db
        .query_row(
            "SELECT count FROM choices WHERE reading='su3' AND text='你'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 2);
    let terms: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM english_terms WHERE term='Replaced'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(terms, 0);
}

#[test]
fn invalid_or_oversized_backups_never_replace_existing_data() {
    let (mut engine, temp) = engine();
    engine.handle(InputEvent::AddEnglishTerm {
        term: "KeepMe".into(),
    });
    let before = backup(&mut engine);
    let mut invalid = Vec::new();
    let mut version = before.clone();
    version["version"] = json!(99);
    invalid.push(version);
    let mut format = before.clone();
    format["format"] = json!("OtherApp");
    invalid.push(format);
    let mut terms = before.clone();
    terms["english_terms"] = json!(["API", "api"]);
    invalid.push(terms);
    let mut snippets = before.clone();
    snippets["snippets"] = json!([{"trigger":"bad trigger","expansion":"x"}]);
    invalid.push(snippets);
    let mut font = before.clone();
    font["preferences"]["candidate_font_size"] = json!(1000);
    invalid.push(font);
    let mut pins = before.clone();
    pins["pinned_candidates"] = json!([{"reading":"","text":"你"}]);
    invalid.push(pins);
    for document in invalid {
        assert!(
            import(&mut engine, &document, &temp.path().join("bad.json"))
                .error
                .is_some()
        );
        assert_eq!(backup(&mut engine), before);
    }
    let path = temp.path().join("too-large.json");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    assert!(
        send(&mut engine, json!({"type":"import_backup","path":path}))
            .error
            .is_some()
    );
    assert_eq!(backup(&mut engine), before);
}

#[test]
fn restore_sql_failure_leaves_database_and_shared_cache_unchanged() {
    let (mut engine, temp) = engine();
    engine.handle(InputEvent::AddEnglishTerm {
        term: "KeepMe".into(),
    });
    let before = backup(&mut engine);
    let store = UserStore::open(&temp.path().join("user.sqlite3")).unwrap();
    store.flush().unwrap();
    let db = rusqlite::Connection::open(temp.path().join("user.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_restore BEFORE DELETE ON english_terms BEGIN SELECT RAISE(ABORT, 'test restore failure'); END;").unwrap();
    let mut document = before.clone();
    document["english_terms"] = json!(["ReplaceMe"]);
    assert!(
        import(&mut engine, &document, &temp.path().join("restore.json"))
            .error
            .is_some()
    );
    assert_eq!(backup(&mut engine), before);
    assert_eq!(store.english_terms().unwrap(), vec!["KeepMe"]);
    assert_eq!(
        db.query_row("SELECT term FROM english_terms", [], |row| row
            .get::<_, String>(0))
            .unwrap(),
        "KeepMe"
    );
}

#[test]
fn another_sessions_pin_changes_wait_until_the_next_token() {
    let (mut first, temp) = engine();
    let mut second = Engine::new(EngineConfig {
        resource_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
        user_data_dir: temp.path().to_owned(),
    })
    .unwrap();
    let original = type_text(&mut second, "su3");
    let pinned = original
        .candidates
        .iter()
        .find(|candidate| {
            candidate.kind == CandidateKind::Chinese && candidate.text != original.preedit
        })
        .unwrap()
        .text
        .clone();
    send(
        &mut first,
        json!({"type":"set_pinned_candidate","reading":"su3","text":pinned,"pinned":true}),
    );
    second.handle(InputEvent::Key(KeyStroke::character('x')));
    let continued = press(&mut second, Key::Backspace);
    assert_eq!(continued.preedit, original.preedit);
    assert_eq!(type_text(&mut second, "su3").preedit, pinned);
}

#[test]
fn restored_snippets_do_not_change_an_already_started_token() {
    let (mut first, temp) = engine();
    send(
        &mut first,
        json!({"type":"upsert_snippet","trigger":"qialias","expansion":"OLD"}),
    );
    let mut second = Engine::new(EngineConfig {
        resource_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
        user_data_dir: temp.path().to_owned(),
    })
    .unwrap();
    type_text(&mut second, "qiali");
    let mut document = backup(&mut first);
    document["snippets"][0]["expansion"] = json!("NEW");
    assert!(import(&mut first, &document, &temp.path().join("new.json"))
        .error
        .is_none());
    second.handle(InputEvent::Key(KeyStroke::character('a')));
    second.handle(InputEvent::Key(KeyStroke::character('s')));
    assert_eq!(
        press(&mut second, Key::Tab).commit_text.as_deref(),
        Some("OLD")
    );
    type_text(&mut second, "qialias");
    assert_eq!(
        press(&mut second, Key::Tab).commit_text.as_deref(),
        Some("NEW")
    );
}

#[test]
fn memory_fallback_can_restore_and_export_without_hiding_storage_warning() {
    let (mut source, temp) = engine();
    source.handle(InputEvent::AddEnglishTerm {
        term: "Recovered".into(),
    });
    let document = backup(&mut source);
    let blocked = temp.path().join("blocked");
    std::fs::write(&blocked, b"not a directory").unwrap();
    let mut memory = Engine::new(EngineConfig {
        resource_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
        user_data_dir: blocked,
    })
    .unwrap();
    let response = import(&mut memory, &document, &temp.path().join("recover.json"));
    assert!(response.error.is_some());
    assert_eq!(response.english_terms.unwrap(), vec!["Recovered"]);
    assert_eq!(backup(&mut memory), document);
}

#[test]
fn restored_choice_frequencies_wait_until_the_next_token() {
    let (mut first, temp) = engine();
    let mut second = Engine::new(EngineConfig {
        resource_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
        user_data_dir: temp.path().to_owned(),
    })
    .unwrap();
    let original = type_text(&mut second, "su3");
    let restored = original
        .candidates
        .iter()
        .find(|candidate| {
            candidate.kind == CandidateKind::Chinese && candidate.text != original.preedit
        })
        .unwrap()
        .text
        .clone();
    let mut document = backup(&mut first);
    document["choices"] = json!([{"reading":"su3","text":restored,"count":999}]);
    assert!(
        import(&mut first, &document, &temp.path().join("frequencies.json"))
            .error
            .is_none()
    );
    second.handle(InputEvent::Key(KeyStroke::character('x')));
    let continued = press(&mut second, Key::Backspace);
    assert_eq!(continued.preedit, original.preedit);
    assert_eq!(
        press(&mut second, Key::Enter).commit_text.as_deref(),
        Some(original.preedit.as_str())
    );
    assert_eq!(type_text(&mut second, "su3").preedit, restored);
}

#[test]
fn maximum_valid_frequency_remains_exportable_after_learning() {
    let (mut engine, temp) = engine();
    let mut document = backup(&mut engine);
    document["choices"] = json!([{"reading":"su3","text":"你","count":i64::MAX}]);
    assert!(
        import(&mut engine, &document, &temp.path().join("maximum.json"))
            .error
            .is_none()
    );
    assert_eq!(type_text(&mut engine, "su3").preedit, "你");
    press(&mut engine, Key::Enter);
    assert_eq!(backup(&mut engine)["choices"][0]["count"], json!(i64::MAX));
}

#[test]
fn pinning_during_a_long_composition_survives_reopen() {
    let (mut engine, temp) = engine();
    let reading = "g3m/4Pythonru03gl3APIz8 g/ ".repeat(12);
    assert!(reading.len() > 256);
    type_text(&mut engine, &reading);
    let shown = press(&mut engine, Key::Down);
    assert!(shown.candidates_visible);
    let candidate = shown
        .candidates
        .iter()
        .find(|candidate| candidate.kind == CandidateKind::Chinese)
        .unwrap();
    let pin = PinnedCandidate {
        reading,
        text: candidate.text.clone(),
    };
    let result = engine.handle(InputEvent::SetPinnedCandidate {
        reading: pin.reading.clone(),
        text: pin.text.clone(),
        pinned: true,
    });
    assert!(result.error.is_none(), "{:?}", result.error);
    assert!(result.candidates_visible && result.commit_text.is_none());
    assert!(result
        .candidates
        .iter()
        .any(|c| c.text == pin.text && c.is_pinned));
    drop(engine);

    let store = UserStore::open(&temp.path().join("user.sqlite3")).unwrap();
    assert_eq!(
        store.pinned_candidates(),
        [PinnedCandidate {
            reading: "z8 g/ ".into(),
            text: "發生".into()
        }]
    );
}

#[test]
fn middle_pin_ranks_first_and_survives_reopening_the_profile() {
    let (mut engine, temp) = engine();
    let pin = PinnedCandidate {
        reading: "su3cl3".into(),
        text: "妳好".into(),
    };
    type_text(&mut engine, &pin.reading);
    press(&mut engine, Key::Left);
    press(&mut engine, Key::Left);
    let menu = press(&mut engine, Key::Down);
    assert!(menu
        .candidates
        .iter()
        .any(|c| c.text == pin.text && !c.is_pinned));
    let saved = engine.handle(InputEvent::SetPinnedCandidate {
        reading: pin.reading.clone(),
        text: pin.text.clone(),
        pinned: true,
    });
    assert!(saved.error.is_none() && saved.commit_text.is_none());
    assert_eq!(saved.preedit, "你好");
    assert_eq!(saved.candidates[0].text, pin.text);
    assert!(saved.candidates[0].is_pinned);
    drop(engine);
    let store = UserStore::open(&temp.path().join("user.sqlite3")).unwrap();
    assert_eq!(
        store.pinned_candidates(),
        [PinnedCandidate {
            reading: "su3".into(),
            text: "妳".into()
        }]
    );
    drop(store);
    let mut reopened = Engine::new(EngineConfig {
        resource_dir: test_resources().to_owned(),
        user_data_dir: temp.path().to_owned(),
    })
    .unwrap();
    for raw in ["su3", "g3m/4APIsu3"] {
        type_text(&mut reopened, raw);
        let menu = press(&mut reopened, Key::Down);
        assert_eq!(menu.candidates[0].display_text.as_deref(), Some("妳"));
        assert!(menu.candidates[0].is_pinned);
        press(&mut reopened, Key::Enter);
        press(&mut reopened, Key::Enter);
    }
}

#[test]
fn ai_model_tier_defaults_to_standard_and_survives_reopen_and_backup() {
    let (mut engine, temp) = engine();
    assert_eq!(
        settings(&mut engine)["preferences"]["ai_model_tier"],
        "standard"
    );
    assert_eq!(
        engine
            .handle(InputEvent::GetPreferences)
            .preferences
            .unwrap()
            .ai_model_tier,
        AiModelTier::Standard
    );

    let updated = change_preferences(&mut engine, json!({"ai_model_tier": "advanced"}));
    assert!(updated.error.is_none(), "{:?}", updated.error);
    assert_eq!(
        updated.preferences.unwrap().ai_model_tier,
        AiModelTier::Advanced
    );

    let mut legacy_doc = backup(&mut engine);
    assert_eq!(legacy_doc["preferences"]["ai_model_tier"], "advanced");

    UserStore::open(&temp.path().join("user.sqlite3"))
        .unwrap()
        .flush()
        .unwrap();
    drop(engine);

    let mut reopened = Engine::new(EngineConfig {
        resource_dir: test_resources().to_owned(),
        user_data_dir: temp.path().to_owned(),
    })
    .unwrap();
    assert_eq!(
        reopened
            .handle(InputEvent::GetPreferences)
            .preferences
            .unwrap()
            .ai_model_tier,
        AiModelTier::Advanced
    );

    // 舊版備份若未包含 ai_model_tier，還原時應自動回退為 standard
    legacy_doc["preferences"]
        .as_object_mut()
        .unwrap()
        .remove("ai_model_tier");
    let restored = import(
        &mut reopened,
        &legacy_doc,
        &temp.path().join("legacy-tier.json"),
    );
    assert!(restored.error.is_none(), "{:?}", restored.error);
    assert_eq!(
        restored.preferences.unwrap().ai_model_tier,
        AiModelTier::Standard
    );
}
