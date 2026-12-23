mod common;
use common::*;
use easysmartinput_core::*;
use std::path::PathBuf;

#[test]
fn english_prefix_does_not_block_first_tone_zhuyin() {
    let (mut engine, _temp) = engine();
    for (raw, expected) in [("g", "詩"), ("t", "吃"), ("n", "思")] {
        type_text(&mut engine, raw);
        let response = press(&mut engine, Key::Space);
        assert!(
            response.commit_text.is_none(),
            "{raw}: ASCII committed before first tone: {response:?}"
        );
        assert!(
            response
                .candidates
                .iter()
                .any(|c| c.kind == CandidateKind::Chinese && c.text == expected),
            "{raw}: missing first-tone candidate {expected}: {response:?}"
        );
        assert!(
            response
                .candidates
                .iter()
                .any(|c| c.kind == CandidateKind::Raw),
            "Raw fallback missing"
        );
    }
}

#[test]
fn failed_database_path_shares_memory_terms_without_reinterpreting_active_token() {
    let temp = tempfile::tempdir().unwrap();
    for corrupt in [false, true] {
        let root = temp.path().join(if corrupt {
            "corrupt"
        } else {
            "not-a-directory"
        });
        if corrupt {
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(root.join("user.sqlite3"), b"not a sqlite database").unwrap();
        } else {
            std::fs::write(&root, b"not a directory").unwrap();
        }
        let config = || EngineConfig {
            resource_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
            user_data_dir: root.clone(),
        };
        let mut a = Engine::new(config()).unwrap();
        let mut b = Engine::new(config()).unwrap();
        assert_eq!(type_text(&mut b, "su3").preedit, "你");
        let added = a.handle(InputEvent::AddEnglishTerm { term: "su".into() });
        assert!(added.error.is_some(), "Storage warning must remain visible");
        let listed = b.handle(InputEvent::ListEnglishTerms);
        assert_eq!(listed.preedit, "你", "Active token was reinterpreted");
        assert_eq!(
            listed.english_terms.as_deref(),
            Some(&["su".to_string()][..]),
            "Fallback cache was not shared"
        );
        assert_eq!(
            added.english_terms.as_deref(),
            Some(&["su".to_string()][..]),
            "Successful memory mutation needs a confirmed list"
        );
        assert_eq!(press(&mut b, Key::Enter).commit_text.as_deref(), Some("你"));
        assert_eq!(
            type_text(&mut b, "su").preedit,
            "su",
            "Next token did not see term"
        );
        let removed = a.handle(InputEvent::RemoveEnglishTerm { term: "su".into() });
        assert_eq!(removed.english_terms, Some(vec![]));
        assert!(b
            .handle(InputEvent::ListEnglishTerms)
            .english_terms
            .unwrap()
            .is_empty());
    }
}
