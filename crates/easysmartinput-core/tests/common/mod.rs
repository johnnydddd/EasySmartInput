#![allow(dead_code)]
use easysmartinput_core::*;
use std::path::PathBuf;

pub fn test_resources() -> &'static std::path::Path {
    use std::{fs, os::unix::fs::symlink, path::Path, sync::OnceLock};
    static RESOURCES: OnceLock<PathBuf> = OnceLock::new();
    RESOURCES.get_or_init(|| {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources");
        let build = Path::new(env!("OUT_DIR"));
        let root = build.join("test-resources");
        let dictionaries = root.join("dictionaries");
        fs::create_dir_all(&dictionaries).unwrap();
        for (src, dst) in [
            (
                source.join("english-terms.txt"),
                root.join("english-terms.txt"),
            ),
            (
                source.join("dictionaries/developer.csv"),
                dictionaries.join("developer.csv"),
            ),
            (
                source.join("dictionaries/generated"),
                dictionaries.join("generated"),
            ),
            (build.join("domains.bin"), dictionaries.join("domains.bin")),
        ] {
            if let Err(error) = symlink(src, dst) {
                assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
            }
        }
        root
    })
}

pub fn engine() -> (Engine, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let engine = Engine::new(EngineConfig {
        resource_dir: test_resources().to_owned(),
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
