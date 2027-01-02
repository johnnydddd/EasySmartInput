mod common;
use common::*;
use easysmartinput_core::*;

#[test]
fn preserves_english_exactly() {
    let (mut e, _temp) = engine();
    for text in [
        "Python",
        "python",
        "API",
        "api",
        "userId",
        "getUserById",
        "main.py",
        "/api/users",
        "v1.2.3",
        "xqcustom",
    ] {
        type_text(&mut e, text);
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(text),
            "{text}"
        );
    }
}

#[test]
fn never_completes_prefix() {
    let (mut e, _temp) = engine();
    let mut raw = String::new();
    for c in "Pyt".chars() {
        raw.push(c);
        let response = e.handle(InputEvent::Key(KeyStroke::character(c)));
        assert_eq!(response.preedit, raw);
        for candidate in response
            .candidates
            .iter()
            .filter(|c| c.kind == CandidateKind::Raw)
        {
            assert_eq!(candidate.text, raw);
        }
        assert!(!response.candidates.iter().any(|c| c.text == "Python"));
    }
}

#[test]
fn replays_developer_sentence() {
    let (mut e, _temp) = engine();
    let mut output = String::new();
    let mut choose = |e: &mut Engine, raw: &str, text: &str| {
        let r = type_text(e, raw);
        let index = r
            .candidates
            .iter()
            .position(|c| c.text == text)
            .expect("real Chinese candidate");
        let r = e.handle(InputEvent::SelectCandidate { index });
        assert!(r.commit_text.is_none());
        output.push_str(press(e, Key::Enter).commit_text.as_deref().unwrap());
    };
    choose(&mut e, "g3m/4", "使用");
    output.push(' ');
    type_text(&mut e, "Python");
    let spaced = press(&mut e, Key::Space);
    assert!(spaced.commit_text.is_none());
    output.push_str(press(&mut e, Key::Enter).commit_text.as_deref().unwrap());
    // Chinese phrases may be confirmed through normal candidate selection.
    for (raw, text) in [("d9 z8 ", "開發"), ("c.42j0 ", "後端")] {
        let r = type_text(&mut e, raw);
        let index = r.candidates.iter().position(|c| c.text == text).unwrap();
        assert!(e
            .handle(InputEvent::SelectCandidate { index })
            .commit_text
            .is_none());
        output.push_str(press(&mut e, Key::Enter).commit_text.as_deref().unwrap());
    }
    output.push(' ');
    type_text(&mut e, "API");
    output.push_str(press(&mut e, Key::Enter).commit_text.as_deref().unwrap());
    assert_eq!(output, "使用 Python 開發後端 API");
}

#[test]
fn phonetic_punctuation_keeps_zhuyin() {
    let (mut e, _temp) = engine();
    for (raw, text) in [("su3", "你"), ("c.4", "後"), ("m/4", "用"), ("2j0 ", "端")] {
        let r = type_text(&mut e, raw);
        assert!(
            r.candidates
                .iter()
                .any(|c| c.kind == CandidateKind::Chinese && c.text == text),
            "{raw}: {r:?}"
        );
    }
}

#[test]
fn chinese_cursor_is_utf16_not_utf8() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "g3m/4");
    assert_eq!(r.preedit, "使用");
    assert_eq!(r.selection_utf16.location, 2);
    assert_eq!(r.selection_utf16.length, 0);
}

#[test]
fn developer_phrases_survive_real_key_replay() {
    let (mut engine, _temp) = engine();
    for (keys, expected) in [
        ("t/6g4d9 z8 ", "程式開發"),
        ("u/4m/4t/6g4", "應用程式"),
        ("y xul41ul3", "資料表"),
        ("20 m06hk4g4", "單元測試"),
        ("gp zp4u045/4", "身分驗證"),
        ("gj; tj/6u045/4", "雙重驗證"),
    ] {
        let result = type_text(&mut engine, keys);
        assert_eq!(result.preedit, expected, "{keys}");
        assert_eq!(
            press(&mut engine, Key::Enter).commit_text.as_deref(),
            Some(expected)
        );
    }
    let result = type_text(&mut engine, "1j4gj3");
    for word in ["部屬", "部署"] {
        assert!(result.candidates.iter().any(|c| c.text == word));
    }
}

#[test]
fn mixed_boundaries_preserve_editing_and_raw_candidate() {
    let (mut e, _temp) = engine();
    let response = type_text(&mut e, "g3m/4Python");
    assert_eq!(response.preedit, "使用Python");
    assert_eq!(response.selection_utf16.location, 8);
    assert!(response
        .candidates
        .iter()
        .any(|c| c.kind == CandidateKind::Raw
            && c.display_text.as_deref() == Some("Python")
            && c.text == "使用Python"));
    assert_eq!(press(&mut e, Key::Backspace).preedit, "使用Pytho");
    let spaced = press(&mut e, Key::Space);
    assert!(spaced.commit_text.is_none());
    assert_eq!(spaced.preedit, "使用Pytho ");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("使用Pytho ")
    );

    assert_eq!(type_text(&mut e, "g3m/4python").preedit, "使用python");
    assert_eq!(type_text(&mut e, "g3m/4APIsu3cl3").preedit, "使用API你好");
    let response = type_text(&mut e, "APIsu3cl3");
    assert_eq!(response.preedit, "API你好");
    let raw = response
        .candidates
        .iter()
        .position(|c| c.kind == CandidateKind::Raw && c.display_text.as_deref() == Some("cl3"))
        .unwrap();
    assert_eq!(
        e.handle(InputEvent::SelectCandidate { index: raw })
            .commit_text
            .as_deref(),
        Some("API你cl3")
    );
    for literal in ["Python3", "APIv3", "userId", "v1.2.3", "main.py"] {
        assert_eq!(type_text(&mut e, literal).preedit, literal);
    }
}

#[test]
fn contextual_deployment_prefers_technical_candidate_without_changing_pins() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "n4zj6fu4");
    let server = r
        .candidates
        .iter()
        .position(|c| c.text == "伺服器")
        .unwrap();
    e.handle(InputEvent::SelectCandidate { index: server });
    press(&mut e, Key::Enter);
    let mut result = EngineResponse::default();
    for c in "1j4gj3".chars() {
        result = e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    assert_eq!(result.preedit, "部署");
    assert!(result.candidates.iter().any(|c| c.text == "部屬"));
    let result = e.handle(InputEvent::SetPinnedCandidate {
        reading: "1j4gj3".into(),
        text: "部屬".into(),
        pinned: true,
    });
    assert_eq!(result.preedit, "部屬");
}

#[test]
fn mixed_boundary_does_not_override_exact_snippet() {
    let (mut e, _temp) = engine();
    e.handle(InputEvent::UpsertSnippet {
        trigger: "APIsu3cl3".into(),
        expansion: "snippet".into(),
    });
    let r = type_text(&mut e, "APIsu3cl3");
    assert_eq!(r.preedit, "APIsu3cl3");
    assert_eq!(
        press(&mut e, Key::Tab).commit_text.as_deref(),
        Some("snippet")
    );
}

#[test]
fn chinese_then_lowercase_english_preserves_visible_prefix() {
    let (mut e, _temp) = engine();
    for suffix in ["english", "endlish"] {
        assert_eq!(type_text(&mut e, "5j/ jp6").preedit, "中文");
        for c in suffix.chars() {
            let r = e.handle(InputEvent::Key(KeyStroke::character(c)));
            assert!(r.preedit.starts_with("中文"), "{suffix}: {r:?}");
            assert!(r.commit_text.is_none());
        }
        let r = press(&mut e, Key::Backspace);
        assert_eq!(r.preedit, format!("中文{}", &suffix[..suffix.len() - 1]));
        let r = e.handle(InputEvent::Key(KeyStroke::character(
            suffix.chars().last().unwrap(),
        )));
        assert_eq!(r.preedit, format!("中文{suffix}"));
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(format!("中文{suffix}").as_str())
        );
    }
}

#[test]
fn lowercase_english_between_chinese_phrases_accepts_first_tone_spaces() {
    let (mut e, _temp) = engine();
    assert_eq!(type_text(&mut e, "ru03gl3error").preedit, "減少error");
    for c in ['z', '8'] {
        let r = e.handle(InputEvent::Key(KeyStroke::character(c)));
        assert!(r.preedit.starts_with("減少error"));
    }
    let r = press(&mut e, Key::Space);
    assert_eq!(r.commit_text, None, "{r:?}");
    assert_eq!(r.preedit, "減少error發");
    for c in ['g', '/'] {
        let r = e.handle(InputEvent::Key(KeyStroke::character(c)));
        assert!(r.preedit.starts_with("減少error發"));
    }
    let r = press(&mut e, Key::Space);
    assert_eq!(r.commit_text, None);
    assert_eq!(r.preedit, "減少error發生");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("減少error發生")
    );
}

#[test]
fn known_english_word_can_continue_with_first_tone_zhuyin() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "errorz8");
    assert!(r.preedit.starts_with("error"));
    let r = press(&mut e, Key::Space);
    assert_eq!(r.preedit, "error發");
    assert!(r.commit_text.is_none());
    let r = press(&mut e, Key::Backspace);
    assert_eq!(r.preedit, "error");
    for key in ['z', '8'] {
        e.handle(InputEvent::Key(KeyStroke::character(key)));
    }
    assert_eq!(press(&mut e, Key::Space).preedit, "error發");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("error發")
    );
    for word in ["Python3", "APIv3", "error.log", "error404"] {
        assert_eq!(type_text(&mut e, word).preedit, word);
        assert_eq!(press(&mut e, Key::Enter).commit_text.as_deref(), Some(word));
    }
}

#[test]
fn multiple_language_boundaries_remain_editable() {
    let (mut e, _temp) = engine();
    for (keys, expected) in [
        ("g3m/4Pythonru03gl3APIz8 g/ ", "使用Python減少API發生"),
        ("g3m/4Pythonz8 g/ APIz8 g/ ", "使用Python發生API發生"),
        ("g3m/4unknownwordz8 g/ ", "使用unknownword發生"),
    ] {
        let r = type_text(&mut e, keys);
        assert_eq!(r.preedit, expected, "{keys}");
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn number_between_chinese_segments_stays_literal() {
    let (mut e, _temp) = engine();
    for (keys, expected) in [
        ("ej/43vu;4", "共3項"),
        ("ej/412vu;4", "共12項"),
        ("ej/412.5vu;4", "共12.5項"),
        ("3vu;4", "3項"),
    ] {
        let r = type_text(&mut e, keys);
        assert_eq!(r.preedit, expected, "{keys}");
        assert!(r.candidates.iter().any(|c| c.text.ends_with("巷")));
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(expected)
        );
    }
    assert_eq!(type_text(&mut e, "ej/43").preedit, "共3");
    assert_eq!(press(&mut e, Key::Backspace).preedit, "共");
    assert_eq!(type_text(&mut e, "su3").preedit, "你");
}

#[test]
fn candidate_labels_are_words_or_characters_and_keep_original_prefix() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "su3cl3su3cl3su3cl3");
    assert_eq!(r.preedit, "你好你好你好");
    let words: Vec<_> = r
        .candidates
        .iter()
        .filter(|c| c.kind == CandidateKind::Chinese)
        .collect();
    assert!(words.iter().all(|c| c
        .display_text
        .as_ref()
        .is_some_and(|label| label.chars().count() <= 2)));
    assert!(words
        .iter()
        .any(|c| c.display_text.as_deref() == Some("妳好")));
    assert!(words.iter().any(|c| c
        .display_text
        .as_ref()
        .is_some_and(|s| s.chars().count() == 1)));
    let index = r
        .candidates
        .iter()
        .position(|c| c.display_text.as_deref() == Some("妳好"))
        .unwrap();
    assert_eq!(
        e.handle(InputEvent::SelectCandidate { index }).preedit,
        "你好你好妳好"
    );
}

#[test]
fn known_english_prefix_accepts_single_key_first_tone() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "scripty xul4ru86");
    assert_eq!(r.preedit, "script資料夾");
    assert!(r.commit_text.is_none());
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("script資料夾")
    );
    type_text(&mut e, "scripts");
    let spaced = press(&mut e, Key::Space);
    assert!(spaced.commit_text.is_none());
    assert_eq!(spaced.preedit, "scripts ");
}

#[test]
fn ordinary_english_words_can_continue_with_single_key_first_tone_chinese() {
    let (mut e, _temp) = engine();
    for word in ["english", "hello", "computer"] {
        let keys = format!("{word}u h4");
        let expected = format!("{word}一次");
        let r = type_text(&mut e, &keys);
        assert_eq!(r.preedit, expected, "{word}");
        assert!(r.commit_text.is_none(), "{word}");
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(expected.as_str())
        );
        let r = type_text(&mut e, &format!("{word}su3cl3"));
        assert_eq!(r.preedit, format!("{word}你好"), "{word}");
        type_text(&mut e, word);
        let spaced = press(&mut e, Key::Space);
        assert!(spaced.commit_text.is_none());
        assert_eq!(spaced.preedit, format!("{word} "));
    }
}

#[test]
fn each_domain_supplies_candidates_and_respects_sentence_boundaries() {
    let (mut e, _temp) = engine();
    let preferences = InputPreferences {
        software_terms: true,
        finance_terms: true,
        medical_terms: true,
        legal_terms: true,
        additional_domains: u64::from(u16::MAX),
        ..Default::default()
    };
    e.handle(InputEvent::UpdatePreferences { preferences });
    for (reading, term) in [
        ("1j4gj3", "部署"),
        ("ej3xu4", "股利"),
        ("1u/4xu4", "病歷"),
        ("fm06xu4", "權利"),
        ("5k6ru.4", "折舊"),
        ("g4t;3fm ek6", "市場區隔"),
        ("1042l3wu3", "半導體"),
        ("1u04u8 fu4", "變壓器"),
        ("qup6dj0 ", "頻寬"),
        ("t3xjp6", "齒輪"),
        ("cjp4su/6wj3", "混凝土"),
        ("rm35p4", "矩陣"),
        ("1ul 5jp3t8 ", "標準差"),
        ("xu;4y3xu4vm,6", "量子力學"),
        ("hjo cj84ru4", "催化劑"),
        ("vu41l ", "細胞"),
        ("g/ wu3dk3m/4xm4", "生體可用率"),
        ("bp45 g wul6", "認知失調"),
        ("dk4t/6gk4ru4", "課程設計"),
        ("vup jp6y4u.6", "新聞自由"),
    ] {
        let result = type_text(&mut e, reading);
        assert!(
            result
                .candidates
                .iter()
                .any(|candidate| candidate.text == term
                    && candidate.display_text.as_deref() == Some(term)),
            "{term}: {}",
            result.preedit
        );
    }
    let result = type_text(&mut e, "ji3y94hk4g454cjo4gj bj4y42j/4vm03y4ej/ s/6");
    assert_eq!(result.preedit, "我在測試智慧輸入自動選字功能");
    assert!(result
        .candidates
        .iter()
        .any(|c| c.display_text.as_deref() == Some("自供能")));
}

#[test]
fn invalid_first_tone_english_followed_by_space_and_chinese_is_not_dropped() {
    let (mut e, _temp) = engine();
    // "ci 是否可以移除"：ci（ㄏㄛ）與 di（ㄎㄛ）、to（ㄔㄟ）都不是合法第一聲注音，
    // 按下空白鍵後必須保留原始英文字與空格，不可被 Chewing 吃掉。
    for (prefix, chinese_keys, chinese_expected) in [
        ("ci", "g4z.3dk3u3u6tj6", "是否可以移除"),
        ("di", "g4z.3", "是否"),
        ("to", "g4z.3", "是否"),
    ] {
        let spaced = type_text(&mut e, &format!("{prefix} "));
        assert!(spaced.commit_text.is_none(), "{prefix}: {spaced:?}");
        assert_eq!(spaced.preedit, format!("{prefix} "), "{prefix}: {spaced:?}");
        let mut r = spaced;
        for c in chinese_keys.chars() {
            r = e.handle(InputEvent::Key(if c == ' ' {
                KeyStroke::space()
            } else {
                KeyStroke::character(c)
            }));
        }
        assert_eq!(
            r.preedit,
            format!("{prefix} {chinese_expected}"),
            "{prefix}: {r:?}"
        );
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(format!("{prefix} {chinese_expected}").as_str()),
            "{prefix}"
        );
    }

    // 句中中文後接未登錄短英文再按空白鍵與中文，同樣不可吃掉短英文或破壞前文。
    let mut r = type_text(&mut e, "5k4ek4di ");
    assert_eq!(r.preedit, "這個di ", "{r:?}");
    for c in "g4z.3".chars() {
        r = e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    assert_eq!(r.preedit, "這個di 是否", "{r:?}");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("這個di 是否")
    );

    // 常見開發縮寫 ci 不加空白直打中文也能正常辨識（如同 ui / api）。
    let r = type_text(&mut e, "cig4z.3");
    assert_eq!(r.preedit, "ci是否", "{r:?}");
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("ci是否")
    );
}

#[test]
fn professional_terms_accept_curated_alternate_readings() {
    let (mut e, _temp) = engine();
    let preferences = InputPreferences {
        software_terms: true,
        finance_terms: true,
        medical_terms: true,
        legal_terms: true,
        additional_domains: u64::from(u16::MAX),
        ..InputPreferences::default()
    };
    e.handle(InputEvent::UpdatePreferences { preferences });
    for (word, readings) in [
        ("角色", ["ㄐㄩㄝˊ ㄙㄜˋ", "ㄐㄧㄠˇ ㄙㄜˋ"]),
        ("酵素", ["ㄐㄧㄠˋ ㄙㄨˋ", "ㄒㄧㄠˋ ㄙㄨˋ"]),
        ("調變", ["ㄊㄧㄠˊ ㄅㄧㄢˋ", "ㄉㄧㄠˋ ㄅㄧㄢˋ"]),
        ("液體", ["ㄧˋ ㄊㄧˇ", "ㄧㄝˋ ㄊㄧˇ"]),
    ] {
        for reading in readings {
            let keys = easysmartinput_core::phonetics::zhuyin_to_dachen_keys(reading).unwrap();
            let result = type_text(&mut e, &keys);
            assert!(
                result
                    .candidates
                    .iter()
                    .any(|candidate| candidate.text == word),
                "{word} {reading}: {:?}",
                result.candidates
            );
        }
    }
}

#[test]
fn rejected_tones_keep_their_keys_and_allow_following_zhuyin() {
    let (mut e, _temp) = engine();
    for (keys, expected) in [
        ("14", "14"),
        ("14su3", "14你"),
        ("su3cl314", "你好14"),
        ("su3cl314A", "你好14A"),
        ("su3cl3a4su3", "你好a4你"),
        ("su3cl3184", "你好爸"),
    ] {
        assert_eq!(type_text(&mut e, keys).preedit, expected, "{keys}");
        assert_eq!(
            press(&mut e, Key::Enter).commit_text.as_deref(),
            Some(expected)
        );
    }
    type_text(&mut e, "su3cl314");
    assert_eq!(press(&mut e, Key::Backspace).preedit, "你好ㄅ");
    for c in "84".chars() {
        e.handle(InputEvent::Key(KeyStroke::character(c)));
    }
    assert_eq!(
        press(&mut e, Key::Enter).commit_text.as_deref(),
        Some("你好爸")
    );
}

#[test]
fn rejected_tone_in_the_middle_preserves_both_sides() {
    let (mut e, _temp) = engine();
    for (first, phonetic, raw) in [('1', "ㄅ", "14"), ('a', "ㄇ", "a4")] {
        type_text(&mut e, "su3cl3");
        press(&mut e, Key::Left);
        let mut input = |c| e.handle(InputEvent::Key(KeyStroke::character(c)));
        assert_eq!(input(first).preedit, format!("你{phonetic}好"));
        let rejected = input('4');
        assert_eq!(rejected.preedit, format!("你{raw}好"));
        assert_eq!(rejected.selection_utf16.location, 3);
        assert!(rejected.commit_text.is_none());
        for c in "su3".chars() {
            input(c);
        }
        assert_eq!(
            press(&mut e, Key::Enter).commit_text,
            Some(format!("你{raw}你好"))
        );
    }
}
