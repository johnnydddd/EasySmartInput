//! EasySmartInput Windows Per-User 常駐宿主程式庫。
//!
//! 將輸入引擎會話、詞庫共享、SQLite 個人化資料、中英間距投影、
//! 候選四欄導覽與應用程式模式記憶集中於單一 Per-User 宿主行程，
//! 透過受權限保護的本機 Named Pipe 服務所有 x64 / x86 / AppContainer 宿主程式。

pub mod framing;
#[cfg(windows)]
pub mod pipe_server;
pub mod protocol;
pub mod router;
