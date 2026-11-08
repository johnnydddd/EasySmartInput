use crate::{EngineError, Key, KeyStroke};
use chewing::{
    conversion::ChewingEngine,
    dictionary::{Dictionary, DictionaryUsage, Layered, TrieBuf, UserDictionaryManager},
    editor::{
        AbbrevTable, BasicEditor, Editor, EditorKeyBehavior, LaxUserFreqEstimate, SymbolSelector,
    },
    input::keymap::{map_ascii, QWERTY_MAP},
};
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct ZhuyinResult {
    pub preedit: String,
    pub candidates: Vec<String>,
    pub syllable_pending: bool,
}

pub trait ZhuyinBackend {
    fn decode(&mut self, raw: &[KeyStroke]) -> Result<ZhuyinResult, EngineError>;
}

pub struct ChewingBackend {
    editor: Editor,
}

impl ChewingBackend {
    pub fn open(resource_dir: &Path, _user_data_dir: &Path) -> Result<Self, EngineError> {
        let dir = resource_dir.join("dictionaries/generated");
        let mut dictionaries: Vec<Box<dyn Dictionary>> = Vec::new();
        for name in ["word.dat", "tsi.dat"] {
            // Load each required dictionary directly: no environment search or mini fallback.
            let mut dict = TrieBuf::open(dir.join(name))?;
            dict.set_usage(DictionaryUsage::BuiltIn);
            dictionaries.push(Box::new(dict));
        }
        dictionaries.push(UserDictionaryManager::in_memory());
        let mut layered = Layered::new(dictionaries);
        let estimate = LaxUserFreqEstimate::max_from(layered.user_dict_mut());
        let abbrev = AbbrevTable::open(dir.join("swkb.dat"))?;
        let symbols = SymbolSelector::open(dir.join("symbols.dat"))
            .map_err(|e| EngineError(e.to_string()))?;
        let mut editor = Editor::new(
            Box::new(ChewingEngine::new()),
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
        Ok(Self { editor })
    }

    fn replay(&mut self, raw: &[KeyStroke]) -> Result<(), EngineError> {
        self.editor.clear();
        for key in raw {
            let ascii = match key.key {
                Key::Space => b' ',
                Key::Character if key.text.len() == 1 && key.text.is_ascii() => {
                    key.text.as_bytes()[0].to_ascii_lowercase()
                }
                _ => return Err(EngineError("Not a phonetic key".into())),
            };
            if self.editor.process_keyevent(map_ascii(&QWERTY_MAP, ascii))
                == EditorKeyBehavior::Bell
            {
                return Err(EngineError("Invalid phonetic sequence".into()));
            }
        }
        Ok(())
    }
}

impl ZhuyinBackend for ChewingBackend {
    fn decode(&mut self, raw: &[KeyStroke]) -> Result<ZhuyinResult, EngineError> {
        self.replay(raw)?;
        let base = self.editor.display();
        let pending = self.editor.entering_syllable();
        let preedit = format!("{}{}", base, self.editor.syllable_buffer_display());
        let mut candidates = Vec::new();
        if !base.is_empty() && !pending {
            candidates.push(base);
            if self.editor.start_selecting().is_ok() {
                let count = self.editor.all_candidates().map_or(0, |c| c.len()).min(32);
                for index in 0..count {
                    self.replay(raw)?;
                    if self.editor.start_selecting().is_ok() && self.editor.select(index).is_ok() {
                        let text = self.editor.display();
                        if !text.is_empty() && !candidates.contains(&text) {
                            candidates.push(text);
                        }
                    }
                }
            }
        }
        Ok(ZhuyinResult {
            preedit,
            candidates,
            syllable_pending: pending,
        })
    }
}
