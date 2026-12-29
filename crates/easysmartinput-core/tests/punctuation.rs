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
    press(&mut e, Key::Down);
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

#[test]
fn smart_rules_handle_where_questions_and_hyphenated_identifiers() {
    let (mut e, _temp) = engine();
    e.handle(InputEvent::UpdatePreferences {
        preferences: InputPreferences {
            punctuation_width: PunctuationWidth::Smart,
            ..Default::default()
        },
    });
    // 「檔案在哪裡」應由規則直接補上問號
    let where_q = type_text(&mut e, "2;304y94s83xu3");
    assert_eq!(where_q.preedit, "檔案在哪裡");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("檔案在哪裡？")
    );
}

#[test]
fn ai_punctuation_precaches_and_validates_without_modifying_characters() {
    let (mut e, _temp) = engine();
    e.handle(InputEvent::UpdatePreferences {
        preferences: InputPreferences {
            punctuation_width: PunctuationWidth::Smart,
            ai_candidate_ranking_enabled: true,
            ai_model_tier: AiModelTier::Advanced,
            ..Default::default()
        },
    });

    // 靜態規則已涵蓋的句子不需發出 AI 標點請求
    type_text(&mut e, "su3cl3a87");
    assert!(e
        .handle(InputEvent::GetAiPunctuationRequest)
        .ai_punctuation_request
        .is_none());
    let rule_commit = press(&mut e, Key::Enter);
    assert_eq!(rule_commit.commit_text.as_deref(), Some("你好嗎？"));
    assert!(rule_commit.ai_punctuation_request.is_none());

    // 靜態規則未涵蓋的自然語句（「今天天氣真好」）：可預先快取 AI 標點，且竄改字元會被拒絕
    let natural = type_text(&mut e, "rup wu0 wu0 fu45p cl3");
    assert_eq!(natural.preedit, "今天天氣真好");
    let req = e
        .handle(InputEvent::GetAiPunctuationRequest)
        .ai_punctuation_request
        .expect("should emit AI punctuation request for unhandled complete sentence");
    assert_eq!(req.text, "今天天氣真好");

    // 拒絕竄改原文任何字元的推論結果
    e.handle(InputEvent::ApplyAiPunctuation {
        revision: req.revision,
        punctuated: "今天心情真好。".into(),
    });
    assert!(e
        .handle(InputEvent::GetAiPunctuationRequest)
        .ai_punctuation_request
        .is_some());

    // 接受合法標點，組字期間 preedit 不提前顯示句號，按 Enter 才直接套用快取
    let req = e
        .handle(InputEvent::GetAiPunctuationRequest)
        .ai_punctuation_request
        .unwrap();
    let applied = e.handle(InputEvent::ApplyAiPunctuation {
        revision: req.revision,
        punctuated: "今天天氣真好！".into(),
    });
    assert_eq!(applied.preedit, "今天天氣真好");
    assert!(e
        .handle(InputEvent::GetAiPunctuationRequest)
        .ai_punctuation_request
        .is_none());
    let committed = press(&mut e, Key::Enter);
    assert_eq!(committed.commit_text.as_deref(), Some("今天天氣真好！"));
    assert!(committed.ai_punctuation_request.is_none());

    // 尚未快取就立刻按 Enter 時，回傳原文並附上 ai_punctuation_request 供已暖機 worker 同步補齊
    type_text(&mut e, "rup wu0 wu0 fu45p cl3");
    let fast_enter = press(&mut e, Key::Enter);
    assert_eq!(fast_enter.commit_text.as_deref(), Some("今天天氣真好"));
    assert_eq!(
        fast_enter
            .ai_punctuation_request
            .as_ref()
            .map(|r| r.text.as_str()),
        Some("今天天氣真好")
    );

    // Shift+Enter 必須保留逃生門，不套用快取也不發出 AI 標點請求
    type_text(&mut e, "rup wu0 wu0 fu45p cl3");
    let req = e
        .handle(InputEvent::GetAiPunctuationRequest)
        .ai_punctuation_request
        .unwrap();
    e.handle(InputEvent::ApplyAiPunctuation {
        revision: req.revision,
        punctuated: "今天天氣真好。".into(),
    });
    let mut shift_enter = KeyStroke::named(Key::Enter);
    shift_enter.modifiers.shift = true;
    let raw_commit = e.handle(InputEvent::Key(shift_enter));
    assert_eq!(raw_commit.commit_text.as_deref(), Some("今天天氣真好"));
    assert!(raw_commit.ai_punctuation_request.is_none());
}
