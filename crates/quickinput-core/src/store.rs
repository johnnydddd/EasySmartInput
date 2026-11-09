use crate::{
    settings::validate_trigger, EngineError, InputPreferences, PunctuationWidth, TextSnippet,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex, OnceLock, Weak},
    thread::JoinHandle,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub type StoreError = EngineError;
type Registry = Mutex<HashMap<PathBuf, Weak<StoreInner>>>;
static REGISTRY: OnceLock<Registry> = OnceLock::new();

#[derive(Default)]
struct Cache {
    terms: HashMap<String, String>,
    choices: HashMap<(String, String), u64>,
    preferences: InputPreferences,
    snippets: HashMap<String, String>,
}
enum Write {
    Add(String, String),
    Remove(String),
    Choice(String, String, u64),
    Preferences(InputPreferences),
    Snippet(TextSnippet),
    RemoveSnippet(String),
    Flush(mpsc::Sender<Result<(), StoreError>>),
}
struct StoreInner {
    cache: Mutex<Cache>,
    error: Arc<Mutex<Option<String>>>,
    sender: Option<mpsc::Sender<Write>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}
impl Drop for StoreInner {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.get_mut().unwrap().take() {
            let _ = worker.join();
        }
    }
}

#[derive(Clone)]
pub struct UserStore {
    inner: Arc<StoreInner>,
}

fn db_error(e: rusqlite::Error) -> StoreError {
    EngineError(e.to_string())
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
                    .unwrap();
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
            .unwrap();
        registry.retain(|_, store| store.strong_count() > 0);
        if let Some(inner) = registry.get(&key).and_then(Weak::upgrade) {
            return Ok(Self { inner });
        }
        let db = Connection::open(&key).map_err(db_error)?;
        db.busy_timeout(Duration::from_millis(200))
            .map_err(db_error)?;
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS english_terms(term TEXT NOT NULL, normalized TEXT PRIMARY KEY);
            CREATE TABLE IF NOT EXISTS choices(reading TEXT NOT NULL, text TEXT NOT NULL,
            count INTEGER NOT NULL CHECK(count >= 0), last_used INTEGER NOT NULL,
            PRIMARY KEY(reading,text));
            CREATE TABLE IF NOT EXISTS input_preferences(id INTEGER PRIMARY KEY CHECK(id=1),
                punctuation_width TEXT NOT NULL, snippets_enabled INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS snippets(trigger TEXT PRIMARY KEY, expansion TEXT NOT NULL);").map_err(db_error)?;
        let mut cache = Cache::default();
        let preferences = db
            .query_row(
                "SELECT punctuation_width,snippets_enabled FROM input_preferences WHERE id=1",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        if let Some((width, enabled)) = preferences {
            cache.preferences = InputPreferences {
                punctuation_width: match width.as_str() {
                    "half" => PunctuationWidth::Half,
                    "full" => PunctuationWidth::Full,
                    _ => return Err(EngineError("Invalid stored punctuation width".into())),
                },
                snippets_enabled: enabled,
            };
        }
        {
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
                let snippet = row.map_err(db_error)?;
                snippet.validate()?;
                cache.snippets.insert(snippet.trigger, snippet.expansion);
            }
            let mut statement = db
                .prepare("SELECT normalized,term FROM english_terms")
                .map_err(db_error)?;
            for row in statement
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(db_error)?
            {
                let (normalized, term) = row.map_err(db_error)?;
                cache.terms.insert(normalized, term);
            }
            let mut statement = db
                .prepare("SELECT reading,text,count FROM choices")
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
                let (reading, text, count) = row.map_err(db_error)?;
                cache.choices.insert((reading, text), count.max(0) as u64);
            }
        }
        let (tx, rx) = mpsc::channel();
        let error = Arc::new(Mutex::new(None));
        let writer_error = error.clone();
        let worker = std::thread::spawn(move || {
            for command in rx {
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
                    Write::Choice(reading, text, count) => {
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs() as i64;
                        db.execute("INSERT INTO choices(reading,text,count,last_used) VALUES(?1,?2,?3,?4)
                            ON CONFLICT(reading,text) DO UPDATE SET count=excluded.count,last_used=excluded.last_used",
                            params![reading,text,count.min(i64::MAX as u64) as i64,now])
                    }
                    Write::Preferences(preferences) => db.execute(
                        "INSERT INTO input_preferences VALUES(1,?1,?2) ON CONFLICT(id) DO UPDATE SET punctuation_width=excluded.punctuation_width,snippets_enabled=excluded.snippets_enabled",
                        params![if preferences.punctuation_width == PunctuationWidth::Full {"full"} else {"half"},preferences.snippets_enabled]),
                    Write::Snippet(snippet) => db.execute(
                        "INSERT INTO snippets VALUES(?1,?2) ON CONFLICT(trigger) DO UPDATE SET expansion=excluded.expansion",
                        params![snippet.trigger,snippet.expansion]),
                    Write::RemoveSnippet(trigger) => db.execute("DELETE FROM snippets WHERE trigger=?1",[trigger]),
                    Write::Flush(reply) => {
                        let result = writer_error
                            .lock()
                            .unwrap()
                            .clone()
                            .map_or(Ok(()), |e| Err(EngineError(e)));
                        let _ = reply.send(result);
                        continue;
                    }
                };
                if let Err(e) = result {
                    *writer_error.lock().unwrap() =
                        Some(format!("Personal dictionary write failed: {e}"));
                }
            }
        });
        let inner = Arc::new(StoreInner {
            cache: Mutex::new(cache),
            error,
            sender: Some(tx),
            worker: Mutex::new(Some(worker)),
        });
        registry.insert(key, Arc::downgrade(&inner));
        Ok(Self { inner })
    }

    fn memory(error: String) -> Self {
        Self {
            inner: Arc::new(StoreInner {
                cache: Mutex::new(Cache::default()),
                error: Arc::new(Mutex::new(Some(error))),
                sender: None,
                worker: Mutex::new(None),
            }),
        }
    }

    pub fn error(&self) -> Option<String> {
        self.inner.error.lock().unwrap().clone()
    }

    fn enqueue(&self, command: Write) -> Result<(), StoreError> {
        if let Some(sender) = &self.inner.sender {
            sender
                .send(command)
                .map_err(|_| EngineError("Personal dictionary writer stopped".into()))?;
        }
        Ok(())
    }

    fn validate(term: &str) -> Result<(), StoreError> {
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
        self.inner.cache.lock().unwrap().preferences
    }
    pub fn settings_snapshot(&self) -> (InputPreferences, Vec<TextSnippet>) {
        let cache = self.inner.cache.lock().unwrap();
        let mut snippets: Vec<_> = cache
            .snippets
            .iter()
            .map(|(trigger, expansion)| TextSnippet {
                trigger: trigger.clone(),
                expansion: expansion.clone(),
            })
            .collect();
        snippets.sort_by(|a, b| a.trigger.cmp(&b.trigger));
        (cache.preferences, snippets)
    }
    pub fn update_preferences(&self, preferences: InputPreferences) -> Result<(), StoreError> {
        self.inner.cache.lock().unwrap().preferences = preferences;
        self.enqueue(Write::Preferences(preferences))
    }
    pub fn upsert_snippet(&self, snippet: TextSnippet) -> Result<(), StoreError> {
        snippet.validate()?;
        self.inner
            .cache
            .lock()
            .unwrap()
            .snippets
            .insert(snippet.trigger.clone(), snippet.expansion.clone());
        self.enqueue(Write::Snippet(snippet))
    }
    pub fn remove_snippet(&self, trigger: &str) -> Result<(), StoreError> {
        validate_trigger(trigger)?;
        self.inner.cache.lock().unwrap().snippets.remove(trigger);
        self.enqueue(Write::RemoveSnippet(trigger.into()))
    }
    pub fn add_english_term(&self, term: &str) -> Result<(), StoreError> {
        Self::validate(term)?;
        let normalized = term.to_ascii_lowercase();
        self.inner
            .cache
            .lock()
            .unwrap()
            .terms
            .insert(normalized.clone(), term.into());
        self.enqueue(Write::Add(term.into(), normalized))
    }
    pub fn remove_english_term(&self, term: &str) -> Result<(), StoreError> {
        Self::validate(term)?;
        let normalized = term.to_ascii_lowercase();
        self.inner.cache.lock().unwrap().terms.remove(&normalized);
        self.enqueue(Write::Remove(normalized))
    }
    pub fn english_terms(&self) -> Result<Vec<String>, StoreError> {
        let mut terms: Vec<_> = self
            .inner
            .cache
            .lock()
            .unwrap()
            .terms
            .values()
            .cloned()
            .collect();
        terms.sort_by_key(|s| s.to_ascii_lowercase());
        Ok(terms)
    }
    pub fn record_choice(&self, reading: &str, text: &str) -> Result<(), StoreError> {
        let count = {
            let mut cache = self.inner.cache.lock().unwrap();
            let count = cache
                .choices
                .entry((reading.into(), text.into()))
                .or_default();
            *count = count.saturating_add(1);
            *count
        };
        self.enqueue(Write::Choice(reading.into(), text.into(), count))
    }
    pub fn choice_count(&self, reading: &str, text: &str) -> u64 {
        self.inner
            .cache
            .lock()
            .unwrap()
            .choices
            .get(&(reading.into(), text.into()))
            .copied()
            .unwrap_or(0)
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
