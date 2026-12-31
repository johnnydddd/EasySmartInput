//! Windows 專用 Per-User Named Pipe 伺服器。
//!
//! 透過限定目前登入使用者 SID 的管線名稱與 AppContainer 相容 SDDL，
//! 確保僅同使用者的桌面程式與 UWP／Win11 新版記事本沙盒可安全連線，
//! 並透過單例互斥鎖確保每使用者僅常駐一個宿主行程。

#![cfg(windows)]

use crate::{
    framing::{read_frame, write_frame},
    protocol::{HostRequest, HostResponse},
    router::HostHandle,
};
use std::{
    ffi::c_void,
    fs::File,
    io,
    os::windows::io::{FromRawHandle, RawHandle},
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
};

type Handle = *mut c_void;
type Bool = i32;
type Dword = u32;

const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;
const ERROR_ALREADY_EXISTS: Dword = 183;
const ERROR_PIPE_CONNECTED: Dword = 535;
const PIPE_ACCESS_DUPLEX: Dword = 0x0000_0003;
const PIPE_TYPE_BYTE: Dword = 0x0000_0000;
const PIPE_READMODE_BYTE: Dword = 0x0000_0000;
const PIPE_WAIT: Dword = 0x0000_0000;
const PIPE_UNLIMITED_INSTANCES: Dword = 255;
const SDDL_REVISION_1: Dword = 1;
const TOKEN_QUERY: Dword = 0x0008;
const TOKEN_USER_CLASS: Dword = 1;

#[repr(C)]
struct SecurityAttributes {
    length: Dword,
    security_descriptor: *mut c_void,
    inherit_handle: Bool,
}

#[repr(C)]
struct SidAndAttributes {
    sid: *mut c_void,
    attributes: Dword,
}

#[repr(C)]
struct TokenUser {
    user: SidAndAttributes,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        attrs: *const SecurityAttributes,
        initial_owner: Bool,
        name: *const u16,
    ) -> Handle;
    fn CreateFileW(
        file_name: *const u16,
        desired_access: Dword,
        share_mode: Dword,
        security_attributes: *const SecurityAttributes,
        creation_disposition: Dword,
        flags_and_attributes: Dword,
        template_file: Handle,
    ) -> Handle;
    fn CreateNamedPipeW(
        name: *const u16,
        open_mode: Dword,
        pipe_mode: Dword,
        max_instances: Dword,
        out_buffer_size: Dword,
        in_buffer_size: Dword,
        default_timeout: Dword,
        security_attributes: *const SecurityAttributes,
    ) -> Handle;
    fn ConnectNamedPipe(pipe: Handle, overlapped: *mut c_void) -> Bool;
    fn DisconnectNamedPipe(pipe: Handle) -> Bool;
    fn FlushFileBuffers(file: Handle) -> Bool;
    fn CloseHandle(handle: Handle) -> Bool;
    fn GetCurrentProcess() -> Handle;
    fn GetLastError() -> Dword;
    fn LocalFree(mem: *mut c_void) -> *mut c_void;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: Handle, desired_access: Dword, token_handle: *mut Handle) -> Bool;
    fn GetTokenInformation(
        token_handle: Handle,
        token_info_class: Dword,
        token_info: *mut c_void,
        token_info_length: Dword,
        return_length: *mut Dword,
    ) -> Bool;
    fn ConvertSidToStringSidW(sid: *mut c_void, string_sid: *mut *mut u16) -> Bool;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        string_sd: *const u16,
        string_sd_revision: Dword,
        security_descriptor: *mut *mut c_void,
        security_descriptor_size: *mut Dword,
    ) -> Bool;
}

struct OwnedHandle(Handle);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

struct SecurityDescriptor(*mut c_void);

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}

fn to_wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 取得目前登入使用者的 SID 字串，用於組裝 Per-User 隔離管線名稱。
pub fn current_user_sid() -> io::Result<String> {
    unsafe {
        let mut token = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let _token_guard = OwnedHandle(token);

        let mut needed = 0u32;
        GetTokenInformation(token, TOKEN_USER_CLASS, ptr::null_mut(), 0, &mut needed);
        if needed == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0u8; needed as usize];
        if GetTokenInformation(
            token,
            TOKEN_USER_CLASS,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let user = &*(buffer.as_ptr().cast::<TokenUser>());
        let mut wide_ptr = ptr::null_mut();
        if ConvertSidToStringSidW(user.user.sid, &mut wide_ptr) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut len = 0usize;
        while *wide_ptr.add(len) != 0 {
            len += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(wide_ptr, len));
        LocalFree(wide_ptr.cast());
        Ok(sid)
    }
}

/// 建構允許目前使用者與 AppContainer（Win11 新版記事本／UWP／Edge）連線的 SDDL。
/// 同時設定 Low Mandatory Level SACL，避免宿主由較高權限啟動或目標程式處於低完整性層級時，
/// 在 Mandatory Integrity Control 檢查被拒絕連線。
fn build_pipe_security_descriptor(user_sid: &str) -> io::Result<SecurityDescriptor> {
    // D: DACL — 僅允許目前使用者 SID、ALL APPLICATION PACKAGES (AC) 與
    // ALL RESTRICTED APPLICATION PACKAGES (S-1-15-2-2) 讀寫此管線；
    // S: SACL — Low Mandatory Level (LW) 允許同使用者的低／中／高完整性與沙盒程序連線。
    let sddl =
        format!("D:(A;;GRGW;;;{user_sid})(A;;GRGW;;;AC)(A;;GRGW;;;S-1-15-2-2)S:(ML;;NW;;;LW)");
    let wide = to_wide_null(&sddl);
    let mut sd = ptr::null_mut();
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(SecurityDescriptor(sd))
}

/// 取得 Per-User Named Pipe 名稱（須與 Thin TSF `HostClient` 完全一致）。
pub fn pipe_name_for_current_user() -> io::Result<(String, String)> {
    let sid = current_user_sid()?;
    Ok((format!(r"\\.\pipe\EasySmartInput.v1.{sid}"), sid))
}

/// 嘗試取得單例互斥鎖；若已有常駐宿主正在執行則回傳 `Ok(None)`。
/// 套用與管線一致的低完整性相容安全描述元，避免管理員與一般權限行程互鎖拒絕存取。
pub fn acquire_single_instance_mutex(user_sid: &str) -> io::Result<Option<OwnedHandle>> {
    let sd = build_pipe_security_descriptor(user_sid)?;
    let attrs = SecurityAttributes {
        length: std::mem::size_of::<SecurityAttributes>() as Dword,
        security_descriptor: sd.0,
        inherit_handle: 0,
    };
    let name = to_wide_null(&format!(r"Local\EasySmartInput.Host.v1.{user_sid}"));
    let handle = unsafe { CreateMutexW(&attrs, 1, name.as_ptr()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already_running {
        unsafe {
            CloseHandle(handle);
        }
        return Ok(None);
    }
    Ok(Some(OwnedHandle(handle)))
}

/// 預先搶下單例互斥鎖並建立第一個 Named Pipe 實例，讓客戶端在詞庫載入期間即可連線等待，
/// 消除冷啟動或防毒掃描超過數百毫秒時首次打字落空變成純英文的競態。
pub struct PreboundPipeServer {
    _instance_guard: OwnedHandle,
    sd: SecurityDescriptor,
    wide_pipe: Vec<u16>,
    first_pipe: Option<Handle>,
}

unsafe impl Send for PreboundPipeServer {}

impl Drop for PreboundPipeServer {
    fn drop(&mut self) {
        if let Some(pipe) = self.first_pipe.take() {
            if !pipe.is_null() && pipe != INVALID_HANDLE_VALUE {
                unsafe {
                    CloseHandle(pipe);
                }
            }
        }
    }
}

impl PreboundPipeServer {
    /// 建立單例鎖與首個管線實例；若已有宿主在執行則回傳 `Ok(None)`。
    pub fn bind() -> io::Result<Option<Self>> {
        let (pipe_name, user_sid) = pipe_name_for_current_user()?;
        let Some(instance_guard) = acquire_single_instance_mutex(&user_sid)? else {
            return Ok(None);
        };
        let wide_pipe = to_wide_null(&pipe_name);
        let sd = build_pipe_security_descriptor(&user_sid)?;
        let attrs = SecurityAttributes {
            length: std::mem::size_of::<SecurityAttributes>() as Dword,
            security_descriptor: sd.0,
            inherit_handle: 0,
        };
        let first_pipe = unsafe {
            CreateNamedPipeW(
                wide_pipe.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                65_536,
                65_536,
                0,
                &attrs,
            )
        };
        if first_pipe == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Some(Self {
            _instance_guard: instance_guard,
            sd,
            wide_pipe,
            first_pipe: Some(first_pipe),
        }))
    }

    /// 進入主接受迴圈，直到收到 `Shutdown` 請求。
    pub fn serve(mut self, host: HostHandle) -> io::Result<()> {
        let stop_flag = Arc::new(AtomicBool::new(false));

        while !stop_flag.load(Ordering::Acquire) {
            let pipe = if let Some(first) = self.first_pipe.take() {
                first
            } else {
                let attrs = SecurityAttributes {
                    length: std::mem::size_of::<SecurityAttributes>() as Dword,
                    security_descriptor: self.sd.0,
                    inherit_handle: 0,
                };
                let created = unsafe {
                    CreateNamedPipeW(
                        self.wide_pipe.as_ptr(),
                        PIPE_ACCESS_DUPLEX,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                        PIPE_UNLIMITED_INSTANCES,
                        65_536,
                        65_536,
                        0,
                        &attrs,
                    )
                };
                if created == INVALID_HANDLE_VALUE {
                    return Err(io::Error::last_os_error());
                }
                created
            };

            let connected = unsafe { ConnectNamedPipe(pipe, ptr::null_mut()) };
            if connected == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
                unsafe {
                    CloseHandle(pipe);
                }
                continue;
            }

            let host_ref = host.clone();
            let stop_ref = Arc::clone(&stop_flag);
            let wake_pipe = self.wide_pipe.clone();
            // 安全移交原始 Handle 至工作執行緒，避免跨執行緒指標 Send 限制
            let raw_addr = pipe as usize;
            thread::spawn(move || {
                let handle = raw_addr as RawHandle;
                let mut stream = unsafe { File::from_raw_handle(handle) };
                let mut owned_sessions: Vec<u64> = Vec::new();
                let mut triggered_shutdown = false;

                loop {
                    let request: HostRequest = match read_frame(&mut stream) {
                        Ok(Some(req)) => req,
                        Ok(None) | Err(_) => break,
                    };
                    let is_shutdown = matches!(request, HostRequest::Shutdown);
                    let response = host_ref.send(request);
                    if is_shutdown {
                        stop_ref.store(true, Ordering::Release);
                        triggered_shutdown = true;
                    }
                    if let HostResponse::SessionOpened { session_id, .. } = &response {
                        owned_sessions.push(*session_id);
                    }
                    if write_frame(&mut stream, &response).is_err() {
                        break;
                    }
                    if stop_ref.load(Ordering::Acquire) {
                        break;
                    }
                }

                // 連線中斷時自動清理該連線開啟的所有會話，防止宿主崩潰造成記憶體殘留
                for session_id in owned_sessions {
                    let _ = host_ref.send(HostRequest::CloseSession { session_id });
                }
                unsafe {
                    FlushFileBuffers(handle);
                    DisconnectNamedPipe(handle);
                }
                drop(stream);

                // 若收到優雅關閉指令，輕觸管線以立即喚醒主迴圈的 ConnectNamedPipe
                if triggered_shutdown {
                    const GENERIC_READ: Dword = 0x8000_0000;
                    const OPEN_EXISTING: Dword = 3;
                    unsafe {
                        let probe = CreateFileW(
                            wake_pipe.as_ptr(),
                            GENERIC_READ,
                            0,
                            ptr::null(),
                            OPEN_EXISTING,
                            0,
                            ptr::null_mut(),
                        );
                        if !probe.is_null() && probe != INVALID_HANDLE_VALUE {
                            CloseHandle(probe);
                        }
                    }
                }
            });
        }

        Ok(())
    }
}

/// 啟動 Named Pipe 伺服器主迴圈，直到收到 `Shutdown` 請求。
pub fn serve(host: HostHandle) -> io::Result<()> {
    let Some(prebound) = PreboundPipeServer::bind()? else {
        return Ok(());
    };
    prebound.serve(host)
}
