//! Owned C ABI for EasySmartInput's Rust engine.
use easysmartinput_core::{Engine, EngineConfig, EngineResponse, EventRequest};
use std::{
    ffi::{c_char, CStr},
    panic::{catch_unwind, AssertUnwindSafe},
    path::PathBuf,
    ptr,
};

#[repr(C)]
pub struct EsiBuffer {
    pub data: *mut u8,
    pub len: usize,
}
impl EsiBuffer {
    fn empty() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
    fn response(value: EngineResponse) -> Self {
        // EngineResponse contains only serializable owned values.
        let Ok(bytes) = serde_json::to_vec(&value) else {
            return Self::empty();
        };
        let len = bytes.len();
        Self {
            data: Box::into_raw(bytes.into_boxed_slice()) as *mut u8,
            len,
        }
    }
}

pub struct EsiEngine {
    engine: Engine,
    disabled: bool,
    last_preferences: Option<easysmartinput_core::InputPreferences>,
}

fn guarded(
    handle: &mut EsiEngine,
    action: impl FnOnce(&mut Engine) -> Result<EngineResponse, String>,
) -> EngineResponse {
    if handle.disabled {
        return EngineResponse::failure("Engine disabled after an internal error");
    }
    match catch_unwind(AssertUnwindSafe(|| action(&mut handle.engine))) {
        Ok(Ok(response)) => response,
        Ok(Err(error)) => EngineResponse::failure(error),
        Err(_) => {
            handle.disabled = true;
            EngineResponse::failure("Engine disabled after an internal error")
        }
    }
}

/// Creates a session. On failure, error_out receives an owned JSON response.
///
/// # Safety
/// Non-NULL paths must be valid NUL-terminated UTF-8 strings for this call.
/// error_out must point to a writable EsiBuffer, initially empty.
#[no_mangle]
pub unsafe extern "C" fn esi_engine_create(
    resource_dir: *const c_char,
    user_data_dir: *const c_char,
    error_out: *mut EsiBuffer,
) -> *mut EsiEngine {
    catch_unwind(AssertUnwindSafe(|| {
        if error_out.is_null() {
            return ptr::null_mut();
        }
        *error_out = EsiBuffer::empty();
        let result = catch_unwind(AssertUnwindSafe(|| -> Result<Engine, String> {
            if resource_dir.is_null() || user_data_dir.is_null() {
                return Err("Missing resource or user data path".into());
            }
            let resource = CStr::from_ptr(resource_dir)
                .to_str()
                .map_err(|e| e.to_string())?;
            let user = CStr::from_ptr(user_data_dir)
                .to_str()
                .map_err(|e| e.to_string())?;
            let config = EngineConfig {
                resource_dir: PathBuf::from(resource),
                user_data_dir: PathBuf::from(user),
            };
            if !config.resource_dir.is_absolute() || !config.user_data_dir.is_absolute() {
                return Err("Resource and user data paths must be absolute".into());
            }
            Engine::new(config).map_err(|e| e.to_string())
        }));
        match result {
            Ok(Ok(engine)) => Box::into_raw(Box::new(EsiEngine {
                engine,
                disabled: false,
                last_preferences: None,
            })),
            Ok(Err(error)) => {
                *error_out = EsiBuffer::response(EngineResponse::failure(error));
                ptr::null_mut()
            }
            Err(_) => {
                *error_out =
                    EsiBuffer::response(EngineResponse::failure("Engine initialization failed"));
                ptr::null_mut()
            }
        }
    }))
    .unwrap_or(ptr::null_mut())
}

/// Processes one versioned UTF-8 JSON event and returns a Rust-owned buffer.
///
/// # Safety
/// engine must be a live handle from create, used on one thread at a time.
/// json must point to len readable bytes for this call. NULL is accepted only
/// with len zero; invalid requests leave composition unchanged.
#[no_mangle]
pub unsafe extern "C" fn esi_engine_handle_event(
    engine: *mut EsiEngine,
    json: *const u8,
    len: usize,
) -> EsiBuffer {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return EsiBuffer::response(EngineResponse::failure("Missing engine handle"));
        }
        if json.is_null() || len == 0 || len > 65536 {
            return EsiBuffer::response(EngineResponse::failure(
                "Invalid event buffer or request size",
            ));
        }
        let bytes = std::slice::from_raw_parts(json, len);
        let handle = &mut *engine;
        let mut compact = false;
        let mut response = guarded(handle, |engine| {
            let request: EventRequest =
                serde_json::from_slice(bytes).map_err(|e| format!("Invalid event: {e}"))?;
            if request.version != 1 {
                return Err("Unsupported protocol version".into());
            }
            compact = request.compact;
            Ok(engine.handle_request(request.event, compact))
        });
        if compact && response.preferences == handle.last_preferences {
            response.preferences = None;
        } else if response.preferences.is_some() {
            handle.last_preferences = response.preferences;
        }
        EsiBuffer::response(response)
    }))
    .unwrap_or(EsiBuffer::empty())
}

/// Releases a response buffer; an empty buffer is accepted.
///
/// # Safety
/// A nonempty buffer must be an unchanged allocation returned by this library,
/// released exactly once. It must never be freed by the caller's allocator.
#[no_mangle]
pub unsafe extern "C" fn esi_buffer_free(buffer: EsiBuffer) {
    catch_unwind(AssertUnwindSafe(|| {
        if !buffer.data.is_null() {
            drop(Box::from_raw(ptr::slice_from_raw_parts_mut(
                buffer.data,
                buffer.len,
            )));
        }
    }))
    .unwrap_or(())
}

/// Destroys a session; NULL is accepted.
///
/// # Safety
/// A non-NULL engine must be a live handle from create, destroyed exactly once
/// with no concurrent use. No other thread may retain or use it afterward.
#[no_mangle]
pub unsafe extern "C" fn esi_engine_destroy(engine: *mut EsiEngine) {
    catch_unwind(AssertUnwindSafe(|| {
        if !engine.is_null() {
            drop(Box::from_raw(engine));
        }
    }))
    .unwrap_or(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guard_disables_after_panic() {
        let temp = tempfile::tempdir().unwrap();
        let mut handle = EsiEngine {
            engine: easysmartinput_core::Engine::new(easysmartinput_core::EngineConfig {
                resource_dir: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../resources"),
                user_data_dir: temp.path().to_owned(),
            })
            .unwrap(),
            disabled: false,
            last_preferences: None,
        };
        let r = guarded(&mut handle, |_| panic!("controlled panic"));
        assert!(r.error.is_some());
        assert!(handle.disabled);
        let r = guarded(&mut handle, |_| {
            Ok(easysmartinput_core::EngineResponse::default())
        });
        assert!(r.error.unwrap().contains("disabled"));
    }
}
