use crate::EngineError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PunctuationWidth {
    #[default]
    Half,
    Full,
    Smart,
}

/// 本機 AI 模型的規模分級設定。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiModelTier {
    /// 標準版（102M 參數，輕量低延遲）
    #[default]
    Standard,
    /// 進階版（325M 參數，強化繁中語境選字與雙任務智慧標點）
    Advanced,
}

impl PunctuationWidth {
    pub(crate) fn convert(self, c: char) -> char {
        if self == Self::Half || !c.is_ascii_punctuation() {
            return c;
        }
        match c {
            '.' => '。',
            '[' => '「',
            ']' => '」',
            '{' => '『',
            '}' => '』',
            '<' => '〈',
            '>' => '〉',
            _ => char::from_u32(c as u32 + 0xfee0).unwrap_or(c),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputPreferences {
    pub punctuation_width: PunctuationWidth,
    pub emoji_enabled: bool,
    pub software_terms: bool,
    pub finance_terms: bool,
    pub medical_terms: bool,
    pub legal_terms: bool,
    pub additional_domains: u64,
    pub snippets_enabled: bool,
    pub ai_candidate_ranking_enabled: bool,
    pub ai_model_tier: AiModelTier,
    pub show_ai_hint: bool,
    pub show_mode_hint: bool,
    pub remember_mode_per_app: bool,
    pub mode_hint_duration_ms: u16,
    pub candidate_font_size: u16,
    pub candidate_page_size: u8,
    pub candidate_orientation: CandidateOrientation,
    pub shortcuts: ShortcutPreferences,
}
impl Default for InputPreferences {
    fn default() -> Self {
        Self {
            punctuation_width: PunctuationWidth::Half,
            emoji_enabled: true,
            software_terms: false,
            finance_terms: false,
            medical_terms: false,
            legal_terms: false,
            additional_domains: 0,
            snippets_enabled: true,
            ai_candidate_ranking_enabled: false,
            ai_model_tier: AiModelTier::Standard,
            show_ai_hint: true,
            show_mode_hint: true,
            remember_mode_per_app: true,
            mode_hint_duration_ms: 1200,
            candidate_font_size: 15,
            candidate_page_size: 8,
            candidate_orientation: CandidateOrientation::Vertical,
            shortcuts: ShortcutPreferences::default(),
        }
    }
}
impl InputPreferences {
    pub(crate) fn domain_mask(self) -> u64 {
        u64::from(self.software_terms)
            | (u64::from(self.finance_terms) << 1)
            | (u64::from(self.medical_terms) << 2)
            | (u64::from(self.legal_terms) << 3)
            | (self.additional_domains << 4)
    }

    pub(crate) fn validate(&self) -> Result<(), EngineError> {
        if self.additional_domains >> 60 != 0 {
            return Err(EngineError("詞庫編號超出範圍".into()));
        }
        if !(500..=3000).contains(&self.mode_hint_duration_ms)
            || !(12..=32).contains(&self.candidate_font_size)
            || !(3..=12).contains(&self.candidate_page_size)
        {
            return Err(EngineError(
                "模式提示時間、候選字大小或每頁數量超出範圍".into(),
            ));
        }
        self.shortcuts.validate()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateOrientation {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShortcutBinding {
    pub key_code: u16,
    pub command: bool,
    pub control: bool,
    pub option: bool,
    pub shift: bool,
}
impl ShortcutBinding {
    pub(crate) fn validate(&self) -> Result<(), EngineError> {
        if !self.option
            || !(self.control || self.command)
            || self.key_code > 50
            || [10, 36, 48, 49].contains(&self.key_code)
        {
            return Err(EngineError(
                "快捷鍵需使用 Option 加 Control 或 Command，搭配英數或符號鍵".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutPreferences {
    pub toggle_input_mode: Option<ShortcutBinding>,
    pub toggle_punctuation_width: Option<ShortcutBinding>,
    pub open_settings: Option<ShortcutBinding>,
    pub toggle_snippets: Option<ShortcutBinding>,
}
impl ShortcutPreferences {
    fn validate(&self) -> Result<(), EngineError> {
        let mut seen = HashSet::new();
        for binding in [
            self.toggle_input_mode,
            self.toggle_punctuation_width,
            self.open_settings,
            self.toggle_snippets,
        ]
        .into_iter()
        .flatten()
        {
            binding.validate()?;
            if !seen.insert(binding) {
                return Err(EngineError("同一組快捷鍵不能指定多個動作".into()));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSnippet {
    pub trigger: String,
    pub expansion: String,
}
impl TextSnippet {
    pub(crate) fn validate(&self) -> Result<(), EngineError> {
        validate_trigger(&self.trigger)?;
        if self.expansion.is_empty()
            || self.expansion.len() > 8192
            || self
                .expansion
                .chars()
                .any(|c| c.is_control() && !['\n', '\r', '\t'].contains(&c))
        {
            return Err(EngineError(
                "片語內容需為 1–8192 bytes 的文字，控制字元僅允許換行與 Tab".into(),
            ));
        }
        Ok(())
    }
}
pub(crate) fn validate_trigger(trigger: &str) -> Result<(), EngineError> {
    if trigger.is_empty()
        || trigger.len() > 64
        || !trigger.as_bytes()[0].is_ascii_alphabetic()
        || !trigger
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err(EngineError(
            "代號需以英文字母開頭，限 1–64 個英數字、底線或連字號，區分大小寫".into(),
        ));
    }
    Ok(())
}
