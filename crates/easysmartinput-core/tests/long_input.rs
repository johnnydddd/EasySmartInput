mod common;
use common::*;
use easysmartinput_core::*;

fn replay_without_early_commit(engine: &mut Engine, keys: &str, expected: &str) {
    for (index, key) in keys.chars().enumerate() {
        let result = engine.handle(InputEvent::Key(if key == ' ' {
            KeyStroke::space()
        } else {
            KeyStroke::character(key)
        }));
        assert!(
            result.commit_text.is_none(),
            "key {}: {result:?}",
            index + 1
        );
        assert!(result.error.is_none(), "key {}: {result:?}", index + 1);
        if key == ' ' {
            assert!(!result.preedit.is_empty());
        }
    }
    assert_eq!(
        press(engine, Key::Enter).commit_text.as_deref(),
        Some(expected)
    );
}

#[test]
fn mixed_acronym_and_digit_key_syllables_stay_chinese() {
    let (mut engine, _temp) = engine();
    replay_without_early_commit(
        &mut engine,
        "ji3y94rup4vu/6ai5p hk4jp6y41u/4rup4vu/6tj/6zj4vu. 5/4",
        "我在進行ai偵測文字並進行重複修正",
    );
    replay_without_early_commit(&mut engine, "UI5p hk4", "UI偵測");
    replay_without_early_commit(&mut engine, "APIv2su3cl3", "APIv2你好");
    replay_without_early_commit(&mut engine, "customIdsu3cl3", "customId你好");
    // A single ambiguous tone key can be part of an identifier.
    replay_without_early_commit(&mut engine, "customIdg4", "customIdg4");
}

#[test]
fn long_compositions_remain_editable_until_explicit_commit() {
    for (keys, expected) in [
        (
            "ji3y94hk4g454cjo4gj bj4y42j/4vm03y4ej/ s/6".repeat(5),
            "我在測試智慧輸入自動選字功能".repeat(5),
        ),
        (
            "g3m/4Pythonru03gl3APIz8 g/ ".repeat(6),
            "使用Python減少API發生".repeat(6),
        ),
        ("ru03gl3errorz8 g/ ".repeat(9), "減少error發生".repeat(9)),
        ("ej/43vu;4".repeat(18), "共3項".repeat(18)),
        ("su3cl3".repeat(23) + "u h4", "你好".repeat(23) + "一次"),
    ] {
        let (mut engine, _temp) = engine();
        replay_without_early_commit(&mut engine, &keys, &expected);
    }
}

#[test]
fn long_composition_keeps_tail_ai_available() {
    let (mut engine, _temp) = engine();
    let mut preferences = engine
        .handle(InputEvent::GetPreferences)
        .preferences
        .unwrap();
    preferences.ai_candidate_ranking_enabled = true;
    engine.handle(InputEvent::UpdatePreferences { preferences });
    let expected = "我在測試智慧輸入自動選字功能".repeat(5);
    let keys = "ji3y94hk4g454cjo4gj bj4y42j/4vm03y4ej/ s/6".repeat(5);
    let result = type_text(&mut engine, &keys);
    assert_eq!(result.preedit, expected);
    let request = engine
        .handle(InputEvent::GetAiTailRequest)
        .ai_ranking_request
        .unwrap();
    assert!(request.options[0].ends_with('能'));
    assert!(request.right.is_empty());
    assert!(request.left.chars().count() <= 48);
}

#[test]
#[ignore = "requires the compiled Metal helper and downloaded CKIP model"]
fn live_metal_mixed_input_preserves_full_text() {
    use serde_json::Value;
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
        time::Instant,
    };

    let mut child = Command::new(std::env::var_os("ESI_AI_HELPER").unwrap())
        .arg(std::env::var_os("ESI_CKIP_MODEL").unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    assert!(line.contains("ckiplab/bert-base-chinese"));
    for (keys, expected) in [
        (
            "ji3y94rup4vu/6ai5p hk4jp6y41u/4rup4vu/6tj/6zj4vu. 5/4".to_owned(),
            "我在進行ai偵測文字並進行重複修正".to_owned(),
        ),
        (
            "g3m/4Pythonru03gl3APIz8 g/ ".repeat(6),
            "使用Python減少API發生".repeat(6),
        ),
        (
            "ji3y94hk4g454cjo4gj bj4y42j/4vm03y4ej/ s/6".to_owned(),
            "我在測試智慧輸入自動選字功能".to_owned(),
        ),
        (
            "g3m/4 Python d9 z8  c.42j0  API".to_owned(),
            "使用 Python 開發 後端 API".to_owned(),
        ),
    ] {
        let (mut engine, _temp) = engine();
        let mut preferences = engine
            .handle(InputEvent::GetPreferences)
            .preferences
            .unwrap();
        preferences.ai_candidate_ranking_enabled = true;
        engine.handle(InputEvent::UpdatePreferences { preferences });
        for key in keys.chars() {
            let result = engine.handle(InputEvent::Key(if key == ' ' {
                KeyStroke::space()
            } else {
                KeyStroke::character(key)
            }));
            assert!(result.commit_text.is_none());
            if !matches!(key, '3' | '4' | '6' | '7' | ' ') {
                continue;
            }
            for event in [InputEvent::GetAiTailRequest, InputEvent::GetAiRequest] {
                if let Some(request) = engine.handle(event).ai_ranking_request {
                    let started = Instant::now();
                    writeln!(input, "{}", serde_json::to_string(&request).unwrap()).unwrap();
                    input.flush().unwrap();
                    line.clear();
                    output.read_line(&mut line).unwrap();
                    let decision: Value = serde_json::from_str(&line).unwrap();
                    if started.elapsed().as_millis() > 100 {
                        continue;
                    }
                    if let Some(choice) = decision["choice"].as_u64() {
                        let result = engine.handle(InputEvent::ApplyAiRanking {
                            revision: request.revision,
                            choice: choice as usize,
                            probability: decision["probability"].as_f64().unwrap(),
                            margin: decision["margin"].as_f64().unwrap(),
                        });
                        assert!(result.commit_text.is_none());
                    }
                }
            }
        }
        let result = press(&mut engine, Key::Enter).commit_text;
        println!("Metal output: {result:?}");
        assert_eq!(result.as_deref(), Some(expected.as_str()));
    }
    drop(input);
    assert!(child.wait().unwrap().success());
}
