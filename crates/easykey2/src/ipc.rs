//! Shell IPC server: the per-user named pipe `\\.\pipe\EasyKey2.<user-sid>`
//! carrying newline-delimited JSON at schema 1.1.0 (`docs/ipc-schema.json`,
//! defined in `easykey-tip/src/ipc.rs`).
//!
//! The shell is the single writer: each TIP connection gets the current
//! settings snapshot on connect and a fresh line on every
//! [`IpcClient::publish_settings`]. TIPs report `tip_activation` lines
//! back; [`ShellIpc::tip_active`] feeds the path selector so the hook
//! idles while a TIP owns composition (R-ARCH-2). The pipe DACL grants
//! only the current user and SYSTEM, with a medium-integrity mandatory
//! label, so no other user (and no low-integrity process) can squat or
//! read settings.
//!
//! [`ShellIpc::detached`] keeps the in-process snapshot/event semantics
//! without opening a pipe (tests, non-Windows). `new` on Windows starts
//! the server; if the current-user SID cannot be resolved it degrades to
//! detached rather than failing shell startup.

use crate::settings::Settings;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// Wire schema version (`docs/ipc-schema.json`); same-major peers only.
pub const IPC_SCHEMA_VERSION: &str = "1.1.0";
/// Pipe name prefix; the current user's SID string completes the name.
pub const IPC_PIPE_PREFIX: &str = r"\\.\pipe\EasyKey2.";

pub fn pipe_name_for_sid(sid: &str) -> String {
    format!("{IPC_PIPE_PREFIX}{sid}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsSnapshot {
    pub revision: u64,
    pub settings: Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ShellIpcEvent {
    SettingsChanged(SettingsSnapshot),
    DictionarySnapshotUnloaded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcError {
    NotConnected,
    Poisoned,
}

pub trait IpcClient {
    fn snapshot(&self) -> Result<SettingsSnapshot, IpcError>;
    fn publish_settings(&self, settings: Settings) -> Result<SettingsSnapshot, IpcError>;
    fn drain_events(&self) -> Vec<ShellIpcEvent>;
}

struct Shared {
    state: Mutex<SettingsSnapshot>,
    /// Signalled on publish and on connection close; writer threads
    /// wait here for a revision newer than the last one they sent.
    changed: Condvar,
    events: Mutex<Vec<ShellIpcEvent>>,
    /// True once any valid `tip_activation` report has arrived, so
    /// `tip_active` can distinguish "unknown" from "reported inactive".
    tip_seen: AtomicBool,
    /// Connections currently reporting active. Per-connection reports
    /// are deduplicated by the reader thread, and a disconnect without
    /// an inactive report still decrements.
    tip_active_count: AtomicUsize,
}

/// Settings publisher plus (on Windows) the named-pipe server TIPs
/// connect to. Cloning is not offered; share via `Rc`/`Arc` as needed.
pub struct ShellIpc {
    shared: Arc<Shared>,
}

/// Compatibility alias: the selector handshake tests still name the old
/// loopback stub. Same type; `new` now starts the real server on
/// Windows, `detached` is the in-process-only form.
pub type LoopbackIpcStub = ShellIpc;

impl ShellIpc {
    /// Production constructor: on Windows, serve
    /// `\\.\pipe\EasyKey2.<current-user-SID>` from a background thread.
    /// Elsewhere (or if the SID lookup fails) this is `detached`.
    pub fn new(settings: Settings) -> Self {
        let ipc = Self::detached(settings);
        #[cfg(windows)]
        match win::current_user_sid() {
            Some(sid) => ipc.start_server(pipe_name_for_sid(&sid), sid),
            None => {
                tracing::warn!("IPC: current user SID unavailable; pipe server not started")
            }
        }
        ipc
    }

    /// In-process only: snapshot/publish/event semantics, no pipe.
    /// Tests and non-Windows builds use this.
    pub fn detached(settings: Settings) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(SettingsSnapshot {
                    revision: 0,
                    settings,
                }),
                changed: Condvar::new(),
                events: Mutex::new(Vec::new()),
                tip_seen: AtomicBool::new(false),
                tip_active_count: AtomicUsize::new(0),
            }),
        }
    }

    /// Windows test constructor: serve an explicit pipe name (still
    /// with the current-user DACL) so roundtrip tests never claim the
    /// production endpoint.
    #[cfg(windows)]
    pub fn with_pipe_name(settings: Settings, pipe_name: &str) -> Self {
        let ipc = Self::detached(settings);
        let sid = win::current_user_sid().expect("current user SID for IPC test pipe");
        ipc.start_server(pipe_name.to_owned(), sid);
        ipc
    }

    /// TIP activation for the path selector: `None` until the first
    /// valid report, then whether any TIP connection reports active.
    pub fn tip_active(&self) -> Option<bool> {
        if self.shared.tip_seen.load(Ordering::SeqCst) {
            Some(self.shared.tip_active_count.load(Ordering::SeqCst) > 0)
        } else {
            None
        }
    }

    #[cfg(windows)]
    fn start_server(&self, pipe_name: String, sid: String) {
        let shared = self.shared.clone();
        std::thread::spawn(move || win::serve(shared, pipe_name, sid));
    }
}

impl IpcClient for ShellIpc {
    fn snapshot(&self) -> Result<SettingsSnapshot, IpcError> {
        self.shared
            .state
            .lock()
            .map_err(|_| IpcError::Poisoned)
            .map(|state| state.clone())
    }

    fn publish_settings(&self, settings: Settings) -> Result<SettingsSnapshot, IpcError> {
        let snapshot = {
            let mut state = self.shared.state.lock().map_err(|_| IpcError::Poisoned)?;
            state.revision += 1;
            state.settings = settings;
            state.clone()
        };
        // Wake pipe writers before recording the event so a TIP never
        // lags a UI observer of the same publish.
        self.shared.changed.notify_all();
        self.shared
            .events
            .lock()
            .map_err(|_| IpcError::Poisoned)?
            .push(ShellIpcEvent::SettingsChanged(snapshot.clone()));
        Ok(snapshot)
    }

    fn drain_events(&self) -> Vec<ShellIpcEvent> {
        match self.shared.events.lock() {
            Ok(mut events) => std::mem::take(&mut *events),
            Err(_) => Vec::new(),
        }
    }
}

/// One NDJSON `settings` line at schema 1.1.0. The shell has no
/// enabled/pass-through setting of its own: the TIP is enabled and the
/// kill switch stays the registry flag the TIP reads itself, so both
/// wire fields are constant here.
fn settings_wire_line(settings: &Settings) -> String {
    serde_json::json!({
        "type": "settings",
        "schema_version": IPC_SCHEMA_VERSION,
        "enabled": true,
        "method": settings.input_method.as_wire(),
        "mode": settings.mode.as_wire(),
        "free_mark": settings.free_mark,
        "smart_typing": settings.smart_typing,
        "modern_marks": settings.modern_marks,
        "code_table": settings.encoding.as_wire(),
        "pass_through": false,
        "raw_password": settings.raw_password,
    })
    .to_string()
}

/// Parse one `tip_activation` line, major-gated: a peer on another
/// schema major is refused, never guessed. Returns the `active` bit.
fn parse_tip_activation(line: &str) -> Option<bool> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    if value.get("type")?.as_str()? != "tip_activation" {
        return None;
    }
    let version = value.get("schema_version")?.as_str()?;
    if version.split('.').next() != IPC_SCHEMA_VERSION.split('.').next() {
        return None;
    }
    value.get("active")?.as_bool()
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::core::PWSTR;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, LocalFree, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE,
        INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
        TOKEN_USER,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
        PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, GetCurrentProcess, OpenProcessToken,
    };
    use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Current process user's SID as a string (`S-1-5-21-...`), the
    /// suffix of the per-user pipe name and the DACL principal.
    pub fn current_user_sid() -> Option<String> {
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
            if len == 0 {
                CloseHandle(token);
                return None;
            }
            // usize-backed buffer: TOKEN_USER holds a pointer, so the
            // allocation must be pointer-aligned.
            let mut buf = vec![0usize; (len as usize).div_ceil(std::mem::size_of::<usize>())];
            let ok = GetTokenInformation(
                token,
                TokenUser,
                buf.as_mut_ptr() as *mut c_void,
                len,
                &mut len,
            );
            CloseHandle(token);
            if ok == 0 {
                return None;
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut sid_str: PWSTR = std::ptr::null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut sid_str) == 0 || sid_str.is_null() {
                return None;
            }
            let mut n = 0usize;
            while *sid_str.add(n) != 0 {
                n += 1;
            }
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(sid_str, n));
            LocalFree(sid_str as *mut c_void);
            Some(sid)
        }
    }

    /// Security descriptor from SDDL: full access for the user and
    /// SYSTEM only, medium-integrity mandatory label with no-write-up.
    /// Caller owns the descriptor and must `LocalFree` it; the accept
    /// loop keeps it for the process lifetime.
    fn security_descriptor(sid: &str) -> Option<PSECURITY_DESCRIPTOR> {
        let sddl = format!("D:(A;;GA;;;{sid})(A;;GA;;;SY)S:(ML;;NW;;;ME)");
        let wide = wide(&sddl);
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || sd.is_null() {
            None
        } else {
            Some(sd)
        }
    }

    fn create_instance(pipe_name: &str, sd: PSECURITY_DESCRIPTOR, first: bool) -> HANDLE {
        let wide = wide(pipe_name);
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let mut open_mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
        if first {
            // Refuse to join a pipe someone else already created: a
            // squatter must never receive settings or fake activation.
            open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                &sa,
            )
        }
    }

    /// Accept loop: one pipe instance per TIP connection, forever.
    /// Creation failure (another shell instance owns the pipe, or the
    /// previous instance is still draining) retries after a pause;
    /// this instance then serves in-process semantics only until the
    /// name frees up.
    pub fn serve(shared: Arc<Shared>, pipe_name: String, sid: String) {
        let Some(sd) = security_descriptor(&sid) else {
            tracing::error!("IPC: security descriptor build failed; pipe server not started");
            return;
        };
        let mut first = true;
        loop {
            let handle = create_instance(&pipe_name, sd, first);
            if handle == INVALID_HANDLE_VALUE {
                std::thread::sleep(std::time::Duration::from_millis(500));
                continue;
            }
            first = false;
            // Overlapped handle: connect completes asynchronously
            // unless a client already connected (ERROR_PIPE_CONNECTED).
            let connected = unsafe {
                let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = event;
                let started = ConnectNamedPipe(handle, &mut ov);
                let ok = if started != 0 {
                    true
                } else {
                    match GetLastError() {
                        ERROR_PIPE_CONNECTED => true,
                        ERROR_IO_PENDING => {
                            let mut transferred = 0u32;
                            GetOverlappedResult(handle, &mut ov, &mut transferred, 1) != 0
                        }
                        _ => false,
                    }
                };
                if !event.is_null() {
                    CloseHandle(event);
                }
                ok
            };
            if !connected {
                unsafe { CloseHandle(handle) };
                continue;
            }
            let shared = shared.clone();
            // HANDLE is a raw pointer (not Send); pass its address.
            let handle_addr = handle as usize;
            std::thread::spawn(move || connection(shared, handle_addr as HANDLE));
        }
    }

    /// Overlapped write-all on the pipe handle. The reader thread
    /// blocks in an overlapped read on the same handle; a synchronous
    /// handle would serialize the two and deadlock.
    fn overlapped_write(handle: HANDLE, bytes: &[u8]) -> bool {
        unsafe {
            let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if event.is_null() {
                return false;
            }
            let mut off = 0usize;
            let mut ok = true;
            while off < bytes.len() {
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = event;
                let mut written = 0u32;
                let started = WriteFile(
                    handle,
                    bytes[off..].as_ptr(),
                    (bytes.len() - off) as u32,
                    &mut written,
                    &mut ov,
                );
                if started == 0 {
                    if GetLastError() != ERROR_IO_PENDING
                        || GetOverlappedResult(handle, &mut ov, &mut written, 1) == 0
                    {
                        ok = false;
                        break;
                    }
                }
                if written == 0 {
                    ok = false;
                    break;
                }
                off += written as usize;
            }
            CloseHandle(event);
            ok
        }
    }

    /// Overlapped read of one chunk; `None` on disconnect/error.
    fn overlapped_read(handle: HANDLE, buf: &mut [u8]) -> Option<usize> {
        unsafe {
            let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if event.is_null() {
                return None;
            }
            let mut ov: OVERLAPPED = std::mem::zeroed();
            ov.hEvent = event;
            let mut read = 0u32;
            let started = ReadFile(
                handle,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut read,
                &mut ov,
            );
            let result = if started != 0 {
                Some(read as usize)
            } else if GetLastError() == ERROR_IO_PENDING
                && GetOverlappedResult(handle, &mut ov, &mut read, 1) != 0
            {
                Some(read as usize)
            } else {
                None
            };
            CloseHandle(event);
            result.filter(|n| *n > 0)
        }
    }

    /// One TIP connection: a writer thread pushes the snapshot on
    /// connect and on every publish; this thread reads activation
    /// reports until the TIP disconnects.
    fn connection(shared: Arc<Shared>, handle: HANDLE) {
        let closed = Arc::new(AtomicBool::new(false));
        {
            let shared = shared.clone();
            let closed = closed.clone();
            let handle_addr = handle as usize;
            std::thread::spawn(move || writer(shared, handle_addr as HANDLE, closed));
        }

        let mut reported_active = false;
        let mut pending = String::new();
        let mut buf = [0u8; 4096];
        while let Some(n) = overlapped_read(handle, &mut buf) {
            pending.push_str(&String::from_utf8_lossy(&buf[..n]));
            if pending.len() > 64 * 1024 {
                break; // schema lines are a few hundred bytes
            }
            while let Some(pos) = pending.find('\n') {
                let line: String = pending.drain(..=pos).collect();
                if let Some(active) = parse_tip_activation(line.trim()) {
                    shared.tip_seen.store(true, Ordering::SeqCst);
                    if active && !reported_active {
                        shared.tip_active_count.fetch_add(1, Ordering::SeqCst);
                        reported_active = true;
                    } else if !active && reported_active {
                        shared.tip_active_count.fetch_sub(1, Ordering::SeqCst);
                        reported_active = false;
                    }
                }
            }
        }
        if reported_active {
            shared.tip_active_count.fetch_sub(1, Ordering::SeqCst);
        }
        closed.store(true, Ordering::SeqCst);
        shared.changed.notify_all();
        unsafe {
            DisconnectNamedPipe(handle);
            CloseHandle(handle);
        }
    }

    fn writer(shared: Arc<Shared>, handle: HANDLE, closed: Arc<AtomicBool>) {
        let mut last_sent: Option<u64> = None;
        loop {
            let (line, revision) = {
                let Ok(mut state) = shared.state.lock() else {
                    return;
                };
                loop {
                    if closed.load(Ordering::SeqCst) {
                        return;
                    }
                    if last_sent != Some(state.revision) {
                        break (settings_wire_line(&state.settings), state.revision);
                    }
                    let Ok(next) = shared.changed.wait(state) else {
                        return;
                    };
                    state = next;
                }
            };
            let mut bytes = line.into_bytes();
            bytes.push(b'\n');
            if !overlapped_write(handle, &bytes) {
                break;
            }
            last_sent = Some(revision);
        }
        // Write side is dead: disconnect so the reader thread's
        // blocking read fails instead of leaking the connection.
        closed.store(true, Ordering::SeqCst);
        shared.changed.notify_all();
        unsafe { DisconnectNamedPipe(handle) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Encoding, InputMethod, Mode};

    #[test]
    fn detached_snapshot_then_change_event_is_ordered() {
        let client = ShellIpc::detached(Settings::default());
        let initial = client.snapshot().unwrap();
        assert_eq!(initial.revision, 0);
        assert_eq!(initial.settings.mode, Mode::Vietnamese);
        assert_eq!(client.tip_active(), None);

        let changed = Settings {
            mode: Mode::English,
            ..Settings::default()
        };
        let published = client.publish_settings(changed).unwrap();
        assert_eq!(published.revision, 1);
        assert_eq!(client.snapshot().unwrap(), published);

        match client.drain_events().as_slice() {
            [ShellIpcEvent::SettingsChanged(event)] => assert_eq!(event, &published),
            other => panic!("unexpected events: {other:?}"),
        }
        assert!(client.drain_events().is_empty());
    }

    #[test]
    fn pipe_name_is_prefix_plus_sid() {
        assert_eq!(
            pipe_name_for_sid("S-1-5-21-100-200-300-1001"),
            r"\\.\pipe\EasyKey2.S-1-5-21-100-200-300-1001"
        );
    }

    #[test]
    fn settings_wire_line_carries_schema_fields() {
        let settings = Settings {
            mode: Mode::Mixed,
            input_method: InputMethod::SimpleTelex,
            encoding: Encoding::Tcvn3,
            free_mark: true,
            smart_typing: false,
            modern_marks: true,
            raw_password: false,
            ..Settings::default()
        };
        let value: serde_json::Value =
            serde_json::from_str(&settings_wire_line(&settings)).unwrap();
        assert_eq!(value["type"], "settings");
        assert_eq!(value["schema_version"], "1.1.0");
        assert_eq!(value["enabled"], true);
        assert_eq!(value["method"], "simple-telex");
        assert_eq!(value["mode"], "ev");
        assert_eq!(value["free_mark"], true);
        assert_eq!(value["smart_typing"], false);
        assert_eq!(value["modern_marks"], true);
        assert_eq!(value["code_table"], "tcvn3");
        assert_eq!(value["pass_through"], false);
        assert_eq!(value["raw_password"], false);
    }

    #[test]
    fn tip_activation_parse_is_major_gated() {
        let line = |version: &str, active: bool| {
            format!(
                r#"{{"type":"tip_activation","schema_version":"{version}","pid":7,"active":{active},"profile_langid":1066}}"#
            )
        };
        assert_eq!(parse_tip_activation(&line("1.0.0", true)), Some(true));
        assert_eq!(parse_tip_activation(&line("1.9.9", false)), Some(false));
        assert_eq!(parse_tip_activation(&line("2.0.0", true)), None);
        assert_eq!(parse_tip_activation(&line("", true)), None);
        assert_eq!(
            parse_tip_activation(r#"{"type":"settings","schema_version":"1.0.0","active":true}"#),
            None
        );
        assert_eq!(parse_tip_activation("not json"), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_pipe_roundtrip() {
        use std::io::{BufRead, BufReader, Write};
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!(r"\\.\pipe\EasyKey2.test-{}-{unique}", std::process::id());
        let ipc = ShellIpc::with_pipe_name(Settings::default(), &name);

        // The server thread creates the first instance asynchronously.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut file = loop {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&name)
            {
                Ok(file) => break file,
                Err(_) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(err) => panic!("connect to test pipe {name}: {err}"),
            }
        };
        let mut reader = BufReader::new(file.try_clone().unwrap());

        // Snapshot on connect: default Vietnamese/telex.
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["type"], "settings");
        assert_eq!(value["mode"], "v");
        assert_eq!(value["method"], "telex");
        assert_eq!(ipc.tip_active(), None);

        // Activation report flips tip_active.
        file.write_all(
            b"{\"type\":\"tip_activation\",\"schema_version\":\"1.0.0\",\"pid\":7,\"active\":true,\"profile_langid\":1066}\n",
        )
        .unwrap();
        file.flush().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while ipc.tip_active() != Some(true) {
            assert!(
                std::time::Instant::now() < deadline,
                "tip_active never became Some(true)"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        // Publish pushes a fresh line: English mode, VNI method.
        ipc.publish_settings(Settings {
            mode: Mode::English,
            input_method: InputMethod::Vni,
            encoding: Encoding::VniWindows,
            ..Settings::default()
        })
        .unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["mode"], "e");
        assert_eq!(value["method"], "vni");
        assert_eq!(value["code_table"], "vni-windows");
    }
}
