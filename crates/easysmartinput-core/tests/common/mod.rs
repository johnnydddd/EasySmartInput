#![allow(dead_code)]
use easysmartinput_core::*;
use std::path::PathBuf;

pub fn engine() -> (Engine, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let engine = Engine::new(EngineConfig {
        resource_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
        user_data_dir: temp.path().to_owned(),
    })
    .unwrap();
    (engine, temp)
}
pub fn press(engine: &mut Engine, key: Key) -> EngineResponse {
    engine.handle(InputEvent::Key(KeyStroke::named(key)))
}
pub fn type_text(engine: &mut Engine, text: &str) -> EngineResponse {
    let mut result = engine.handle(InputEvent::Reset);
    for c in text.chars() {
        result = engine.handle(InputEvent::Key(if c == ' ' {
            KeyStroke::space()
        } else {
            KeyStroke::character(c)
        }));
    }
    result
}
