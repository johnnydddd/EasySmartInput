use crate::{
    engine::is_han, phonetics, user_phrases::MAX_PHRASE_LENGTH, EngineError, Key, KeyStroke,
    UserPhrase,
};
use chewing::{
    conversion::{ChewingEngine, Composition, ConversionEngine, Outcome},
    dictionary::{
        Dictionary, DictionaryInfo, DictionaryUsage, Entries, Layered, LookupStrategy, Phrase,
        TrieBuf, UpdateDictionaryError, UserDictionaryManager,
    },
    editor::{
        AbbrevTable, BasicEditor, Editor, EditorKeyBehavior, LaxUserFreqEstimate, SymbolSelector,
    },
    input::keymap::{map_ascii, QWERTY_MAP},
    zhuyin::Syllable,
};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::SystemTime,
};

#[derive(Debug, Clone, Default)]
pub struct ZhuyinResult {
    pub preedit: String,
    pub candidates: Vec<String>,
    pub candidate_labels: Vec<String>,
    pub syllable_pending: bool,
    pub last_syllable_keys: usize,
}

pub trait ZhuyinBackend {
    fn decode(&mut self, raw: &[KeyStroke]) -> Result<ZhuyinResult, EngineError>;
}

// The built-in dictionary is immutable. Share the existing TrieBuf lookup
// implementation, including its candidate ordering and de-duplication.
#[derive(Debug)]
struct SharedDictionary {
    inner: Arc<TrieBuf>,
    usage: DictionaryUsage,
    // Conversion repeatedly looks up the same syllable ranges as the user
    // appends text. The built-in dictionaries are immutable, including misses.
    exact_lookups: RefCell<HashMap<Vec<Syllable>, Vec<Phrase>>>,
}

impl Dictionary for SharedDictionary {
    fn lookup(&self, syllables: &[Syllable], strategy: LookupStrategy) -> Vec<Phrase> {
        if strategy != LookupStrategy::Standard {
            return self.inner.lookup(syllables, strategy);
        }
        if let Some(result) = self.exact_lookups.borrow().get(syllables) {
            return result.clone();
        }
        let result = self.inner.lookup(syllables, strategy);
        // Bound both entry count and unusually large candidate lists.
        if result.len() <= 256 && syllables.len() <= 15 {
            let mut cache = self.exact_lookups.borrow_mut();
            if cache.len() >= 8192 {
                cache.clear();
            }
            cache.insert(syllables.to_vec(), result.clone());
        }
        result
    }
    fn entries(&self) -> Entries<'_> {
        self.inner.entries()
    }
    fn about(&self) -> DictionaryInfo {
        DictionaryInfo {
            usage: self.usage,
            ..self.inner.about()
        }
    }
    fn path(&self) -> Option<&Path> {
        self.inner.path()
    }
    fn set_usage(&mut self, usage: DictionaryUsage) {
        self.usage = usage;
    }
    fn reopen(&mut self) -> Result<(), UpdateDictionaryError> {
        Ok(())
    }
    fn flush(&mut self) -> Result<(), UpdateDictionaryError> {
        Ok(())
    }
}

struct DictionaryCacheEntry {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
    dictionary: Arc<TrieBuf>,
}

static DICTIONARIES: OnceLock<Mutex<VecDeque<DictionaryCacheEntry>>> = OnceLock::new();

fn built_in_dictionary(path: &Path) -> Result<SharedDictionary, EngineError> {
    let path = path.canonicalize()?;
    let metadata = path.metadata()?;
    let modified = metadata.modified()?;
    let mut cache = DICTIONARIES
        .get_or_init(|| Mutex::new(VecDeque::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dictionary = if let Some(index) = cache.iter().position(|entry| {
        entry.path == path && entry.size == metadata.len() && entry.modified == modified
    }) {
        let entry = cache.remove(index).unwrap();
        let dictionary = Arc::clone(&entry.dictionary);
        cache.push_front(entry);
        dictionary
    } else {
        let mut dictionary = TrieBuf::open(&path)?;
        dictionary.set_usage(DictionaryUsage::BuiltIn);
        let dictionary = Arc::new(dictionary);
        cache.retain(|entry| entry.path != path);
        cache.push_front(DictionaryCacheEntry {
            path,
            size: metadata.len(),
            modified,
            dictionary: Arc::clone(&dictionary),
        });
        cache.truncate(8);
        dictionary
    };
    Ok(SharedDictionary {
        inner: dictionary,
        usage: DictionaryUsage::BuiltIn,
        exact_lookups: RefCell::new(HashMap::new()),
    })
}

// Pending Zhuyin keys only change the syllable buffer. Chewing still asks
// for the conversion of the completed composition on every display call.
#[derive(Debug, Default)]
struct CachedConversion {
    engine: ChewingEngine,
    last: RefCell<Option<(Composition, Vec<Outcome>)>>,
}

impl ConversionEngine for CachedConversion {
    fn convert(&self, dictionary: &dyn Dictionary, composition: &Composition) -> Vec<Outcome> {
        if let Some((previous, outcomes)) = &*self.last.borrow() {
            if previous.symbols() == composition.symbols()
                && previous.gaps() == composition.gaps()
                && previous.selections() == composition.selections()
            {
                return outcomes.clone();
            }
        }
        let outcomes = self.engine.convert(dictionary, composition);
        // This cache belongs to one editor with immutable dictionaries and
        // automatic learning disabled. Personal ranking runs outside Chewing.
        *self.last.borrow_mut() = Some((composition.clone(), outcomes.clone()));
        outcomes
    }
}

pub struct ChewingBackend {
    editor: Editor,
    recent: VecDeque<(String, ZhuyinResult)>,
    replayed: String,
}

impl ChewingBackend {
    pub fn open(resource_dir: &Path, _user_data_dir: &Path) -> Result<Self, EngineError> {
        let dir = resource_dir.join("dictionaries/generated");
        let mut dictionaries: Vec<Box<dyn Dictionary>> = Vec::new();
        for name in ["word.dat", "tsi.dat"] {
            // Load each required dictionary directly: no environment search or mini fallback.
            dictionaries.push(Box::new(built_in_dictionary(&dir.join(name))?));
        }
        dictionaries.push(UserDictionaryManager::in_memory());
        let mut layered = Layered::new(dictionaries);
        let estimate = LaxUserFreqEstimate::max_from(layered.user_dict_mut());
        let abbrev = AbbrevTable::open(dir.join("swkb.dat"))?;
        let symbols = SymbolSelector::open(dir.join("symbols.dat"))
            .map_err(|e| EngineError(e.to_string()))?;
        let mut editor = Editor::new(
            Box::<CachedConversion>::default(),
            layered,
            estimate,
            abbrev,
            symbols,
        );
        editor.set_editor_options(|o| {
            o.disable_auto_learn_phrase = true;
            o.auto_commit_threshold = usize::MAX;
            o.enable_fullwidth_toggle_key = false;
            o.phrase_choice_rearward = true;
            o.sort_candidates_by_frequency = true;
        });
        Ok(Self {
            editor,
            recent: VecDeque::new(),
            replayed: String::new(),
        })
    }

    fn replay(&mut self, keys: &str) -> Result<(), EngineError> {
        let start = if keys.starts_with(&self.replayed) && !self.replayed.is_empty() {
            self.replayed.len()
        } else {
            self.editor.clear();
            0
        };
        // A failed replay or candidate selection must never be reused.
        self.replayed.clear();
        for ascii in keys.bytes().skip(start) {
            if self.editor.process_keyevent(map_ascii(&QWERTY_MAP, ascii))
                == EditorKeyBehavior::Bell
            {
                return Err(EngineError("Invalid phonetic sequence".into()));
            }
        }
        self.replayed.push_str(keys);
        Ok(())
    }

    fn start_selecting(&mut self) -> bool {
        if self.editor.start_selecting().is_ok() {
            true
        } else {
            self.replayed.clear();
            false
        }
    }
}

impl ZhuyinBackend for ChewingBackend {
    fn decode(&mut self, raw: &[KeyStroke]) -> Result<ZhuyinResult, EngineError> {
        let key = raw
            .iter()
            .map(|k| match k.key {
                Key::Space => Ok(' '),
                Key::Character if k.text.len() == 1 && k.text.is_ascii() => {
                    Ok(k.text.as_bytes()[0].to_ascii_lowercase() as char)
                }
                _ => Err(EngineError("Not a phonetic key".into())),
            })
            .collect::<Result<String, _>>()?;
        if let Some(index) = self
            .recent
            .iter()
            .position(|(previous, _)| previous == &key)
        {
            let entry = self.recent.remove(index).unwrap();
            let result = entry.1.clone();
            self.recent.push_front(entry);
            return Ok(result);
        }
        self.replay(&key)?;
        let base = self.editor.display();
        let pending = self.editor.entering_syllable();
        let preedit = format!("{}{}", base, self.editor.syllable_buffer_display());
        let mut candidates = Vec::new();
        let mut candidate_labels = Vec::new();
        if !base.is_empty() && !pending {
            candidates.push(base.clone());
            // Default to the final character if the engine has no candidates.
            let last_char = base.chars().last().unwrap().to_string();
            candidate_labels.push(last_char.clone());
            let cursor = self.editor.cursor();
            if self.start_selecting() {
                let words = self.editor.all_candidates().unwrap_or_default();
                let base_chars: Vec<char> = base.chars().collect();
                if let Some(word) = words.first() {
                    let length = word.chars().count().min(base_chars.len());
                    candidate_labels[0] = base_chars[base_chars.len() - length..].iter().collect();
                }
                // Chewing's rearward selector targets a suffix. Include the
                // word candidates and the final single-character candidates.
                // Construct replacements on the displayed prefix so choosing
                // a suffix cannot unexpectedly resegment preceding text.
                let mut groups = vec![words];
                if self.editor.has_next_selection_point()
                    && self.editor.jump_to_last_selection_point().is_ok()
                {
                    groups.push(self.editor.all_candidates().unwrap_or_default());
                }
                let mut single_char_insert_pos: Option<usize> = None;
                for group in groups {
                    for choice in group.into_iter().take(32) {
                        let length = choice.chars().count();
                        if length == 0 || length > base_chars.len() {
                            continue;
                        }
                        let head: String = base_chars[..base_chars.len() - length].iter().collect();
                        let text = format!("{head}{choice}");
                        // 以 (完整句, 顯示詞／字) 去重，避免多字詞（如「內容」）把同句尾端單字（如「容」）吞掉
                        if !candidates.iter().zip(&candidate_labels).any(
                            |(existing_text, existing_label)| {
                                existing_text == &text && existing_label == &choice
                            },
                        ) {
                            if length == 1 && single_char_insert_pos.is_none() {
                                single_char_insert_pos = Some(candidates.len());
                            }
                            candidates.push(text);
                            candidate_labels.push(choice);
                        }
                    }
                }
                // 若首選為多字詞，確保尾端單字即使未落在前 32 筆單字內，仍可於單字候選區單獨選取
                if candidate_labels[0].chars().count() > 1
                    && !candidates.iter().zip(&candidate_labels).any(
                        |(existing_text, existing_label)| {
                            existing_text == &base && existing_label == &last_char
                        },
                    )
                {
                    let pos = single_char_insert_pos.unwrap_or(candidates.len());
                    candidates.insert(pos, base.clone());
                    candidate_labels.insert(pos, last_char);
                }
                // Candidate inspection is read-only. Restore the editor's
                // original cursor and entering state instead of replaying the
                // entire composition after every completed syllable.
                if self.editor.cancel_selecting().is_err()
                    || !self.editor.is_entering()
                    || self.editor.cursor() != cursor
                {
                    self.replayed.clear();
                }
            }
        }
        let last_syllable_keys = if !pending && key.ends_with(['3', '4', '6', '7', ' ']) {
            let previous_tone = key[..key.len() - 1].rfind(['3', '4', '6', '7', ' ']);
            key.len() - previous_tone.map_or(0, |index| index + 1)
        } else {
            0
        };
        let result = ZhuyinResult {
            preedit,
            candidates,
            candidate_labels,
            syllable_pending: pending,
            last_syllable_keys,
        };
        self.recent.push_front((key, result.clone()));
        self.recent.truncate(16);
        Ok(result)
    }
}

/// 由內建字典反向建立的漢字詞彙 → 標準注音查詢索引。
/// 優先匹配多字詞以正確處理常見破音字，再以單字常用讀音補齊未收錄的專有名詞。
pub(crate) struct ReadingIndex {
    words: HashMap<char, (String, u32)>,
    phrases: HashMap<String, (String, u32)>,
}

impl ReadingIndex {
    pub fn open(resource_dir: &Path) -> Result<Self, EngineError> {
        let dir = resource_dir.join("dictionaries/generated");
        let word_dict = built_in_dictionary(&dir.join("word.dat"))?;
        let phrase_dict = built_in_dictionary(&dir.join("tsi.dat"))?;

        let mut words: HashMap<char, (String, u32)> = HashMap::new();
        for (syllables, phrase) in word_dict.entries() {
            if syllables.len() != 1 {
                continue;
            }
            let text = phrase.as_str();
            let mut chars = text.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else {
                continue;
            };
            if !is_han(ch) {
                continue;
            }
            let Some(reading) = format_syllables(&syllables) else {
                continue;
            };
            let freq = phrase.freq();
            match words.get_mut(&ch) {
                Some((best_reading, best_freq)) if freq > *best_freq => {
                    *best_reading = reading;
                    *best_freq = freq;
                }
                None => {
                    words.insert(ch, (reading, freq));
                }
                _ => {}
            }
        }

        let mut phrases: HashMap<String, (String, u32)> = HashMap::new();
        for (syllables, phrase) in phrase_dict.entries() {
            let text = phrase.as_str();
            let char_count = text.chars().count();
            if !(2..=MAX_PHRASE_LENGTH).contains(&char_count)
                || syllables.len() != char_count
                || !text.chars().all(is_han)
            {
                continue;
            }
            let Some(reading) = format_syllables(&syllables) else {
                continue;
            };
            let freq = phrase.freq();
            match phrases.get_mut(text) {
                Some((best_reading, best_freq)) if freq > *best_freq => {
                    *best_reading = reading;
                    *best_freq = freq;
                }
                None => {
                    phrases.insert(text.to_owned(), (reading, freq));
                }
                _ => {}
            }
        }

        Ok(Self { words, phrases })
    }

    /// 根據漢字詞彙推斷最常用的標準注音讀音。
    /// 若輸入非 1–10 個純漢字或包含查無讀音的字元，回傳 None。
    pub fn suggest_reading(&self, text: &str) -> Option<String> {
        let chars: Vec<char> = text.chars().collect();
        let len = chars.len();
        if !(1..=MAX_PHRASE_LENGTH).contains(&len) || !chars.iter().copied().all(is_han) {
            return None;
        }
        if len == 1 {
            let (reading, _) = self.words.get(&chars[0])?;
            return UserPhrase::new(reading, text.to_owned())
                .ok()
                .map(|phrase| phrase.reading);
        }
        if let Some((reading, _)) = self.phrases.get(text) {
            if let Ok(phrase) = UserPhrase::new(reading, text.to_owned()) {
                return Some(phrase.reading);
            }
        }

        // 動態規劃切分：優先選擇切分段數最少（盡量保留多字詞讀音），同段數時取總詞頻最高。
        let boundaries: Vec<usize> = text
            .char_indices()
            .map(|(idx, _)| idx)
            .chain(std::iter::once(text.len()))
            .collect();
        let mut dp: Vec<Option<(usize, u64, String)>> = vec![None; len + 1];
        dp[0] = Some((0, 0, String::new()));

        for end in 1..=len {
            let mut best: Option<(usize, u64, String)> = None;
            for start in 0..end {
                let Some((prev_segs, prev_freq, ref prev_reading)) = dp[start] else {
                    continue;
                };
                let piece: Option<(&str, u32)> = if end - start == 1 {
                    self.words.get(&chars[start]).map(|(r, f)| (r.as_str(), *f))
                } else {
                    self.phrases
                        .get(&text[boundaries[start]..boundaries[end]])
                        .map(|(r, f)| (r.as_str(), *f))
                };
                let Some((piece_reading, piece_freq)) = piece else {
                    continue;
                };
                let candidate_segs = prev_segs + 1;
                let candidate_freq = prev_freq.saturating_add(u64::from(piece_freq));
                let is_better = match &best {
                    None => true,
                    Some((best_segs, best_freq, _)) => {
                        candidate_segs < *best_segs
                            || (candidate_segs == *best_segs && candidate_freq > *best_freq)
                    }
                };
                if is_better {
                    let combined = if prev_reading.is_empty() {
                        piece_reading.to_owned()
                    } else {
                        format!("{prev_reading} {piece_reading}")
                    };
                    best = Some((candidate_segs, candidate_freq, combined));
                }
            }
            dp[end] = best;
        }

        let (_, _, reading) = dp[len].take()?;
        UserPhrase::new(&reading, text.to_owned())
            .ok()
            .map(|phrase| phrase.reading)
    }
}

fn format_syllables(syllables: &[Syllable]) -> Option<String> {
    let mut raw = String::new();
    for (index, syllable) in syllables.iter().enumerate() {
        if index > 0 {
            raw.push(' ');
        }
        raw.push_str(&syllable.to_string());
    }
    phonetics::normalize_zhuyin(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn built_in_dictionary_is_shared_across_sessions() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/dictionaries/generated/tsi.dat");
        let first = built_in_dictionary(&path).unwrap();
        let second = built_in_dictionary(&path).unwrap();
        assert!(Arc::ptr_eq(&first.inner, &second.inner));
    }
}
