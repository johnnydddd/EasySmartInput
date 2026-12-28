//! Platform-independent EasySmartInput composition engine.
mod backup;
mod domain_index;
mod engine;
mod model;
pub mod phonetics;
mod recognizer;
mod settings;
mod store;
mod suggestions;
mod traditional;
mod user_phrases;
mod zhuyin;

pub use backup::*;
pub use engine::*;
pub use model::*;
pub use recognizer::*;
pub use settings::*;
pub use store::*;
pub use user_phrases::UserPhrase;
pub use zhuyin::*;
