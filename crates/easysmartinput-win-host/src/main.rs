//! EasySmartInput Windows Per-User 常駐宿主進入點。
//!
//! 在 Windows 下採用 `windows` 子系統以靜默背景方式啟動（不顯示主控台黑框）。

#![cfg_attr(windows, windows_subsystem = "windows")]

use easysmartinput_win_host::router::HostActor;
use std::{env, path::PathBuf};

fn parse_args() -> (PathBuf, PathBuf) {
    let mut resources: Option<PathBuf> = None;
    let mut user_data: Option<PathBuf> = None;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--resources" {
            if let Some(val) = args.next() {
                resources = Some(PathBuf::from(val));
            }
        } else if arg == "--user-data" {
            if let Some(val) = args.next() {
                user_data = Some(PathBuf::from(val));
            }
        }
    }

    let default_resources = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("resources")))
        .unwrap_or_else(|| PathBuf::from("resources"));
    let default_user_data = env::var_os("LOCALAPPDATA")
        .map(|local| PathBuf::from(local).join("EasySmartInput"))
        .unwrap_or_else(|| PathBuf::from("EasySmartInput"));

    (
        resources.unwrap_or(default_resources),
        user_data.unwrap_or(default_user_data),
    )
}

fn main() {
    let (resources, user_data) = parse_args();
    let actor = match HostActor::spawn(resources, user_data) {
        Ok(actor) => actor,
        Err(error) => {
            eprintln!("無法初始化 EasySmartInputHost：{error}");
            std::process::exit(1);
        }
    };

    #[cfg(windows)]
    {
        if let Err(error) = easysmartinput_win_host::pipe_server::serve(actor.handle()) {
            eprintln!("EasySmartInputHost Named Pipe 伺服器錯誤：{error}");
            std::process::exit(2);
        }
    }

    #[cfg(not(windows))]
    {
        // 非 Windows 平台僅用於建置與協定測試驗證
        let _ = actor
            .handle()
            .send(easysmartinput_win_host::protocol::HostRequest::Ping);
    }
}
