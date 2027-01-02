mod common;
use common::*;
use easysmartinput_core::*;

fn add(e: &mut Engine, reading: String, text: &str) -> EngineResponse {
    e.handle(InputEvent::UpsertUserPhrase {
        reading,
        text: text.into(),
    })
}

#[test]
fn custom_phrases_rank_at_the_start_middle_and_end_of_composition() {
    for word in ["星河", "深海星河", "冬日星光照亮整座城市"] {
        let (mut e, _temp) = engine();
        let pairs = word.chars().count() / 2;
        let reading = vec!["ㄋㄧˇ ㄏㄠˇ"; pairs].join(" ");
        let keys = "su3cl3".repeat(pairs);
        assert!(add(&mut e, reading, word).error.is_none());

        for (raw, expected) in [
            (keys.clone(), word.to_owned()),
            (format!("ji3{keys}"), format!("我{word}")),
            (format!("ji3{keys}a87"), format!("我{word}嗎")),
        ] {
            assert_eq!(type_text(&mut e, &raw).preedit, expected);
            if raw.ends_with("a87") {
                press(&mut e, Key::Left);
                press(&mut e, Key::Left);
                assert_eq!(press(&mut e, Key::Down).candidates[0].text, expected);
            } else {
                assert_eq!(press(&mut e, Key::Down).candidates[0].text, expected);
            }
            e.handle(InputEvent::SelectCandidate { index: 0 });
            assert_eq!(
                press(&mut e, Key::Enter).commit_text.as_deref(),
                Some(expected.as_str())
            );
        }
    }
}

#[test]
fn valid_readings_are_normalized_and_pairs_can_be_deleted_independently() {
    let (mut e, profile) = engine();
    for (reading, text) in [
        ("ㄏㄞˊ-˙ㄗ", "星河"),
        ("ㄋㄧˇ ㄏㄠˇ", "星河"),
        ("ㄋㄧˇ ㄏㄠˇ", "雲海"),
    ] {
        assert!(add(&mut e, reading.into(), text).error.is_none());
    }
    for (reading, text) in [
        ("ㄏㄞˊ", "星河"),
        ("ㄋㄧˇ", "A"),
        ("ㄋㄧˇ ㄏㄠˇ", "星 河"),
        ("ㄋㄧㄏˇ", "星"),
        ("ㄅㄩ", "星"),
        ("ni3", "星"),
        ("ㄋㄧˇ", "一二三四五六七八九十一"),
    ] {
        assert!(add(&mut e, reading.into(), text).error.is_some());
    }
    let saved = e.handle(InputEvent::GetSettings).user_phrases.unwrap();
    assert_eq!(saved.len(), 3);
    assert!(saved.iter().any(|p| p.reading == "ㄏㄞˊ ㄗ˙"));
    e.handle(InputEvent::RemoveUserPhrase {
        reading: "ㄋㄧˇ-ㄏㄠˇ".into(),
        text: "星河".into(),
    });
    let replacement = e.handle(InputEvent::ReplaceUserPhrase {
        previous: UserPhrase::new("ㄏㄞˊ ㄗ˙", "星河".into()).unwrap(),
        reading: "ㄏㄞˊ ㄗ˙".into(),
        text: "星辰".into(),
    });
    assert!(replacement.error.is_none());
    assert_eq!(type_text(&mut e, "su3cl3").preedit, "雲海");

    let store = UserStore::open(&profile.path().join("user.sqlite3")).unwrap();
    store.flush().unwrap();
    let document = store.backup().unwrap();
    let mut legacy = serde_json::to_value(&document).unwrap();
    legacy.as_object_mut().unwrap().remove("user_phrases");
    legacy["preferences"]
        .as_object_mut()
        .unwrap()
        .remove("remember_mode_per_app");
    let restored: BackupDocument = serde_json::from_value(legacy).unwrap();
    assert!(restored.preferences.remember_mode_per_app);
    store.restore(restored).unwrap();
    assert!(store.user_phrases().is_empty());
    store
        .restore(serde_json::from_str(&serde_json::to_string(&document).unwrap()).unwrap())
        .unwrap();
    store.flush().unwrap();
    drop(e);
    drop(store);
    let reopened = UserStore::open(&profile.path().join("user.sqlite3")).unwrap();
    assert_eq!(
        reopened.backup().unwrap().user_phrases,
        document.user_phrases
    );
}

#[test]
fn custom_phrases_override_old_ranking_and_remain_protected_from_ai() {
    let (mut e, profile) = engine();
    let store = UserStore::open(&profile.path().join("user.sqlite3")).unwrap();
    for _ in 0..8 {
        store.record_choice("su3cl3", "你好").unwrap();
    }
    assert!(add(&mut e, "ㄋㄧˇ ㄏㄠˇ".into(), "星河").error.is_none());
    e.handle(InputEvent::UpdatePreferences {
        preferences: InputPreferences {
            ai_candidate_ranking_enabled: true,
            ..Default::default()
        },
    });
    assert_eq!(type_text(&mut e, "su3cl3").preedit, "星河");
    assert_eq!(type_text(&mut e, "su3cl3a87").preedit, "星河嗎");
    for distance in [1, 2] {
        assert!(e
            .handle(InputEvent::GetAiBackwardRequest { index: distance })
            .ai_ranking_request
            .is_none());
    }
    e.handle(InputEvent::SetPinnedCandidate {
        reading: "su3cl3".into(),
        text: "你好".into(),
        pinned: true,
    });
    assert_eq!(type_text(&mut e, "su3cl3").preedit, "你好");
}

#[test]
fn setting_the_current_mode_keeps_preedit_and_changing_mode_commits() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "su3cl3").preedit, "你好");
    let unchanged = e.handle(InputEvent::SetInputMode {
        mode: InputMode::Mixed,
    });
    assert!(unchanged.handled && unchanged.commit_text.is_none());
    assert_eq!(unchanged.preedit, "你好");
    let changed = e.handle(InputEvent::SetInputMode {
        mode: InputMode::English,
    });
    assert_eq!(changed.input_mode, InputMode::English);
    assert_eq!(changed.commit_text.as_deref(), Some("你好"));
}

#[test]
fn suggest_user_phrase_reading_resolves_words_phrases_and_compounds() {
    let (mut e, _temp) = engine();
    let suggest = |engine: &mut Engine, text: &str| {
        engine
            .handle(InputEvent::SuggestUserPhraseReading { text: text.into() })
            .suggested_reading
    };

    // 常見詞與破音字詞組
    assert_eq!(suggest(&mut e, "酷音").as_deref(), Some("ㄎㄨˋ ㄧㄣ"));
    assert_eq!(suggest(&mut e, "銀行").as_deref(), Some("ㄧㄣˊ ㄏㄤˊ"));
    // 詞庫未收錄的名稱應採用單字的常用讀音。
    assert_eq!(suggest(&mut e, "綠界").as_deref(), Some("ㄌㄩˋ ㄐㄧㄝˋ"));
    assert_eq!(suggest(&mut e, "綠").as_deref(), Some("ㄌㄩˋ"));
    // 複合新詞（單字 + 詞組，保留「銀行」的破音字讀音）
    assert_eq!(
        suggest(&mut e, "王銀行").as_deref(),
        Some("ㄨㄤˊ ㄧㄣˊ ㄏㄤˊ")
    );
    // 單字
    assert_eq!(suggest(&mut e, "酷").as_deref(), Some("ㄎㄨˋ"));
    // 建議出的讀音必須能直接通過詞庫驗證
    let reading = suggest(&mut e, "台灣輸入法").expect("應能推斷複合詞讀音");
    assert!(e
        .handle(InputEvent::ValidateUserPhrase {
            reading,
            text: "台灣輸入法".into(),
        })
        .error
        .is_none());

    // 非法輸入應回傳 None（不亂填讀音）
    for invalid in [
        "",
        "ABC",
        "酷音A",
        "酷 音",
        "ㄎㄨˋ",
        "一二三四五六七八九十一",
    ] {
        assert!(
            suggest(&mut e, invalid).is_none(),
            "expected None for {invalid}"
        );
    }
}
