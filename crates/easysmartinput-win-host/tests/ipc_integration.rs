//! 跨平台 IPC 封包與並發會話整合測試。

use easysmartinput_core::{InputEvent, InputMode, Key, KeyStroke};
use easysmartinput_win_host::{
    framing::{read_frame, write_frame},
    protocol::{CandidateCommand, HostRequest, HostResponse, PROTOCOL_VERSION},
    router::{HostActor, HostHandle, SessionRouter},
};
use std::{path::Path, thread};

#[cfg(unix)]
#[test]
fn concurrent_ipc_streams_share_store_and_isolate_sessions() {
    use std::os::unix::net::UnixStream;

    let temp = tempfile::tempdir().unwrap();
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources");
    let actor = HostActor::spawn(resources, temp.path().to_owned()).unwrap();
    let host = actor.handle();

    let spawn_client = |host: HostHandle, app: &'static str, keys: &'static str| {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        let server_thread = thread::spawn(move || {
            while let Ok(Some(req)) = read_frame::<_, HostRequest>(&mut server) {
                let resp = host.send(req);
                write_frame(&mut server, &resp).unwrap();
            }
        });

        thread::spawn(move || {
            write_frame(&mut client, &HostRequest::Ping).unwrap();
            let HostResponse::Pong {
                protocol_version, ..
            } = read_frame(&mut client).unwrap().unwrap()
            else {
                panic!("預期 Pong");
            };
            assert_eq!(protocol_version, PROTOCOL_VERSION);

            write_frame(
                &mut client,
                &HostRequest::OpenSession {
                    app_id: Some(app.into()),
                },
            )
            .unwrap();
            let HostResponse::SessionOpened {
                session_id,
                input_mode,
                ..
            } = read_frame(&mut client).unwrap().unwrap()
            else {
                panic!("預期 SessionOpened");
            };
            assert_eq!(input_mode, InputMode::Mixed);

            for ch in keys.chars() {
                write_frame(
                    &mut client,
                    &HostRequest::HandleEvent {
                        session_id,
                        event: InputEvent::Key(KeyStroke::character(ch)),
                        compact: true,
                    },
                )
                .unwrap();
                let _resp: HostResponse = read_frame(&mut client).unwrap().unwrap();
            }

            write_frame(
                &mut client,
                &HostRequest::HandleEvent {
                    session_id,
                    event: InputEvent::Key(KeyStroke::named(Key::Enter)),
                    compact: true,
                },
            )
            .unwrap();
            let HostResponse::State { display, .. } = read_frame(&mut client).unwrap().unwrap()
            else {
                panic!("預期 State");
            };

            write_frame(&mut client, &HostRequest::CloseSession { session_id }).unwrap();
            let HostResponse::Ack = read_frame(&mut client).unwrap().unwrap() else {
                panic!("預期 Ack");
            };
            drop(client);
            server_thread.join().unwrap();
            display.commit_text.unwrap_or_default()
        })
    };

    let t1 = spawn_client(host.clone(), "Notepad.exe", "su3cl3");
    let t2 = spawn_client(host.clone(), "Code.exe", "g3m/4API");
    assert_eq!(t1.join().unwrap(), "你好");
    assert_eq!(t2.join().unwrap(), "使用 API");

    let HostResponse::Pong {
        active_sessions, ..
    } = host.send(HostRequest::Ping)
    else {
        panic!("預期 Pong");
    };
    assert_eq!(active_sessions, 0);
}

#[test]
fn candidate_digit_and_shutdown_commands_work() {
    let temp = tempfile::tempdir().unwrap();
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources");
    let mut router = SessionRouter::new(resources, temp.path().to_owned()).unwrap();

    let HostResponse::SessionOpened { session_id, .. } =
        router.dispatch(HostRequest::OpenSession { app_id: None })
    else {
        panic!("預期 SessionOpened");
    };

    for ch in "su3".chars() {
        router.dispatch(HostRequest::HandleEvent {
            session_id,
            event: InputEvent::Key(KeyStroke::character(ch)),
            compact: true,
        });
    }
    router.dispatch(HostRequest::HandleEvent {
        session_id,
        event: InputEvent::Key(KeyStroke::named(Key::Down)),
        compact: true,
    });
    let HostResponse::State { response, .. } = router.dispatch(HostRequest::Candidate {
        session_id,
        command: CandidateCommand::Digit { digit: 1 },
    }) else {
        panic!("預期 State");
    };
    assert!(!response.candidates_visible);
    assert!(!router.shutdown_requested());

    assert!(matches!(
        router.dispatch(HostRequest::Shutdown),
        HostResponse::Ack
    ));
    assert!(router.shutdown_requested());
}
