use crate::EngineError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PunctuationWidth {
    #[default]
    Half,
    Full,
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
    pub snippets_enabled: bool,
}
impl Default for InputPreferences {
    fn default() -> Self {
        Self {
            punctuation_width: PunctuationWidth::Half,
            snippets_enabled: true,
        }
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
