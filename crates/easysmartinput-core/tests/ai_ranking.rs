mod common;
use common::*;
use easysmartinput_core::*;

fn enable(engine: &mut Engine) {
    let mut preferences = engine
        .handle(InputEvent::GetPreferences)
        .preferences
        .unwrap();
    preferences.ai_candidate_ranking_enabled = true;
    engine.handle(InputEvent::UpdatePreferences { preferences });
}

#[test]
fn ai_uses_right_context_and_never_commits() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    let response = type_text(&mut engine, "ji3y94g4u h4");
    assert!(response.commit_text.is_none());
    let request = engine
        .handle(InputEvent::GetAiRequest)
        .ai_ranking_request
        .unwrap();

    assert!(request.options.len() >= 2);
    assert!(request.right.chars().count() >= 2);
    // Force an actual model-approved replacement, independent of the
    // dictionary's already-correct default ranking for this sentence.
    let choice = 1;
    let chosen = request.options[choice].clone();
    let result = engine.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice,
        probability: 0.95,
        margin: 0.70,
    });
    assert!(result.commit_text.is_none());
    assert!(result.preedit.contains(&chosen));
    let notice = result
        .ai_selection_notice
        .expect("actual AI change should notify");
    assert_eq!(notice.text, chosen);
    assert_eq!(notice.kind, AiSelectionKind::Selected);
    let utf16: Vec<_> = result.preedit.encode_utf16().collect();
    assert_eq!(
        String::from_utf16(
            &utf16[notice.range_utf16.location
                ..notice.range_utf16.location + notice.range_utf16.length]
        )
        .unwrap(),
        chosen
    );
    assert!(engine
        .handle(InputEvent::GetPreferences)
        .ai_selection_notice
        .is_none());
}

#[test]
fn hiding_ai_hint_keeps_ranking_enabled() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    let mut preferences = engine
        .handle(InputEvent::GetPreferences)
        .preferences
        .unwrap();
    preferences.show_ai_hint = false;
    engine.handle(InputEvent::UpdatePreferences { preferences });
    type_text(&mut engine, "ji3y94g4u h4");
    let request = engine
        .handle(InputEvent::GetAiRequest)
        .ai_ranking_request
        .unwrap();
    let response = engine.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice: 0,
        probability: 0.99,
        margin: 0.0,
    });
    let preferences = response.preferences.unwrap();
    assert!(preferences.ai_candidate_ranking_enabled);
    assert!(!preferences.show_ai_hint);
    assert!(response.ai_selection_notice.is_some());
}

#[test]
fn stale_result_is_rejected() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    type_text(&mut engine, "ji3y94g4u h4");
    let request = engine
        .handle(InputEvent::GetAiRequest)
        .ai_ranking_request
        .unwrap();
    let changed = press(&mut engine, Key::Backspace);
    let result = engine.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice: 1,
        probability: 0.99,
        margin: 0.99,
    });
    assert_eq!(result.preedit, changed.preedit);
    assert!(result.ai_selection_notice.is_none());
    assert!(result.commit_text.is_none());
}

#[test]
fn select_then_continue_without_committing() {
    let (mut engine, _temp) = engine();
    let response = type_text(&mut engine, "su3cl3");
    let choice = response
        .candidates
        .iter()
        .position(|candidate| candidate.text == "妳好")
        .unwrap();
    let selected = engine.handle(InputEvent::SelectCandidate { index: choice });
    assert_eq!(selected.preedit, "妳好");
    assert!(selected.commit_text.is_none());
    for c in "su3cl3".chars() {
        let result = engine.handle(InputEvent::Key(KeyStroke::character(c)));
        assert!(result.commit_text.is_none());
        assert!(result.preedit.starts_with("妳好"), "{result:?}");
    }
    assert_eq!(
        press(&mut engine, Key::Enter).commit_text.as_deref(),
        Some("妳好你好")
    );
}

#[test]
fn multiple_manual_choices_and_final_commit_with_ai_enabled() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    let response = type_text(&mut engine, "su3cl3su3cl3");
    let index = response
        .candidates
        .iter()
        .position(|candidate| candidate.text == "你好妳好")
        .unwrap();
    let first = engine.handle(InputEvent::SelectCandidate { index });
    assert_eq!(first.preedit, "你好妳好");
    assert!(first.commit_text.is_none());
    for _ in 0..4 {
        press(&mut engine, Key::Left);
    }
    let options = press(&mut engine, Key::Down);
    let index = options
        .candidates
        .iter()
        .position(|candidate| candidate.text == "妳好妳好")
        .unwrap();
    let second = engine.handle(InputEvent::SelectCandidate { index });
    assert_eq!(second.preedit, "妳好妳好");
    assert!(second.commit_text.is_none());
    assert_eq!(
        press(&mut engine, Key::Enter).commit_text.as_deref(),
        Some("妳好妳好")
    );
    assert!(press(&mut engine, Key::Enter).commit_text.is_none());
}

#[test]
fn original_or_low_confidence_ai_choice_reports_decision_without_changing_text() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    type_text(&mut engine, "ji3y94g4u h4");
    let request = engine
        .handle(InputEvent::GetAiRequest)
        .ai_ranking_request
        .unwrap();
    let original = engine.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice: 0,
        probability: 0.95,
        margin: 0.8,
    });
    assert_eq!(
        original.ai_selection_notice.as_ref().unwrap().kind,
        AiSelectionKind::Confirmed
    );
    let request = engine
        .handle(InputEvent::GetAiRequest)
        .ai_ranking_request
        .unwrap();
    let uncertain = engine.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice: 1,
        probability: 0.6,
        margin: 0.3,
    });
    assert_eq!(
        uncertain.ai_selection_notice.as_ref().unwrap().kind,
        AiSelectionKind::Retained
    );
    assert_eq!(original.preedit, uncertain.preedit);
}

#[test]
fn ai_reviews_different_positions_as_new_context_arrives() {
    use std::collections::HashSet;
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    let syllables = [
        "ji3", "y94", "hk4", "g4", "54", "cjo4", "gj ", "bj4", "y4", "2j/4", "vm03", "y4", "ej/ ",
        "s/6",
    ];
    let mut observed = HashSet::new();
    let mut decisions = 0;
    for syllable in syllables {
        for key in syllable.chars() {
            let result = engine.handle(InputEvent::Key(if key == ' ' {
                KeyStroke::space()
            } else {
                KeyStroke::character(key)
            }));
            assert!(result.commit_text.is_none());
        }
        if let Some(request) = engine.handle(InputEvent::GetAiRequest).ai_ranking_request {
            let response = engine.handle(InputEvent::ApplyAiRanking {
                revision: request.revision,
                choice: 0,
                probability: 0.90,
                margin: 0.0,
            });
            if let Some(notice) = response.ai_selection_notice {
                observed.insert(notice.range_utf16.location);
                decisions += 1;
            }
        }
    }
    assert!(decisions >= 10);
    assert!(
        observed.len() >= 8,
        "only reviewed {:?} positions",
        observed
    );
    assert_eq!(
        press(&mut engine, Key::Enter).commit_text.as_deref(),
        Some("我在測試智慧輸入自動選字功能")
    );
}

#[test]
fn short_trailing_context_does_not_replace_current_word() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    let before = type_text(&mut engine, "su3cl3");
    let request = engine
        .handle(InputEvent::GetAiRequest)
        .ai_ranking_request
        .unwrap();
    assert_eq!(request.right.chars().count(), 1);
    let result = engine.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice: 1,
        probability: 0.99,
        margin: 0.95,
    });
    assert_eq!(result.preedit, before.preedit);
    assert_eq!(
        result.ai_selection_notice.unwrap().kind,
        AiSelectionKind::Retained
    );
}

#[test]
fn final_character_is_reviewed_before_other_ambiguous_positions() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    let before = type_text(&mut engine, "ji3y94hk4g454cjo4gj bj4y42j/4vm03y4ej/ s/6");
    assert_eq!(before.preedit, "我在測試智慧輸入自動選字功能");
    let tail = engine
        .handle(InputEvent::GetAiTailRequest)
        .ai_ranking_request
        .unwrap();
    assert!(tail.right.is_empty());
    assert!(tail.options[0].ends_with('能'));
    let reviewed = engine.handle(InputEvent::ApplyAiRanking {
        revision: tail.revision,
        choice: 0,
        probability: 0.99,
        margin: 0.0,
    });
    let notice = reviewed.ai_selection_notice.unwrap();
    assert_eq!(
        notice.range_utf16.location + notice.range_utf16.length,
        reviewed.preedit.encode_utf16().count()
    );
    assert_eq!(notice.kind, AiSelectionKind::Confirmed);
    assert!(engine
        .handle(InputEvent::GetAiTailRequest)
        .ai_ranking_request
        .is_none());
    if let Some(context) = engine.handle(InputEvent::GetAiRequest).ai_ranking_request {
        assert!(!context.right.is_empty());
    }
    assert_eq!(
        press(&mut engine, Key::Enter).commit_text.as_deref(),
        Some("我在測試智慧輸入自動選字功能")
    );
}

#[test]
fn contextual_review_prioritizes_low_confidence_and_skips_confident_text() {
    for (choice, probability, margin, expect_review) in [
        (0, 0.65, 0.0, true),
        (1, 0.97, 0.95, true),
        (0, 0.99, 0.0, false),
    ] {
        let (mut engine, _temp) = engine();
        enable(&mut engine);
        type_text(&mut engine, "ji3y94");
        let tail = engine
            .handle(InputEvent::GetAiTailRequest)
            .ai_ranking_request
            .unwrap();
        assert_eq!(tail.options[0], "在");
        let before = engine.handle(InputEvent::ApplyAiRanking {
            revision: tail.revision,
            choice,
            probability,
            margin,
        });
        assert_eq!(before.preedit, "我在");
        assert!(engine
            .handle(InputEvent::GetAiTailRequest)
            .ai_ranking_request
            .is_none());

        for key in "hk4g4".chars() {
            engine.handle(InputEvent::Key(KeyStroke::character(key)));
        }
        let latest = engine
            .handle(InputEvent::GetAiTailRequest)
            .ai_ranking_request
            .unwrap();
        assert_eq!(latest.options[0], "測試");
        assert!(latest.right.is_empty());
        engine.handle(InputEvent::ApplyAiRanking {
            revision: latest.revision,
            choice: 0,
            probability: 0.99,
            margin: 0.0,
        });
        let context = engine.handle(InputEvent::GetAiRequest).ai_ranking_request;
        if expect_review {
            let request = context.unwrap();
            assert!(request.options[0].ends_with('在'));
            assert_eq!(request.right, "測試");
            engine.handle(InputEvent::ApplyAiRanking {
                revision: request.revision,
                choice: 0,
                probability: 0.65,
                margin: 0.0,
            });
            for key in "54cjo4".chars() {
                engine.handle(InputEvent::Key(KeyStroke::character(key)));
            }
            let next = engine.handle(InputEvent::GetAiRequest).ai_ranking_request;
            assert!(next.is_none_or(|request| !request.options[0].ends_with('在')));
        } else {
            assert!(context.is_none_or(|request| !request.options[0].ends_with('在')));
        }
    }
}

#[test]
fn ai_excludes_singleton_rare_characters_and_preserves_technical_terms() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    let before = type_text(&mut engine, "scripty xul4ru86");
    assert_eq!(before.preedit, "script資料夾");
    let request = engine
        .handle(InputEvent::GetAiRequest)
        .ai_ranking_request
        .unwrap();
    assert_eq!(request.options[0], "資");
    assert!(!request.options.iter().any(|option| option.contains('秶')));
    let choice = request
        .options
        .iter()
        .position(|option| option == "姿")
        .unwrap();
    let result = engine.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice,
        probability: 0.99,
        margin: 0.95,
    });
    assert_eq!(result.preedit, "script資料夾");
    assert_eq!(
        result.ai_selection_notice.unwrap().kind,
        AiSelectionKind::Retained
    );
}

#[test]
fn read_only_queries_preserve_pending_ranking() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    type_text(&mut engine, "ji3y94g4u h4");
    let request = engine
        .handle(InputEvent::GetAiRequest)
        .ai_ranking_request
        .unwrap();
    for event in [
        InputEvent::GetPreferences,
        InputEvent::GetSettings,
        InputEvent::GetBackup,
        InputEvent::ListEnglishTerms,
    ] {
        engine.handle(event);
    }
    let result = engine.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice: 1,
        probability: 0.95,
        margin: 0.70,
    });
    assert!(result.ai_selection_notice.is_some());
}

#[test]
fn new_context_rechecks_individual_syllables_inside_phrases() {
    let (mut engine, _temp) = engine();
    enable(&mut engine);
    type_text(&mut engine, "gj bj45j/ jo4fm,4bp42k7jp6");
    let earlier = engine
        .handle(InputEvent::GetAiBackwardRequest { index: 4 })
        .ai_ranking_request
        .unwrap();
    assert_eq!(earlier.options[0], "衛");
    engine.handle(InputEvent::ApplyAiRanking {
        revision: earlier.revision,
        choice: 0,
        probability: 0.99,
        margin: 0.0,
    });
    for c in "y4".chars() {
        engine.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    let request = engine
        .handle(InputEvent::GetAiBackwardRequest { index: 5 })
        .ai_ranking_request
        .unwrap();
    assert_eq!(request.left, "輸入中");
    assert_eq!(request.right, "確認的文字");
    let choice = request.options.iter().position(|s| s == "未").unwrap();
    let result = engine.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice,
        probability: 0.96,
        margin: 0.95,
    });
    assert_eq!(result.preedit, "輸入中未確認的文字");
    assert!(result.commit_text.is_none());
    assert_eq!(
        press(&mut engine, Key::Enter).commit_text.as_deref(),
        Some("輸入中未確認的文字")
    );
}

#[test]
fn backward_review_respects_pins_and_local_edits() {
    let (mut e, _temp) = engine();
    enable(&mut e);
    e.handle(InputEvent::SetPinnedCandidate {
        reading: "jo4".into(),
        text: "衛".into(),
        pinned: true,
    });
    type_text(&mut e, "gj bj45j/ jo4fm,4bp42k7jp6y4");
    assert!(e
        .handle(InputEvent::GetAiBackwardRequest { index: 5 })
        .ai_ranking_request
        .is_none());
    type_text(&mut e, "su3cl3");
    press(&mut e, Key::Left);
    press(&mut e, Key::Left);
    let menu = press(&mut e, Key::Down);
    let index = menu
        .candidates
        .iter()
        .position(|c| c.text == "妳好")
        .unwrap();
    e.handle(InputEvent::SelectCandidate { index });
    assert!(e
        .handle(InputEvent::GetAiBackwardRequest { index: 1 })
        .ai_ranking_request
        .is_none());
}

#[test]
fn backward_review_with_learned_homophones_and_long_context() {
    let (mut e, temp) = engine();
    enable(&mut e);
    let store = UserStore::open(&temp.path().join("user.sqlite3")).unwrap();
    for word in ["衛", "未", "未"] {
        store.record_choice("jo4", word).unwrap();
    }
    let before = type_text(&mut e, "gj bj45j/ jo4fm,4bp42k7jp6y4cjo4y42j/4q042j04");
    assert_eq!(before.preedit, "輸入中衛確認的文字會自動判斷");
    let request = e
        .handle(InputEvent::GetAiBackwardRequest { index: 10 })
        .ai_ranking_request
        .unwrap();
    assert_eq!(request.left, "輸入中");
    assert_eq!(request.right, "確認的文字會自動判斷");
    let choice = request.options.iter().position(|s| s == "未").unwrap();
    let corrected = e.handle(InputEvent::ApplyAiRanking {
        revision: request.revision,
        choice,
        probability: 0.99,
        margin: 0.98,
    });
    assert_eq!(corrected.preedit, "輸入中未確認的文字會自動判斷");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some(corrected.preedit.as_str())
    );
}

#[test]
fn ai_does_not_split_intact_dictionary_phrases_like_xiangxi_zixun_ye() {
    let (mut e, _temp) = engine();
    enable(&mut e);
    // 模擬輸入「API 詳細資訊頁」，確保詞庫已組成的「詳細」與「資訊」絕不會被 AI 單字拆毀為「降系資迅」
    let typed = type_text(&mut e, "API vu;6vu4");
    assert_eq!(typed.preedit, "API 詳細");
    // 嘗試對「詳」送出高信心錯誤單字替換「降」：必須遭到字典詞保護擋下
    if let Some(req) = e
        .handle(InputEvent::GetAiBackwardRequest { index: 1 })
        .ai_ranking_request
    {
        if let Some(idx) = req.options.iter().position(|o| o == "降") {
            let applied = e.handle(InputEvent::ApplyAiRanking {
                revision: req.revision,
                choice: idx,
                probability: 0.99,
                margin: 0.98,
            });
            assert_eq!(applied.preedit, "API 詳細");
            assert_eq!(
                applied.ai_selection_notice.unwrap().kind,
                AiSelectionKind::Retained
            );
        }
    }
    // 繼續輸入「資訊頁」並嘗試對「細→系」、「訊→迅」進行高信心錯誤單字替換
    for c in "y vmp4u,4".chars() {
        e.handle(InputEvent::Key(if c == ' ' {
            KeyStroke::space()
        } else {
            KeyStroke::character(c)
        }));
    }
    for (distance, bad_char) in [(3usize, "系"), (1usize, "迅")] {
        if let Some(req) = e
            .handle(InputEvent::GetAiBackwardRequest { index: distance })
            .ai_ranking_request
        {
            if let Some(idx) = req.options.iter().position(|o| o == bad_char) {
                let applied = e.handle(InputEvent::ApplyAiRanking {
                    revision: req.revision,
                    choice: idx,
                    probability: 0.99,
                    margin: 0.98,
                });
                assert_eq!(applied.preedit, "API 詳細資訊頁");
                assert_eq!(
                    applied.ai_selection_notice.unwrap().kind,
                    AiSelectionKind::Retained
                );
            }
        }
    }
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("API 詳細資訊頁")
    );
}
