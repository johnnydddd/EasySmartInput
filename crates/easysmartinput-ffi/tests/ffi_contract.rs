use easysmartinput_ffi::*;
use std::{ffi::CString, path::PathBuf, ptr};

unsafe fn response(buffer: EsiBuffer) -> serde_json::Value {
    assert!(!buffer.data.is_null());
    let value =
        serde_json::from_slice(std::slice::from_raw_parts(buffer.data, buffer.len)).unwrap();
    esi_buffer_free(buffer);
    value
}

unsafe fn create(temp: &tempfile::TempDir) -> *mut EsiEngine {
    let resources = CString::new(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources")
            .to_str()
            .unwrap(),
    )
    .unwrap();
    let user = CString::new(temp.path().to_str().unwrap()).unwrap();
    let mut error = EsiBuffer {
        data: ptr::null_mut(),
        len: 0,
    };
    let engine = esi_engine_create(resources.as_ptr(), user.as_ptr(), &mut error);
    assert!(!engine.is_null());
    assert!(error.data.is_null());
    engine
}

unsafe fn send(engine: *mut EsiEngine, json: &[u8]) -> serde_json::Value {
    response(esi_engine_handle_event(engine, json.as_ptr(), json.len()))
}

#[test]
fn ffi_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    unsafe {
        let engine = create(&temp);
        for c in "Python".chars() {
            let json = serde_json::json!({"version":1,"event":{"type":"key","key":"character","text":c.to_string()}});
            send(engine, &serde_json::to_vec(&json).unwrap());
        }
        let r = send(engine, br#"{"version":1,"event":{"type":"commit"}}"#);
        assert_eq!(r["commit_text"], "Python");
        assert_eq!(r["preedit"], "");
        esi_engine_destroy(engine);
    }
}

#[test]
fn ffi_malformed_requests_are_errors() {
    let temp = tempfile::tempdir().unwrap();
    unsafe {
        let engine = create(&temp);
        for request in [
            &b"invalid JSON"[..],
            &br#"{"version":2,"event":{"type":"reset"}}"#[..],
            &br#"{"version":1,"event":{"type":"select_candidate","index":999}}"#[..],
        ] {
            assert!(send(engine, request)["error"].is_string());
        }
        assert!(response(esi_engine_handle_event(engine, ptr::null(), 1))["error"].is_string());
        assert!(send(ptr::null_mut(), b"{}")["error"].is_string());
        assert!(send(engine, &vec![b' '; 65537])["error"].is_string());
        esi_buffer_free(EsiBuffer {
            data: ptr::null_mut(),
            len: 0,
        });
        esi_engine_destroy(ptr::null_mut());
        esi_engine_destroy(engine);
    }
}

#[test]
fn ffi_reports_creation_failure() {
    unsafe {
        let mut error = EsiBuffer {
            data: ptr::null_mut(),
            len: 0,
        };
        let engine = esi_engine_create(ptr::null(), ptr::null(), &mut error);
        assert!(engine.is_null());
        assert!(response(error)["error"].is_string());
    }
}

#[test]
fn ffi_repeated_lifetimes() {
    let temp = tempfile::tempdir().unwrap();
    unsafe {
        for _ in 0..1000 {
            let engine = create(&temp);
            let r = send(
                engine,
                br#"{"version":1,"event":{"type":"key","key":"character","text":"\""}} "#,
            );
            assert_eq!(r["preedit"], "\"");
            esi_engine_destroy(engine);
        }
    }
}

#[test]
fn compact_responses_preserve_engine_candidates_and_send_pref_changes() {
    let temp = tempfile::tempdir().unwrap();
    unsafe {
        let engine = create(&temp);
        for (i, c) in "su3".chars().enumerate() {
            let request = serde_json::json!({"version":1,"compact":true,"event":{"type":"key","key":"character","text":c}});
            let response = send(engine, request.to_string().as_bytes());
            assert_eq!(response["preferences"].is_object(), i == 0);
            assert!(response["candidates"].as_array().unwrap().is_empty());
        }
        let visible = send(
            engine,
            br#"{"version":1,"compact":true,"event":{"type":"key","key":"down"}}"#,
        );
        assert_eq!(visible["candidates"][0]["text"], "你");
        let updated = send(engine, br#"{"version":1,"compact":true,"event":{"type":"update_preferences","preferences":{"candidate_page_size":5}}}"#);
        assert_eq!(updated["preferences"]["candidate_page_size"], 5);
        let full = send(
            engine,
            br#"{"version":1,"event":{"type":"get_preferences"}}"#,
        );
        assert!(full["preferences"].is_object());
        esi_engine_destroy(engine);
    }
}
