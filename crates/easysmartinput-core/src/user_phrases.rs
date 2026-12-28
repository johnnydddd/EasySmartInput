use crate::{engine::is_han, phonetics, EngineError};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::OnceLock,
};

pub(crate) const MAX_PHRASE_LENGTH: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UserPhrase {
    pub reading: String,
    pub text: String,
}

impl UserPhrase {
    pub fn new(reading: &str, text: String) -> Result<Self, EngineError> {
        let length = text.chars().count();
        if !(1..=MAX_PHRASE_LENGTH).contains(&length) || !text.chars().all(is_han) {
            return Err(EngineError("中文詞彙須由 1–10 個漢字組成".into()));
        }
        let reading = phonetics::normalize_zhuyin(reading)
            .ok_or_else(|| EngineError("請輸入合法的注音音節".into()))?;
        let mut syllables = reading.split(' ');
        if syllables.clone().count() != length {
            return Err(EngineError("注音音節數須與詞彙字數一致".into()));
        }
        static VALID_SYLLABLES: OnceLock<HashSet<&'static str>> = OnceLock::new();
        let valid = VALID_SYLLABLES.get_or_init(|| {
            include_str!("../../../resources/dictionaries/zhuyin-syllables.txt")
                .lines()
                .filter(|line| !line.starts_with('#'))
                .collect()
        });
        if !syllables
            .all(|syllable| valid.contains(syllable.trim_end_matches(['ˊ', 'ˇ', 'ˋ', '˙'])))
        {
            return Err(EngineError("請輸入合法的注音音節".into()));
        }
        Ok(Self { reading, text })
    }

    pub(crate) fn validate(&self) -> Result<(), EngineError> {
        if Self::new(&self.reading, self.text.clone())?.reading != self.reading {
            return Err(EngineError("中文詞庫的讀音須為標準注音".into()));
        }
        Ok(())
    }
}

// The saved format stays keyboard-independent. Build the Dachen lookup once
// per dictionary snapshot so candidate generation needs no transcoding.
#[derive(Default, Clone)]
pub(crate) struct UserPhrases {
    pub entries: BTreeSet<UserPhrase>,
    by_keys: HashMap<String, BTreeSet<String>>,
}

impl UserPhrases {
    pub fn insert(&mut self, phrase: UserPhrase) {
        if let Some(keys) = phonetics::zhuyin_to_dachen_keys(&phrase.reading) {
            self.by_keys
                .entry(keys)
                .or_default()
                .insert(phrase.text.clone());
            self.entries.insert(phrase);
        }
    }

    pub fn remove(&mut self, phrase: &UserPhrase) {
        if !self.entries.remove(phrase) {
            return;
        }
        if let Some(keys) = phonetics::zhuyin_to_dachen_keys(&phrase.reading) {
            if let std::collections::hash_map::Entry::Occupied(mut entry) = self.by_keys.entry(keys)
            {
                entry.get_mut().remove(&phrase.text);
                if entry.get().is_empty() {
                    entry.remove();
                }
            }
        }
    }

    pub fn words(&self, keys: &str) -> impl Iterator<Item = &str> {
        self.by_keys
            .get(keys)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }
}
