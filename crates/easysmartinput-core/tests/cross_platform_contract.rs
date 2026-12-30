//! 跨平台契約測試：驗證 macOS 與 Windows 共用的設定序列化、備份相容性、
//! 中英間距投影、候選導覽狀態機與 AI 標點安全驗證。

mod common;
use common::*;
use easysmartinput_core::*;

#[test]
fn windows_preferences_default_to_shift_tap_and_auto_provider() {
    let prefs = InputPreferences::default();
    assert_eq!(
        prefs.windows_mode_toggle_key,
        WindowsModeToggleKey::ShiftTap
    );
    assert_eq!(prefs.ai_execution_provider, AiExecutionProvider::Auto);
    assert_eq!(
        prefs.windows_shortcuts,
        WindowsShortcutPreferences::default()
    );
}

#[test]
fn windows_shortcuts_validate_modifiers_keys_and_duplicates() {
    let (mut e, _temp) = engine();

    // 合法的 Ctrl+Alt+K 與 Ctrl+Shift+P
    let valid = InputPreferences {
        windows_mode_toggle_key: WindowsModeToggleKey::ShiftTap,
        ai_execution_provider: AiExecutionProvider::Directml,
        windows_shortcuts: WindowsShortcutPreferences {
            open_settings: Some(WindowsShortcutBinding {
                vk: 0x4B, // 'K'
                ctrl: true,
                alt: true,
                shift: false,
            }),
            toggle_punctuation_width: Some(WindowsShortcutBinding {
                vk: 0x50, // 'P'
                ctrl: true,
                alt: false,
                shift: true,
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    let r = e.handle(InputEvent::UpdatePreferences { preferences: valid });
    assert!(r.error.is_none(), "{:?}", r.error);
    let loaded = e.handle(InputEvent::GetPreferences).preferences.unwrap();
    assert_eq!(loaded, valid);

    // 拒絕缺乏 Alt/Shift 的單純 Ctrl+C
    let mut invalid_mod = valid;
    invalid_mod.windows_shortcuts.toggle_snippets = Some(WindowsShortcutBinding {
        vk: 0x43,
        ctrl: true,
        alt: false,
        shift: false,
    });
    assert!(e
        .handle(InputEvent::UpdatePreferences {
            preferences: invalid_mod
        })
        .error
        .is_some());

    // 拒絕重複綁定同一組快捷鍵
    let mut duplicate = valid;
    duplicate.windows_shortcuts.toggle_input_mode = duplicate.windows_shortcuts.open_settings;
    assert!(e
        .handle(InputEvent::UpdatePreferences {
            preferences: duplicate
        })
        .error
        .is_some());
}

#[test]
fn legacy_backup_without_windows_fields_restores_cleanly() {
    let (mut e, temp) = engine();
    let backup_path = temp.path().join("legacy.json");
    // 模擬舊版僅含 macOS 欄位的備份檔
    let legacy = serde_json::json!({
        "format": "EasySmartInputBackup",
        "version": 1,
        "preferences": {
            "punctuation_width": "smart",
            "emoji_enabled": true,
            "snippets_enabled": true,
            "candidate_font_size": 16,
            "candidate_page_size": 8,
            "candidate_orientation": "vertical"
        },
        "english_terms": ["TypeScript"],
        "snippets": [],
        "pinned_candidates": [],
        "choices": []
    });
    std::fs::write(&backup_path, serde_json::to_vec_pretty(&legacy).unwrap()).unwrap();

    let r = e.handle(InputEvent::ImportBackup {
        path: backup_path.to_string_lossy().into_owned(),
    });
    assert!(r.error.is_none(), "{:?}", r.error);
    let prefs = r.preferences.unwrap();
    assert_eq!(prefs.punctuation_width, PunctuationWidth::Smart);
    assert_eq!(
        prefs.windows_mode_toggle_key,
        WindowsModeToggleKey::ShiftTap
    );
    assert_eq!(prefs.ai_execution_provider, AiExecutionProvider::Auto);
}

#[test]
fn cross_platform_display_projection_matches_engine_composition() {
    let (mut e, _temp) = engine();
    let r = type_text(&mut e, "g3m/4API");
    assert_eq!(r.preedit, "使用API");
    let projected = project_display_response(&r, InputMode::Mixed, None, false);
    assert_eq!(projected.preedit, "使用 API");
    assert_eq!(
        projected.selection_utf16.location,
        "使用 API".encode_utf16().count()
    );
    assert_eq!(projected.selection_utf16.length, 0);

    let committed = press(&mut e, Key::Enter);
    let commit_projected = project_display_response(&committed, InputMode::Mixed, None, false);
    assert_eq!(commit_projected.commit_text.as_deref(), Some("使用 API"));
}

#[test]
fn candidate_navigator_integrates_with_real_engine_candidates() {
    let (mut e, _temp) = engine();
    type_text(&mut e, "u4");
    let opened = press(&mut e, Key::Down);
    assert!(opened.candidates_visible);
    let count = opened.candidates.len();
    assert!(count > 8, "測試讀音應有超過一頁候選詞，實際 {count}");

    let mut nav = CandidateNavigator::new();
    let rows = 8;
    let expand = nav
        .route_navigation_key(
            Key::Right,
            false,
            count,
            opened.selected_index.unwrap(),
            rows,
            CandidateOrientation::Vertical,
        )
        .expect("超過一頁應展開四欄");
    let after_expand = e.handle(expand);
    assert!(nav.is_expanded());
    assert_eq!(after_expand.selected_index, Some(0));

    // 在四欄模式下按右鍵移至第二欄第一項（索引 8）
    let next_col = nav
        .route_navigation_key(
            Key::Right,
            false,
            count,
            after_expand.selected_index.unwrap(),
            rows,
            CandidateOrientation::Vertical,
        )
        .unwrap();
    let moved = e.handle(next_col);
    assert_eq!(moved.selected_index, Some(8));

    // 按數字 2 選取目前欄第 2 項（索引 9）
    let action = CandidateNavigator::digit_action(2, count, moved.selected_index.unwrap(), rows);
    assert_eq!(action, CandidateDigitAction::Select(9));
}

#[test]
fn exported_ai_punctuation_validator_rejects_text_mutation() {
    assert!(is_valid_ai_punctuation(
        "小貓在陽台曬太陽",
        "小貓在陽台曬太陽。"
    ));
    assert!(is_valid_ai_punctuation(
        "今天天氣很好我們出去散步",
        "今天天氣很好，我們出去散步。"
    ));
    // 禁止竄改任何原文字元
    assert!(!is_valid_ai_punctuation(
        "小貓在陽台曬太陽",
        "小狗在陽台曬太陽。"
    ));
    // 禁止省略句末標點或加入非法符號
    assert!(!is_valid_ai_punctuation(
        "小貓在陽台曬太陽",
        "小貓在陽台曬太陽"
    ));
}
