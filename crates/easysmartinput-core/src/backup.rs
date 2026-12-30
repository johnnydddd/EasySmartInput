use crate::{EngineError, InputPreferences, TextSnippet, UserPhrase, UserStore};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, io::Read, path::Path};

pub(crate) const MAX_ENTRIES: usize = 100_000;
pub const MAX_BACKUP_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PinnedCandidate {
    pub reading: String,
    pub text: String,
}
impl PinnedCandidate {
    pub(crate) fn validate(&self) -> Result<(), EngineError> {
        // Candidate windows can pin a full paragraph. Keep the pin limit
        // independent of the short readings recorded by automatic learning.
        validate_reading_text(&self.reading, &self.text, 4096)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LearnedChoice {
    pub reading: String,
    pub text: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupDocument {
    pub format: String,
    pub version: u32,
    pub preferences: InputPreferences,
    pub english_terms: Vec<String>,
    pub snippets: Vec<TextSnippet>,
    pub pinned_candidates: Vec<PinnedCandidate>,
    pub choices: Vec<LearnedChoice>,
    #[serde(default)]
    pub user_phrases: Vec<UserPhrase>,
}
impl Default for BackupDocument {
    fn default() -> Self {
        Self {
            format: "EasySmartInputBackup".into(),
            version: 1,
            preferences: InputPreferences::default(),
            english_terms: vec![],
            snippets: vec![],
            pinned_candidates: vec![],
            choices: vec![],
            user_phrases: vec![],
        }
    }
}
impl BackupDocument {
    pub(crate) fn validate(&self) -> Result<(), EngineError> {
        if self.format != "EasySmartInputBackup" || self.version != 1 {
            return Err(EngineError("不支援的備份格式或版本".into()));
        }
        if [
            self.english_terms.len(),
            self.snippets.len(),
            self.pinned_candidates.len(),
            self.choices.len(),
            self.user_phrases.len(),
        ]
        .into_iter()
        .any(|count| count > MAX_ENTRIES)
        {
            return Err(EngineError("備份資料筆數超出上限".into()));
        }
        self.preferences.validate()?;
        let mut terms = HashSet::new();
        for term in &self.english_terms {
            UserStore::validate(term)?;
            if !terms.insert(term.to_ascii_lowercase()) {
                return duplicate();
            }
        }
        let mut triggers = HashSet::new();
        for snippet in &self.snippets {
            snippet.validate()?;
            if !triggers.insert(&snippet.trigger) {
                return duplicate();
            }
        }
        let mut pins = HashSet::new();
        for pin in &self.pinned_candidates {
            pin.validate()?;
            if !pins.insert(pin) {
                return duplicate();
            }
        }
        let mut phrases = HashSet::new();
        for phrase in &self.user_phrases {
            phrase.validate()?;
            if !phrases.insert(phrase) {
                return duplicate();
            }
        }
        let mut choices = HashSet::new();
        for choice in &self.choices {
            validate_choice(&choice.reading, &choice.text)?;
            if choice.count > i64::MAX as u64 {
                return Err(EngineError("選字頻率超出上限".into()));
            }
            if !choices.insert((&choice.reading, &choice.text)) {
                return duplicate();
            }
        }
        Ok(())
    }
    pub(crate) fn write_new(&self, path: &Path) -> Result<(), EngineError> {
        use std::io::Write;
        if !path.is_absolute() {
            return Err(EngineError("備份路徑必須是絕對路徑".into()));
        }
        self.validate()?;
        let bytes =
            serde_json::to_vec_pretty(self).map_err(|error| EngineError(error.to_string()))?;
        if bytes.len() > MAX_BACKUP_BYTES {
            return Err(EngineError("備份檔案不可超過 16 MiB".into()));
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(path)?;
        if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(path);
            return Err(error.into());
        }
        Ok(())
    }

    pub(crate) fn read(path: &Path) -> Result<Self, EngineError> {
        if !path.is_absolute() {
            return Err(EngineError("備份路徑必須是絕對路徑".into()));
        }
        if !std::fs::metadata(path)?.is_file() {
            return Err(EngineError("請選擇一般 JSON 備份檔案".into()));
        }
        let mut data = Vec::new();
        std::fs::File::open(path)?
            .take(MAX_BACKUP_BYTES as u64 + 1)
            .read_to_end(&mut data)?;
        if data.len() > MAX_BACKUP_BYTES {
            return Err(EngineError("備份檔案不可超過 16 MiB".into()));
        }
        let document: Self = serde_json::from_slice(&data)
            .map_err(|error| EngineError(format!("無法讀取備份：{error}")))?;
        document.validate()?;
        Ok(document)
    }
}

fn duplicate<T>() -> Result<T, EngineError> {
    Err(EngineError("備份包含重複的詞彙、片語或讀音資料".into()))
}

pub(crate) fn validate_choice(reading: &str, text: &str) -> Result<(), EngineError> {
    validate_reading_text(reading, text, 256)
}

fn validate_reading_text(
    reading: &str,
    text: &str,
    max_reading_bytes: usize,
) -> Result<(), EngineError> {
    if reading.is_empty()
        || reading.len() > max_reading_bytes
        || !reading
            .bytes()
            .all(|byte| byte.is_ascii_graphic() || byte == b' ')
        || text.is_empty()
        || text.len() > 4096
        || text.chars().any(char::is_control)
    {
        return Err(EngineError("候選詞讀音或文字不符合格式".into()));
    }
    Ok(())
}
