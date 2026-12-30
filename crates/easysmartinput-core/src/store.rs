use crate::{
    backup::{validate_choice, MAX_ENTRIES},
    settings::validate_trigger,
    user_phrases::UserPhrases,
    BackupDocument, EngineError, InputPreferences, LearnedChoice, PinnedCandidate,
    PunctuationWidth, TextSnippet, UserPhrase,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex, OnceLock, Weak},
    thread::JoinHandle,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub type StoreError = EngineError;
type Choices = Arc<HashMap<(String, String), u64>>;
type Registry = Mutex<HashMap<PathBuf, Weak<StoreInner>>>;
static REGISTRY: OnceLock<Registry> = OnceLock::new();

#[derive(Default)]
struct Cache {
    terms: Arc<HashMap<String, String>>,
    choices: Arc<HashMap<(String, String), u64>>,
    preferences: InputPreferences,
    snippets: Arc<BTreeMap<String, String>>,
    pins: Arc<BTreeSet<PinnedCandidate>>,
    user_phrases: Arc<UserPhrases>,
}
#[derive(Default)]
pub(crate) struct TokenSettings {
    pub preferences: InputPreferences,
    pub terms: Arc<HashMap<String, String>>,
    pub snippets: Arc<BTreeMap<String, String>>,
    pub user_phrases: Arc<UserPhrases>,
}

enum Write {
    Add(String, String),
    Remove(String),
    Choice(String, String),
    Refresh(mpsc::Sender<Result<Option<Cache>, StoreError>>),
    Preferences(InputPreferences),
    Snippet(TextSnippet),
    RemoveSnippet(String),
    UpsertUserPhrase(UserPhrase),
    ReplaceUserPhrase(UserPhrase, UserPhrase),
    RemoveUserPhrase(UserPhrase),
    Pin(PinnedCandidate, bool, mpsc::Sender<Result<(), StoreError>>),
    Restore(Box<BackupDocument>, mpsc::Sender<Result<(), StoreError>>),
    Flush(mpsc::Sender<Result<(), StoreError>>),
}
struct StoreInner {
    cache: Mutex<Cache>,
    error: Arc<Mutex<Option<String>>>,
    sender: Option<mpsc::Sender<Write>>,
    worker: Option<JoinHandle<()>>,
}
impl Drop for StoreInner {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Clone)]
pub struct UserStore {
    inner: Arc<StoreInner>,
}

// Bad column types or invalid UTF-8 affect one row. Propagate actual SQLite
// errors, including I/O failures, instead of silently loading partial tables.
fn decode_row<T>(row: rusqlite::Result<T>) -> Result<Option<T>, StoreError> {
    match row {
        Ok(value) => Ok(Some(value)),
        Err(
            rusqlite::Error::InvalidColumnType(..)
            | rusqlite::Error::FromSqlConversionFailure(..)
            | rusqlite::Error::IntegralValueOutOfRange(..),
        ) => Ok(None),
        Err(error) => Err(db_error(error)),
    }
}

fn db_error(e: rusqlite::Error) -> StoreError {
    EngineError(e.to_string())
}

fn data_version(db: &Connection) -> Result<i64, StoreError> {
    db.query_row("PRAGMA data_version", [], |r| r.get(0))
        .map_err(db_error)
}

impl UserStore {
    pub(crate) fn open_or_memory(path: &Path) -> Self {
        match Self::open(path) {
            Ok(store) => store,
            Err(error) => {
                let key = fallback_key(path);
                let mut registry = REGISTRY
                    .get_or_init(|| Mutex::new(HashMap::new()))
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                registry.retain(|_, store| store.strong_count() > 0);
                if let Some(inner) = registry.get(&key).and_then(Weak::upgrade) {
                    return Self { inner };
                }
                let store = Self::memory(format!("Personal dictionary unavailable: {error}"));
                registry.insert(key, Arc::downgrade(&store.inner));
                store
            }
        }
    }

    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let parent = path
            .parent()
            .ok_or_else(|| EngineError("Missing database parent".into()))?;
        std::fs::create_dir_all(parent)?;
        let key = std::fs::canonicalize(path).unwrap_or(
            std::fs::canonicalize(parent)?.join(
                path.file_name()
                    .ok_or_else(|| EngineError("Missing database filename".into()))?,
            ),
        );
        let mut registry = REGISTRY
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        registry.retain(|_, store| store.strong_count() > 0);
        if let Some(inner) = registry.get(&key).and_then(Weak::upgrade) {
            return Ok(Self { inner });
        }
        let mut db = Connection::open(&key).map_err(db_error)?;
        db.busy_timeout(Duration::from_millis(200))
            .map_err(db_error)?;
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS english_terms(term TEXT NOT NULL, normalized TEXT PRIMARY KEY);
            CREATE TABLE IF NOT EXISTS choices(reading TEXT NOT NULL, text TEXT NOT NULL,
            count INTEGER NOT NULL CHECK(count >= 0), last_used INTEGER NOT NULL,
            PRIMARY KEY(reading,text));
            CREATE TABLE IF NOT EXISTS input_preferences(id INTEGER PRIMARY KEY CHECK(id=1),
                punctuation_width TEXT NOT NULL, snippets_enabled INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS snippets(trigger TEXT PRIMARY KEY, expansion TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS extended_preferences(id INTEGER PRIMARY KEY CHECK(id=1),json TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS user_phrases(
                reading TEXT NOT NULL, text TEXT NOT NULL, PRIMARY KEY(reading, text));
            CREATE TABLE IF NOT EXISTS pinned_candidates(reading TEXT NOT NULL,text TEXT NOT NULL,PRIMARY KEY(reading,text));").map_err(db_error)?;
        let mut version = data_version(&db)?;
        let cache = {
            let snapshot = db.transaction().map_err(db_error)?;
            let cache = Self::load_cache(&snapshot)?;
            snapshot.commit().map_err(db_error)?;
            cache
        };
        let (tx, rx) = mpsc::channel();
        let error = Arc::new(Mutex::new(None));
        let writer_error = error.clone();
        let worker = std::thread::spawn(move || {
            let mut pending = VecDeque::new();
            loop {
                let command = if pending.is_empty() {
                    rx.recv().ok()
                } else {
                    match rx.recv_timeout(Duration::from_secs(1)) {
                        Ok(command) => Some(command),
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            drain_pending(&mut db, &mut pending, &writer_error);
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => None,
                    }
                };
                let Some(command) = command else {
                    drain_pending(&mut db, &mut pending, &writer_error);
                    break;
                };
                match command {
                    Write::Refresh(reply) => {
                        let result = (|| {
                            let observed = data_version(&db)?;
                            if version == observed {
                                return Ok(None);
                            }
                            drain_pending(&mut db, &mut pending, &writer_error);
                            // Keep optimistic local edits until their writes succeed.
                            if !pending.is_empty() {
                                return Ok(None);
                            }
                            let snapshot = db.transaction().map_err(db_error)?;
                            let cache = Self::load_cache(&snapshot)?;
                            snapshot.commit().map_err(db_error)?;
                            version = observed;
                            Ok(Some(cache))
                        })();
                        let _ = reply.send(result);
                    }
                    Write::Pin(pin, pinned, reply) => {
                        let result = if pinned {
                            db.execute(
                                "INSERT INTO pinned_candidates VALUES(?1,?2) ON CONFLICT(reading,text) DO NOTHING",
                                params![pin.reading, pin.text],
                            )
                        } else {
                            db.execute(
                                "DELETE FROM pinned_candidates WHERE reading=?1 AND text=?2",
                                params![pin.reading, pin.text],
                            )
                        };
                        let _ = reply.send(result.map(|_| ()).map_err(db_error));
                    }
                    Write::Restore(document, reply) => {
                        let result = restore_database(&mut db, &document).map_err(db_error);
                        if result.is_ok() {
                            pending.clear();
                            *writer_error
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                        }
                        let _ = reply.send(result);
                    }
                    Write::Flush(reply) => {
                        drain_pending(&mut db, &mut pending, &writer_error);
                        let result = writer_error
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .clone()
                            .map_or(Ok(()), |e| Err(EngineError(e)));
                        let _ = reply.send(result);
                    }
                    write => {
                        pending.push_back(write);
                        drain_pending(&mut db, &mut pending, &writer_error);
                    }
                }
            }
        });
        let inner = Arc::new(StoreInner {
            cache: Mutex::new(cache),
            error,
            sender: Some(tx),
            worker: Some(worker),
        });
        registry.insert(key, Arc::downgrade(&inner));
        Ok(Self { inner })
    }

    fn load_cache(db: &Connection) -> Result<Cache, StoreError> {
        let mut cache = Cache::default();
        let preferences = db
            .query_row(
                "SELECT punctuation_width,snippets_enabled FROM input_preferences WHERE id=1",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        let has_legacy_preferences = preferences.is_some();
        if let Some((width, enabled)) = preferences {
            cache.preferences = InputPreferences {
                punctuation_width: match width.as_str() {
                    "half" => PunctuationWidth::Half,
                    "full" => PunctuationWidth::Full,
                    _ => return Err(EngineError("Invalid stored punctuation width".into())),
                },
                snippets_enabled: enabled,
                ..InputPreferences::default()
            };
        }
        if let Some(json) = db
            .query_row(
                "SELECT json FROM extended_preferences WHERE id=1",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error)?
        {
            let mut extended: InputPreferences = serde_json::from_str(&json)
                .map_err(|error| EngineError(format!("Invalid stored preferences: {error}")))?;
            if has_legacy_preferences && extended.punctuation_width != PunctuationWidth::Smart {
                extended.punctuation_width = cache.preferences.punctuation_width;
                extended.snippets_enabled = cache.preferences.snippets_enabled;
            }
            extended.validate()?;
            cache.preferences = extended;
        }
        {
            let mut statement = db
                .prepare("SELECT reading,text FROM pinned_candidates")
                .map_err(db_error)?;
            for row in statement
                .query_map([], |row| {
                    Ok(PinnedCandidate {
                        reading: row.get(0)?,
                        text: row.get(1)?,
                    })
                })
                .map_err(db_error)?
            {
                let Some(pin) = decode_row(row)? else {
                    continue;
                };
                if pin.validate().is_err() {
                    continue;
                }
                Arc::make_mut(&mut cache.pins).insert(pin);
            }
            let mut statement = db
                .prepare("SELECT trigger,expansion FROM snippets")
                .map_err(db_error)?;
            for row in statement
                .query_map([], |r| {
                    Ok(TextSnippet {
                        trigger: r.get(0)?,
                        expansion: r.get(1)?,
                    })
                })
                .map_err(db_error)?
            {
                let Some(snippet) = decode_row(row)? else {
                    continue;
                };
                if snippet.validate().is_err() {
                    continue;
                }
                Arc::make_mut(&mut cache.snippets).insert(snippet.trigger, snippet.expansion);
            }
            let mut statement = db
                .prepare("SELECT normalized,term FROM english_terms")
                .map_err(db_error)?;
            for row in statement
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(db_error)?
            {
                let Some((normalized, term)) = decode_row(row)? else {
                    continue;
                };
                if Self::validate(&term).is_err() || normalized != term.to_ascii_lowercase() {
                    continue;
                }
                Arc::make_mut(&mut cache.terms).insert(normalized, term);
            }
            let mut statement = db
                .prepare("SELECT reading,text,count FROM choices ORDER BY count DESC, last_used DESC, reading, text")
                .map_err(db_error)?;
            for row in statement
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                })
                .map_err(db_error)?
            {
                if cache.choices.len() >= MAX_ENTRIES {
                    break;
                }
                let Some((reading, text, count)) = decode_row(row)? else {
                    continue;
                };
                if count < 0 || validate_choice(&reading, &text).is_err() {
                    continue;
                }
                Arc::make_mut(&mut cache.choices).insert((reading, text), count.max(0) as u64);
            }
        }
        {
            let mut statement = db
                .prepare("SELECT reading,text FROM user_phrases ORDER BY reading,text")
                .map_err(db_error)?;
            let rows = statement
                .query_map([], |row| {
                    Ok(UserPhrase {
                        reading: row.get(0)?,
                        text: row.get(1)?,
                    })
                })
                .map_err(db_error)?;
            let phrases = Arc::make_mut(&mut cache.user_phrases);
            for row in rows {
                if phrases.entries.len() >= MAX_ENTRIES {
                    break;
                }
                if let Some(phrase) = decode_row(row)? {
                    if phrase.validate().is_ok() {
                        phrases.insert(phrase);
                    }
                }
            }
        }
        Ok(cache)
    }

    pub(crate) fn refresh_external(&self) -> Result<(), StoreError> {
        if self.inner.sender.is_none() {
            return Ok(());
        }
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (reply, receive) = mpsc::channel();
        self.enqueue(Write::Refresh(reply))?;
        if let Some(replacement) = receive
            .recv()
            .map_err(|_| EngineError("Personal dictionary writer stopped".into()))??
        {
            *cache = replacement;
        }
        Ok(())
    }

    fn memory(error: String) -> Self {
        Self {
            inner: Arc::new(StoreInner {
                cache: Mutex::new(Cache::default()),
                error: Arc::new(Mutex::new(Some(error))),
                sender: None,
                worker: None,
            }),
        }
    }

    pub fn error(&self) -> Option<String> {
        self.inner
            .error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn enqueue(&self, command: Write) -> Result<(), StoreError> {
        if let Some(sender) = &self.inner.sender {
            sender
                .send(command)
                .map_err(|_| EngineError("Personal dictionary writer stopped".into()))?;
        }
        Ok(())
    }

    pub(crate) fn validate(term: &str) -> Result<(), StoreError> {
        if term.is_empty()
            || term.len() > 128
            || !term.as_bytes()[0].is_ascii_alphabetic()
            || !term
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_+.#/-".contains(&b))
        {
            return Err(EngineError(
                "Use 1–128 ASCII characters, starting with a letter, without spaces".into(),
            ));
        }
        Ok(())
    }
    pub fn preferences(&self) -> InputPreferences {
        self.inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .preferences
    }
    pub(crate) fn token_settings(&self) -> TokenSettings {
        let cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        TokenSettings {
            preferences: cache.preferences,
            terms: Arc::clone(&cache.terms),
            snippets: Arc::clone(&cache.snippets),
            user_phrases: cache.user_phrases.clone(),
        }
    }
    pub fn settings_snapshot(&self) -> (InputPreferences, Vec<TextSnippet>) {
        let cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let snippets: Vec<_> = cache
            .snippets
            .iter()
            .map(|(trigger, expansion)| TextSnippet {
                trigger: trigger.clone(),
                expansion: expansion.clone(),
            })
            .collect();
        (cache.preferences, snippets)
    }
    pub fn update_preferences(&self, preferences: InputPreferences) -> Result<(), StoreError> {
        preferences.validate()?;
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.preferences = preferences;
        self.enqueue(Write::Preferences(preferences))
    }
    pub fn upsert_snippet(&self, snippet: TextSnippet) -> Result<(), StoreError> {
        snippet.validate()?;
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::make_mut(&mut cache.snippets)
            .insert(snippet.trigger.clone(), snippet.expansion.clone());
        self.enqueue(Write::Snippet(snippet))
    }
    pub fn remove_snippet(&self, trigger: &str) -> Result<(), StoreError> {
        validate_trigger(trigger)?;
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::make_mut(&mut cache.snippets).remove(trigger);
        self.enqueue(Write::RemoveSnippet(trigger.into()))
    }
    pub fn add_english_term(&self, term: &str) -> Result<(), StoreError> {
        Self::validate(term)?;
        let normalized = term.to_ascii_lowercase();
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::make_mut(&mut cache.terms).insert(normalized.clone(), term.into());
        self.enqueue(Write::Add(term.into(), normalized))
    }
    pub fn remove_english_term(&self, term: &str) -> Result<(), StoreError> {
        Self::validate(term)?;
        let normalized = term.to_ascii_lowercase();
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::make_mut(&mut cache.terms).remove(&normalized);
        self.enqueue(Write::Remove(normalized))
    }
    pub fn english_terms(&self) -> Result<Vec<String>, StoreError> {
        let mut terms: Vec<_> = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .terms
            .values()
            .cloned()
            .collect();
        terms.sort_by_key(|s| s.to_ascii_lowercase());
        Ok(terms)
    }
    pub fn record_choice(&self, reading: &str, text: &str) -> Result<(), StoreError> {
        self.record_with_snapshot(reading, text, None)
    }

    pub(crate) fn record_with_snapshot(
        &self,
        reading: &str,
        text: &str,
        snapshot: Option<&mut Choices>,
    ) -> Result<(), StoreError> {
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Learning is optional. Never reject a commit or store a choice
        // that cannot round-trip through backup validation.
        if validate_choice(reading, text).is_err() {
            return Ok(());
        }
        if cache.choices.len() >= MAX_ENTRIES
            && !cache.choices.contains_key(&(reading.into(), text.into()))
        {
            return Ok(());
        }
        // Keep other sessions' snapshots (and pre-restore snapshots) intact.
        let mut current = snapshot.filter(|old| Arc::ptr_eq(old, &cache.choices));
        if let Some(slot) = current.as_deref_mut() {
            *slot = Arc::default();
        }
        let count = Arc::make_mut(&mut cache.choices)
            .entry((reading.into(), text.into()))
            .or_default();
        *count = count.saturating_add(1).min(i64::MAX as u64);
        if let Some(slot) = current {
            *slot = cache.choices.clone();
        }
        self.enqueue(Write::Choice(reading.into(), text.into()))
    }
    pub fn choice_count(&self, reading: &str, text: &str) -> u64 {
        self.inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .choices
            .get(&(reading.into(), text.into()))
            .copied()
            .unwrap_or(0)
    }
    pub(crate) fn pinned_snapshot(&self) -> Arc<BTreeSet<PinnedCandidate>> {
        self.inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pins
            .clone()
    }
    pub(crate) fn choice_snapshot(&self) -> Arc<HashMap<(String, String), u64>> {
        self.inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .choices
            .clone()
    }
    pub fn pinned_candidates(&self) -> Vec<PinnedCandidate> {
        self.pinned_snapshot().iter().cloned().collect()
    }
    pub fn set_pinned_candidate(
        &self,
        pin: PinnedCandidate,
        pinned: bool,
    ) -> Result<(), StoreError> {
        pin.validate()?;
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.inner.sender.is_none() {
            return Err(EngineError(
                self.error()
                    .unwrap_or_else(|| "Personal dictionary is unavailable".into()),
            ));
        }

        // Unlike automatic learning, a star is an explicit save. Keep the
        // cache unchanged until the database confirms the write.
        let (reply, receive) = mpsc::channel();
        self.enqueue(Write::Pin(pin.clone(), pinned, reply))?;
        receive
            .recv()
            .map_err(|_| EngineError("Personal dictionary writer stopped".into()))??;
        if pinned {
            Arc::make_mut(&mut cache.pins).insert(pin);
        } else {
            Arc::make_mut(&mut cache.pins).remove(&pin);
        }
        Ok(())
    }
    pub fn user_phrases(&self) -> Vec<UserPhrase> {
        self.inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .user_phrases
            .entries
            .iter()
            .cloned()
            .collect()
    }

    pub fn upsert_user_phrase(&self, phrase: UserPhrase) -> Result<(), StoreError> {
        self.save_user_phrase(None, phrase)
    }

    pub fn save_user_phrase(
        &self,
        previous: Option<UserPhrase>,
        phrase: UserPhrase,
    ) -> Result<(), StoreError> {
        let phrase = UserPhrase::new(&phrase.reading, phrase.text)?;
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(previous) = previous {
            let previous = UserPhrase::new(&previous.reading, previous.text)?;
            if !cache.user_phrases.entries.contains(&previous) {
                return Err(EngineError("原詞彙已不存在，請重新載入詞庫".into()));
            }
            if previous == phrase {
                return Ok(());
            }
            if cache.user_phrases.entries.contains(&phrase) {
                return Err(EngineError("這組中文詞彙與讀音已存在".into()));
            }
            self.enqueue(Write::ReplaceUserPhrase(previous.clone(), phrase.clone()))?;
            Arc::make_mut(&mut cache.user_phrases).remove(&previous);
        } else {
            if cache.user_phrases.entries.contains(&phrase) {
                return Ok(());
            }
            if cache.user_phrases.entries.len() >= MAX_ENTRIES {
                return Err(EngineError("個人中文詞庫已達筆數上限".into()));
            }
            self.enqueue(Write::UpsertUserPhrase(phrase.clone()))?;
        }
        Arc::make_mut(&mut cache.user_phrases).insert(phrase);
        Ok(())
    }

    pub fn remove_user_phrase(&self, phrase: UserPhrase) -> Result<(), StoreError> {
        let phrase = UserPhrase::new(&phrase.reading, phrase.text)?;
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.enqueue(Write::RemoveUserPhrase(phrase.clone()))?;
        Arc::make_mut(&mut cache.user_phrases).remove(&phrase);
        Ok(())
    }

    pub fn backup(&self) -> Result<BackupDocument, StoreError> {
        let cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut document = BackupDocument {
            preferences: cache.preferences,
            english_terms: cache.terms.values().cloned().collect(),
            snippets: cache
                .snippets
                .iter()
                .map(|(trigger, expansion)| TextSnippet {
                    trigger: trigger.clone(),
                    expansion: expansion.clone(),
                })
                .collect(),
            pinned_candidates: cache.pins.iter().cloned().collect(),
            user_phrases: cache.user_phrases.entries.iter().cloned().collect(),
            choices: cache
                .choices
                .iter()
                .map(|((reading, text), count)| LearnedChoice {
                    reading: reading.clone(),
                    text: text.clone(),
                    count: *count,
                })
                .collect(),
            ..BackupDocument::default()
        };
        drop(cache);
        document
            .english_terms
            .sort_by_key(|term| term.to_ascii_lowercase());
        document.snippets.sort_by(|a, b| a.trigger.cmp(&b.trigger));
        document.choices.sort();
        document.validate()?;
        Ok(document)
    }
    pub fn restore(&self, document: BackupDocument) -> Result<(), StoreError> {
        document.validate()?;
        let mut phrases = UserPhrases::default();
        for phrase in &document.user_phrases {
            phrases.insert(phrase.clone());
        }
        let replacement = Cache {
            user_phrases: Arc::new(phrases),
            terms: Arc::new(
                document
                    .english_terms
                    .iter()
                    .map(|term| (term.to_ascii_lowercase(), term.clone()))
                    .collect(),
            ),
            choices: Arc::new(
                document
                    .choices
                    .iter()
                    .map(|choice| ((choice.reading.clone(), choice.text.clone()), choice.count))
                    .collect(),
            ),
            preferences: document.preferences,
            snippets: Arc::new(
                document
                    .snippets
                    .iter()
                    .map(|snippet| (snippet.trigger.clone(), snippet.expansion.clone()))
                    .collect(),
            ),
            pins: Arc::new(document.pinned_candidates.iter().cloned().collect()),
        };
        // Normal mutations enqueue under this same lock. No earlier mutation can
        // enter the writer queue after this restore; writer never locks cache.
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.inner.sender.is_some() {
            let (reply, receive) = mpsc::channel();
            self.enqueue(Write::Restore(Box::new(document), reply))?;
            receive
                .recv()
                .map_err(|_| EngineError("Personal dictionary writer stopped".into()))??;
        }
        *cache = replacement;
        Ok(())
    }
    pub fn flush(&self) -> Result<(), StoreError> {
        if self.inner.sender.is_none() {
            return self.error().map_or(Ok(()), |e| Err(EngineError(e)));
        }
        let (tx, rx) = mpsc::channel();
        self.enqueue(Write::Flush(tx))?;
        rx.recv()
            .map_err(|_| EngineError("Personal dictionary writer stopped".into()))?
    }
}

// Keep failed writes in FIFO order. Later successes must not hide an
// unpersisted edit, and a successful restore supersedes the entire queue.
fn drain_pending(
    db: &mut Connection,
    pending: &mut VecDeque<Write>,
    error: &Mutex<Option<String>>,
) {
    while let Some(command) = pending.front() {
        let result = match command {
                    Write::Add(term, normalized) => db.execute(
                        "INSERT INTO english_terms(term,normalized) VALUES(?1,?2)
                        ON CONFLICT(normalized) DO UPDATE SET term=excluded.term",
                        params![term, normalized],
                    ),
                    Write::Remove(normalized) => db.execute(
                        "DELETE FROM english_terms WHERE normalized=?1",
                        [normalized],
                    ),
                    Write::Choice(reading, text) => {
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs() as i64;
                        db.execute("INSERT INTO choices(reading,text,count,last_used) VALUES(?1,?2,1,?3)
                            ON CONFLICT(reading,text) DO UPDATE SET count=min(count,9223372036854775806)+1,last_used=excluded.last_used",
                            params![reading,text,now])
                    }
                    Write::Preferences(preferences) => db.transaction().and_then(|transaction| {
                        save_preferences(&transaction, preferences)?;
                        transaction.commit()?;
                        Ok(0)
                    }),
                    Write::Snippet(snippet) => db.execute(
                        "INSERT INTO snippets VALUES(?1,?2) ON CONFLICT(trigger) DO UPDATE SET expansion=excluded.expansion",
                        params![snippet.trigger,snippet.expansion]),
                    Write::RemoveSnippet(trigger) => db.execute("DELETE FROM snippets WHERE trigger=?1",[trigger]),
            Write::UpsertUserPhrase(phrase) => insert_phrase(db, phrase),
            Write::RemoveUserPhrase(phrase) => delete_phrase(db, phrase),
            Write::ReplaceUserPhrase(previous, phrase) => db.transaction().and_then(|transaction| {
                delete_phrase(&transaction, previous)?;
                insert_phrase(&transaction, phrase)?;
                transaction.commit()?;
                Ok(0)
            }),
            Write::Pin(..) | Write::Restore(..) | Write::Flush(..) | Write::Refresh(..) => unreachable!(),
        };
        if let Err(e) = result {
            *error
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some(format!("Personal dictionary write failed: {e}"));
            return;
        }
        pending.pop_front();
    }
    *error
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

fn save_preferences(db: &Connection, preferences: &InputPreferences) -> rusqlite::Result<()> {
    db.execute("INSERT INTO input_preferences VALUES(1,?1,?2) ON CONFLICT(id) DO UPDATE SET punctuation_width=excluded.punctuation_width,snippets_enabled=excluded.snippets_enabled",
        params![if preferences.punctuation_width == PunctuationWidth::Full {"full"} else {"half"},preferences.snippets_enabled])?;
    db.execute("INSERT INTO extended_preferences VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET json=excluded.json",
        [serde_json::to_string(preferences).expect("Serializable preferences")])?;
    Ok(())
}

fn insert_phrase(db: &Connection, phrase: &UserPhrase) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO user_phrases (reading,text) VALUES(?1,?2) ON CONFLICT DO NOTHING",
        params![phrase.reading, phrase.text],
    )
}

fn delete_phrase(db: &Connection, phrase: &UserPhrase) -> rusqlite::Result<usize> {
    db.execute(
        "DELETE FROM user_phrases WHERE reading=?1 AND text=?2",
        params![phrase.reading, phrase.text],
    )
}

fn restore_database(db: &mut Connection, document: &BackupDocument) -> rusqlite::Result<()> {
    let transaction = db.transaction()?;
    transaction.execute_batch("DELETE FROM english_terms; DELETE FROM snippets; DELETE FROM choices; DELETE FROM pinned_candidates; DELETE FROM user_phrases;")?;
    save_preferences(&transaction, &document.preferences)?;
    for term in &document.english_terms {
        transaction.execute(
            "INSERT INTO english_terms VALUES(?1,?2)",
            params![term, term.to_ascii_lowercase()],
        )?;
    }
    for phrase in &document.user_phrases {
        insert_phrase(&transaction, phrase)?;
    }
    for snippet in &document.snippets {
        transaction.execute(
            "INSERT INTO snippets VALUES(?1,?2)",
            params![snippet.trigger, snippet.expansion],
        )?;
    }
    for pin in &document.pinned_candidates {
        transaction.execute(
            "INSERT INTO pinned_candidates VALUES(?1,?2)",
            params![pin.reading, pin.text],
        )?;
    }
    for choice in &document.choices {
        transaction.execute(
            "INSERT INTO choices VALUES(?1,?2,?3,0)",
            params![choice.reading, choice.text, choice.count as i64],
        )?;
    }
    transaction.commit()
}

fn fallback_key(path: &Path) -> PathBuf {
    if let Ok(key) = std::fs::canonicalize(path) {
        return key;
    }
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
        if let Ok(parent) = std::fs::canonicalize(parent) {
            return parent.join(name);
        }
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut key = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                key.pop();
            }
            _ => key.push(component.as_os_str()),
        }
    }
    key
}
