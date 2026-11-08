use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Modifiers {
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub command: bool,
    #[serde(default)]
    pub control: bool,
    #[serde(default)]
    pub option: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Character,
    Space,
    Enter,
    Backspace,
    Escape,
    Tab,
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyStroke {
    pub key: Key,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub modifiers: Modifiers,
}

impl KeyStroke {
    pub fn character(c: char) -> Self {
        Self {
            key: Key::Character,
            text: c.to_string(),
            modifiers: Modifiers::default(),
        }
    }
    pub fn space() -> Self {
        Self::named(Key::Space)
    }
    pub fn named(key: Key) -> Self {
        Self {
            key,
            text: String::new(),
            modifiers: Modifiers::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EngineError(pub String);
impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for EngineError {}
impl From<std::io::Error> for EngineError {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}
