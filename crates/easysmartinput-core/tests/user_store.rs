mod common;
use common::*;
use easysmartinput_core::*;
use std::path::PathBuf;

#[test]
fn persists_terms_after_reopen() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("user.sqlite3");
    {
        let store = UserStore::open(&path).unwrap();
        store.add_english_term("MyBackend").unwrap();
        store.flush().unwrap();
    }
    let store = UserStore::open(&path).unwrap();
    assert_eq!(store.english_terms().unwrap(), vec!["MyBackend"]);
}

#[test]
fn validates_terms_without_changing_case() {
    let temp = tempfile::tempdir().unwrap();
    let store = UserStore::open(&temp.path().join("user.sqlite3")).unwrap();
    for bad in ["", " ", "two words", "中文", &"a".repeat(129)] {
        assert!(store.add_english_term(bad).is_err());
    }
    for good in ["C++", "Node.js", "user_id", "Python"] {
        store.add_english_term(good).unwrap();
    }
    store.add_english_term("python").unwrap();
    assert_eq!(store.english_terms().unwrap().len(), 4);
}

#[test]
fn learns_choices() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "su3");
    let index = r
        .candidates
        .iter()
        .position(|c| c.kind == CandidateKind::Chinese && c.text != "你")
        .unwrap();
    let chosen = r.candidates[index].text.clone();
    e.handle(InputEvent::SelectCandidate { index });
    let r = type_text(&mut e, "su3");
    assert_eq!(r.candidates[0].text, chosen);
}

#[test]
fn shared_terms_apply_on_next_token() {
    let temp = tempfile::tempdir().unwrap();
    let config = || EngineConfig {
        resource_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
        user_data_dir: temp.path().to_path_buf(),
    };
    let mut a = Engine::new(config()).unwrap();
    let mut b = Engine::new(config()).unwrap();
    let before = type_text(&mut b, "su3");
    assert_eq!(before.preedit, "你");
    // A newly recognized English token must not reinterpret B's active token.
    assert!(a
        .handle(InputEvent::AddEnglishTerm { term: "su".into() })
        .error
        .is_none());
    let list = b.handle(InputEvent::ListEnglishTerms);
    assert!(list.english_terms.unwrap().contains(&"su".into()));
    assert_eq!(list.preedit, "你");
    assert_eq!(press(&mut b, Key::Enter).commit_text.as_deref(), Some("你"));
    assert_eq!(type_text(&mut b, "su").preedit, "su");
}

#[test]
fn normalizes_matching_without_changing_output() {
    let (mut e, _temp) = engine();
    e.handle(InputEvent::AddEnglishTerm {
        term: "Python".into(),
    });
    type_text(&mut e, "python");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("python")
    );
    e.handle(InputEvent::RemoveEnglishTerm {
        term: "PYTHON".into(),
    });
    assert!(e
        .handle(InputEvent::ListEnglishTerms)
        .english_terms
        .unwrap()
        .is_empty());
}

#[test]
fn unwritable_store_keeps_typing() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("file");
    std::fs::write(&file, b"not a directory").unwrap();
    let mut e = Engine::new(EngineConfig {
        resource_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
        user_data_dir: file,
    })
    .unwrap();
    let r = type_text(&mut e, "Python");
    assert!(r.error.is_some());
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("Python")
    );
}

#[test]
fn queued_writes_do_not_block_key_path() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("user.sqlite3");
    let store = UserStore::open(&path).unwrap();
    let lock = rusqlite::Connection::open(&path).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    store.record_choice("su3", "你").unwrap();
    assert_eq!(store.choice_count("su3", "你"), 1);
    lock.execute_batch("ROLLBACK").unwrap();
    store.flush().unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    let count: i64 = db
        .query_row(
            "SELECT count FROM choices WHERE reading='su3' AND text='你'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn pin_write_failure_keeps_the_previous_state_and_can_be_retried() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("user.sqlite3");
    let store = UserStore::open(&path).unwrap();
    let lock = rusqlite::Connection::open(&path).unwrap();
    let pin = PinnedCandidate {
        reading: "su3".into(),
        text: "你".into(),
    };

    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(store.set_pinned_candidate(pin.clone(), true).is_err());
    assert!(store.pinned_candidates().is_empty());
    lock.execute_batch("ROLLBACK").unwrap();

    store.set_pinned_candidate(pin.clone(), true).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(store.set_pinned_candidate(pin.clone(), false).is_err());
    assert_eq!(store.pinned_candidates(), [pin.clone()]);
    lock.execute_batch("ROLLBACK").unwrap();
    drop(store);

    let reopened = UserStore::open(&path).unwrap();
    assert_eq!(reopened.pinned_candidates(), [pin.clone()]);
    reopened.set_pinned_candidate(pin, false).unwrap();
    drop(reopened);
    assert!(UserStore::open(&path)
        .unwrap()
        .pinned_candidates()
        .is_empty());
}
