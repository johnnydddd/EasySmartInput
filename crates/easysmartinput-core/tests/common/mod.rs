#![allow(dead_code)]
use easysmartinput_core::*;
use std::path::PathBuf;

#[cfg(unix)]
fn link_resource(src: PathBuf, dst: PathBuf) {
    if let Err(error) = std::os::unix::fs::symlink(src, dst) {
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    }
}

#[cfg(windows)]
fn link_resource(src: PathBuf, dst: PathBuf) {
    std::fs::copy(src, dst).unwrap();
}

pub fn test_resources() -> &'static std::path::Path {
    use std::{fs, path::Path, sync::OnceLock};
    static RESOURCES: OnceLock<PathBuf> = OnceLock::new();
    RESOURCES.get_or_init(|| {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources");
        let build = Path::new(env!("OUT_DIR"));
        #[cfg(unix)]
        let root = build.join("test-resources");
        #[cfg(windows)]
        let root = build
            .join("test-resources")
            .join(std::env::current_exe().unwrap().file_stem().unwrap());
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
            if cfg!(windows) && src.is_dir() {
                fs::create_dir_all(&dst).unwrap();
                for entry in fs::read_dir(src).unwrap() {
                    let entry = entry.unwrap();
                    if entry.file_type().unwrap().is_file() {
                        link_resource(entry.path(), dst.join(entry.file_name()));
                    }
                }
            } else {
                link_resource(src, dst);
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
