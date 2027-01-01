//! Shell IPC server: the per-user named pipe `\\.\pipe\EasyKey2.<user-sid>`
//! carrying newline-delimited JSON at schema 1.7.0 (`docs/ipc-schema.json`,
//! defined in `easykey-tip/src/ipc.rs`).
//!
//! The shell is the single writer: each TIP connection gets the current
//! settings snapshot on connect and a fresh line on every
//! [`IpcClient::publish_settings`]. TIPs say with `tip_focus` lines
//! whether the text they serve has the focus; [`ShellIpc::tip_active`]
//! feeds the path selector so the hook idles then, and only then
//! (R-ARCH-2). The pipe DACL grants
//! only the current user and SYSTEM, with a medium-integrity mandatory
//! label, so no other user (and no low-integrity process) can squat or
//! read settings.
//!
//! [`ShellIpc::detached`] keeps the in-process snapshot semantics
//! without opening a pipe (tests, non-Windows). `new` on Windows starts
//! the server; if the current-user SID cannot be resolved it degrades to
//! detached rather than failing shell startup.

use crate::settings::Settings;
use easykey_engine::private::PrivateWords;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex};

/// Wire schema version (`docs/ipc-schema.json`); same-major peers only.
pub const IPC_SCHEMA_VERSION: &str = "1.7.0";
/// Pipe name prefix; the current user's SID string completes the name.
pub const IPC_PIPE_PREFIX: &str = r"\\.\pipe\EasyKey2.";

pub fn pipe_name_for_sid(sid: &str) -> String {
    format!("{IPC_PIPE_PREFIX}{sid}")
}

/// Who a pipe is for. Store apps and other sandboxes get one of their own:
/// no app there may read the user's shortcuts or test words against the
/// hashes of the user's own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Peer {
    Program,
    Sandbox,
}

impl Peer {
    fn pipe_name(self, pipe_name: &str) -> String {
        match self {
            Peer::Program => pipe_name.to_owned(),
            Peer::Sandbox => format!("{pipe_name}.apps"),
        }
    }
}

/// Would a TIP in a sandbox type worse than the hook, for want of what it is
/// not told? Then the hook types there.
fn hook_types_in_sandboxes(settings: &Settings, words: &PrivateWords) -> bool {
    !crate::hook::active_shortcuts(settings).is_empty()
        || !words.entries().is_empty()
        || settings.learn_corrections
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsSnapshot {
    pub revision: u64,
    pub settings: Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcError {
    NotConnected,
    Poisoned,
}

pub trait IpcClient {
    fn snapshot(&self) -> Result<SettingsSnapshot, IpcError>;
    fn publish_settings(&self, settings: Settings) -> Result<SettingsSnapshot, IpcError>;
}

type RestoredHandler = Box<dyn Fn(String) + Send + Sync>;
type FocusHandler = Box<dyn Fn(Option<bool>, /* left out */ &[u32]) + Send + Sync>;

/// One `tip_focus` line: thread `tid` of process `pid` gained or lost the
/// focus of a text the TIP can write to. Each comes on a connection of its
/// own, so `seq` tells the newer of two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TipFocus {
    pid: u32,
    tid: u32,
    seq: u64,
    owns: bool,
    /// EasyKey is the keyboard chosen for the thread.
    chosen: bool,
}

/// Where a TIP is ready to type.
#[derive(Default)]
struct TipOwners {
    /// A TIP has reported at least once: "no" is an answer from then on.
    heard: bool,
    threads: HashMap<(u32, u32), TipFocus>,
    /// Threads that hang behind another app, and so cannot say that they
    /// lost the focus. What they said last is kept: a TIP reports only news,
    /// and may have none when its app wakes up in front.
    stuck: HashSet<(u32, u32)>,
    /// Counts the looks at which app is in front.
    looks: u64,
    /// Processes heard on the pipe for sandboxes...
    sandboxed: HashSet<u32>,
    /// ...where the hook types all the same.
    sandboxes_stand_aside: bool,
}

impl TipOwners {
    /// Was it news?
    fn note(&mut self, focus: TipFocus) -> bool {
        self.heard = true;
        let thread = (focus.pid, focus.tid);
        let last = self.threads.entry(thread).or_insert(focus);
        let news = focus.seq >= last.seq;
        if news {
            *last = focus;
            // It works again. A "yes" alone may be an old one, and counts
            // when its app is in front.
            if !focus.owns {
                self.stuck.remove(&thread);
            }
        }
        news
    }

    /// Those that hang count again where they are in front, and everywhere
    /// while nobody can tell what is (`None`): letters typed twice are worse
    /// than marks that are missing.
    fn resume(&mut self, front: Option<&[u32]>) {
        self.stuck
            .retain(|thread| front.is_some_and(|front| !front.contains(&thread.0)));
    }

    /// Owners that are not in front: on their way to say so, or hung.
    fn behind(&self, front: Option<&[u32]>) -> Vec<TipFocus> {
        let Some(front) = front else {
            return Vec::new();
        };
        let owning = self.threads.values().filter(|focus| focus.owns);
        owning
            .filter(|focus| !front.contains(&focus.pid))
            .filter(|focus| !self.stuck.contains(&(focus.pid, focus.tid)))
            .copied()
            .collect()
    }

    /// `focus` gave no answer after look number `look`. Leave it out, unless
    /// it spoke or another app came to the front since.
    fn leave_out(&mut self, focus: TipFocus, look: u64, front: Option<&[u32]>) {
        let thread = (focus.pid, focus.tid);
        if self.looks == look
            && self.threads.get(&thread) == Some(&focus)
            && front.is_some_and(|front| !front.contains(&focus.pid))
        {
            self.stuck.insert(thread);
        }
    }

    /// The process is gone, or its TIP lost the shell and will say it all
    /// again.
    fn forget(&mut self, pid: u32) {
        self.threads.retain(|thread, _| thread.0 != pid);
        self.stuck.retain(|thread| thread.0 != pid);
        self.sandboxed.remove(&pid);
    }

    fn pids(&self) -> impl Iterator<Item = u32> + '_ {
        let owning = self.threads.values().filter(|focus| focus.owns);
        owning
            .filter(|focus| !self.stuck.contains(&(focus.pid, focus.tid)))
            .map(|focus| focus.pid)
            .filter(|pid| !self.sandboxes_stand_aside || !self.sandboxed.contains(pid))
    }

    /// Processes that would be owners, but hang.
    fn left_out(&self) -> Vec<u32> {
        let pids = self.stuck.iter().map(|thread| thread.0);
        pids.filter(|pid| !self.sandboxes_stand_aside || !self.sandboxed.contains(pid))
            .collect()
    }

    /// `None` while no TIP has said anything.
    fn active(&self) -> Option<bool> {
        self.heard.then(|| self.pids().next().is_some())
    }
}

struct Shared {
    state: Mutex<SettingsSnapshot>,
    /// The user's own words and their revision; writers wait on `state`
    /// for both.
    words: Mutex<(u64, Arc<PrivateWords>)>,
    /// Told about every word a TIP reports as taken back with Esc.
    on_restored: Mutex<Option<RestoredHandler>>,
    /// Signalled on publish and on connection close; writer threads
    /// wait here for a revision newer than the last one they sent.
    changed: Condvar,
    tip_owners: Mutex<TipOwners>,
    /// Told the new [`ShellIpc::tip_active`] after every report.
    on_tip_focus: Mutex<Option<FocusHandler>>,
}

impl Shared {
    /// Call after settings or words change.
    fn weigh_sandboxes(&self) {
        let (Ok(state), Ok(words)) = (self.state.lock(), self.words.lock()) else {
            return;
        };
        let aside = hook_types_in_sandboxes(&state.settings, &words.1);
        drop((state, words));
        let known = self
            .tip_owners
            .lock()
            .is_ok_and(|owners| owners.sandboxes_stand_aside == aside);
        if !known {
            self.change_owners(|owners| owners.sandboxes_stand_aside = aside);
        }
    }

    /// A TIP spoke, in a sandbox or not. `front` names the processes in front.
    fn hear(&self, focus: TipFocus, sandboxed: bool, front: impl FnOnce() -> Option<Vec<u32>>) {
        let thread = (focus.pid, focus.tid);
        let stuck = self
            .tip_owners
            .lock()
            .is_ok_and(|owners| owners.stuck.contains(&thread));
        // A part of the window in front may get the focus with no other
        // window coming to the front.
        let in_front =
            stuck && focus.owns && front().is_none_or(|front| front.contains(&focus.pid));
        self.change_owners(|owners| {
            if sandboxed {
                owners.sandboxed.insert(focus.pid);
            }
            if owners.note(focus) && in_front {
                owners.stuck.remove(&thread);
            }
        });
    }

    /// Ask `behind` for an answer, which may take a while.
    fn leave_out_hung(
        &self,
        behind: Vec<TipFocus>,
        look: u64,
        front: impl Fn() -> Option<Vec<u32>>,
        hung: impl Fn(u32, u32) -> bool,
    ) {
        for focus in behind {
            if hung(focus.pid, focus.tid) {
                let front = front();
                self.change_owners(|owners| owners.leave_out(focus, look, front.as_deref()));
            }
        }
    }

    fn change_owners(&self, change: impl FnOnce(&mut TipOwners)) {
        // The handler runs inside the lock: two reports at once must not
        // leave the older answer behind.
        let Ok(mut owners) = self.tip_owners.lock() else {
            return;
        };
        change(&mut owners);
        if let Ok(handler) = self.on_tip_focus.lock() {
            if let Some(handler) = handler.as_ref() {
                handler(owners.active(), &owners.left_out());
            }
        }
    }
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

    /// In-process only: snapshot/publish semantics, no pipe.
    /// Tests and non-Windows builds use this.
    pub fn detached(settings: Settings) -> Self {
        let ipc = Self {
            shared: Arc::new(Shared {
                state: Mutex::new(SettingsSnapshot {
                    revision: 0,
                    settings,
                }),
                words: Mutex::new((0, Arc::default())),
                on_restored: Mutex::new(None),
                changed: Condvar::new(),
                tip_owners: Mutex::default(),
                on_tip_focus: Mutex::new(None),
            }),
        };
        ipc.shared.weigh_sandboxes();
        ipc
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

    /// Send the user's own words to every TIP, now and on connect.
    pub fn publish_words(&self, words: Arc<PrivateWords>) {
        // `state` is what the writers wait with, so none can miss this.
        let Ok(state) = self.shared.state.lock() else {
            return;
        };
        if let Ok(mut current) = self.shared.words.lock() {
            if current.1 != words {
                *current = (current.0 + 1, words);
            }
        }
        self.shared.changed.notify_all();
        drop(state);
        self.shared.weigh_sandboxes();
    }

    /// `handler` runs on a pipe thread.
    pub fn on_restored(&self, handler: impl Fn(String) + Send + Sync + 'static) {
        if let Ok(mut slot) = self.shared.on_restored.lock() {
            *slot = Some(Box::new(handler));
        }
    }

    /// For the path selector: does a TIP serve the text that has the
    /// focus? `None` until the first report.
    pub fn tip_active(&self) -> Option<bool> {
        self.shared.tip_owners.lock().ok()?.active()
    }

    /// Does a TIP inside process `pid` serve the text that has the focus?
    pub fn tip_owns(&self, pid: u32) -> bool {
        self.shared
            .tip_owners
            .lock()
            .is_ok_and(|owners| owners.pids().any(|owner| owner == pid))
    }

    /// Another window came to the front, just now or (`settled`) a moment
    /// ago. An app that hangs cannot say that it lost the focus; the hook
    /// must not stand aside for it elsewhere.
    ///
    /// `front` names the processes in front and must be quick; `hung` may
    /// take its time over a process and a thread of it.
    pub fn front_moved(
        &self,
        settled: bool,
        front: fn() -> Option<Vec<u32>>,
        hung: fn(u32, u32) -> bool,
    ) {
        let here = front();
        let here = here.as_deref();
        let (any_stuck, behind, look) = {
            let Ok(mut owners) = self.shared.tip_owners.lock() else {
                return;
            };
            owners.looks += 1;
            // Most say within a moment that they lost the focus.
            let behind = if settled {
                owners.behind(here)
            } else {
                Vec::new()
            };
            (!owners.stuck.is_empty(), behind, owners.looks)
        };
        if any_stuck {
            self.shared.change_owners(|owners| owners.resume(here));
        }
        if !behind.is_empty() {
            let shared = self.shared.clone();
            std::thread::spawn(move || shared.leave_out_hung(behind, look, front, hung));
        }
    }

    /// Is EasyKey the keyboard chosen for thread `tid`? `None` where no TIP
    /// has said.
    pub fn is_chosen(&self, tid: u32) -> Option<bool> {
        let owners = self.shared.tip_owners.lock().ok()?;
        let focus = owners.threads.values().find(|focus| focus.tid == tid)?;
        Some(focus.chosen)
    }

    /// `handler` runs on any thread and must not call back into the
    /// owner queries. It hears [`ShellIpc::tip_active`] and which processes
    /// are left out of that because they hung.
    pub fn on_tip_focus(&self, handler: impl Fn(Option<bool>, &[u32]) + Send + Sync + 'static) {
        if let Ok(mut slot) = self.shared.on_tip_focus.lock() {
            *slot = Some(Box::new(handler));
        }
    }

    #[cfg(windows)]
    fn start_server(&self, pipe_name: String, sid: String) {
        for peer in [Peer::Program, Peer::Sandbox] {
            let (shared, sid) = (self.shared.clone(), sid.clone());
            let name = peer.pipe_name(&pipe_name);
            std::thread::spawn(move || win::serve(shared, name, sid, peer));
        }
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
        self.shared.changed.notify_all();
        self.shared.weigh_sandboxes();
        Ok(snapshot)
    }
}

/// Can the hook reach the windows of programs run as administrator?
fn elevated() -> bool {
    #[cfg(windows)]
    return easykey_install::win::user::is_elevated();
    #[cfg(not(windows))]
    false
}

/// One NDJSON `settings` line at the current schema. The shell has no
/// enabled/pass-through setting of its own: the TIP is enabled, the kill
/// switch stays the registry flag the TIP reads itself, and `pass_through`
/// only tells a sandbox that the hook types there.
fn settings_wire_line(settings: &Settings, pass_through: bool) -> String {
    serde_json::json!({
        "type": "settings",
        "schema_version": IPC_SCHEMA_VERSION,
        "enabled": true,
        "method": settings.input_method.as_wire(),
        "mode": settings.mode.as_wire(),
        "free_mark": settings.free_mark,
        "smart_typing": settings.smart_typing,
        "modern_marks": settings.modern_marks,
        "code_table": match crate::hook::code_table(settings) {
            easykey_engine::CodeTable::UnicodeCombining => "unicode-combining",
            _ => settings.encoding.as_wire(),
        },
        "pass_through": pass_through,
        // Always: older text services still ask.
        "raw_password": true,
        "correct_previous": settings.correct_previous,
        "elevated": elevated(),
        "learn_corrections": settings.learn_corrections,
        "esc_restore": settings.esc_restore,
        "quick_typing": settings.quick_typing,
        "first_consonants": settings.first_consonants,
        "last_consonants": settings.last_consonants,
        "sentence_caps": settings.sentence_caps,
        "match_shortcut_case": settings.match_shortcut_case,
        "shortcuts_in_english": settings.shortcuts_in_english,
    })
    .to_string()
}

/// One `shortcuts` line: the whole table, empty while shortcuts are off.
fn shortcuts_wire_line(shortcuts: &[(String, String)]) -> String {
    serde_json::json!({
        "type": "shortcuts",
        "schema_version": IPC_SCHEMA_VERSION,
        "entries": shortcuts,
    })
    .to_string()
}

/// One `private_dict` line: hashes and kinds, never a word (R-PDICT-5).
fn words_wire_line(words: &PrivateWords) -> String {
    let [a, b] = words.key();
    let entries: Vec<_> = words
        .entries()
        .iter()
        .map(|(hash, rule)| (format!("{hash:016x}"), rule.as_wire()))
        .collect();
    serde_json::json!({
        "type": "private_dict",
        "schema_version": IPC_SCHEMA_VERSION,
        "key": format!("{a:016x}{b:016x}"),
        "entries": entries,
    })
    .to_string()
}

/// One message of type `kind` from a TIP, major-gated: a peer on another
/// schema major is refused, never guessed.
fn parse_tip_message(line: &str, kind: &str) -> Option<serde_json::Value> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    if value.get("type")?.as_str()? != kind {
        return None;
    }
    let version = value.get("schema_version")?.as_str()?;
    (version.split('.').next() == IPC_SCHEMA_VERSION.split('.').next()).then_some(value)
}

/// The process that says hello with a `tip_activation` line.
fn parse_tip_activation(line: &str) -> Option<u32> {
    let value = parse_tip_message(line, "tip_activation")?;
    value.get("pid")?.as_u64()?.try_into().ok()
}

fn parse_tip_focus(line: &str) -> Option<TipFocus> {
    let value = parse_tip_message(line, "tip_focus")?;
    let number = |key: &str| value.get(key)?.as_u64();
    Some(TipFocus {
        pid: number("pid")?.try_into().ok()?,
        tid: number("tid")?.try_into().ok()?,
        seq: number("seq")?,
        owns: value.get("owns")?.as_bool()?,
        // Before 1.7.0 a TIP did not say.
        chosen: value
            .get("chosen")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
    })
}

fn parse_word_restored(line: &str) -> Option<String> {
    let value = parse_tip_message(line, "word_restored")?;
    Some(value.get("word")?.as_str()?.to_owned())
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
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
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
        PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
        PIPE_WAIT,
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
    /// SYSTEM only, medium-integrity mandatory label with neither
    /// write-up nor read-up. Caller owns the descriptor and must `LocalFree` it; the accept
    /// loop keeps it for the process lifetime.
    ///
    /// For sandboxes: app containers may read and write too, but not add an
    /// instance of the pipe, and the label lets them.
    fn security_descriptor(sid: &str, peer: Peer) -> Option<PSECURITY_DESCRIPTOR> {
        let (sandboxes, label) = match peer {
            Peer::Program => ("", "NWNR;;;ME"),
            Peer::Sandbox => ("(A;;0x12019b;;;AC)(A;;0x12019b;;;S-1-15-2-2)", "NW;;;LW"),
        };
        let sddl = format!("D:(A;;GA;;;{sid})(A;;GA;;;SY){sandboxes}S:(ML;;{label})");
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

    fn create_instance(
        pipe_name: &str,
        sd: PSECURITY_DESCRIPTOR,
        first: bool,
    ) -> std::io::Result<HANDLE> {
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
        let handle = unsafe {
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
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        Ok(handle)
    }

    /// Accept loop: one pipe instance per TIP connection, forever.
    /// Creation failure (another shell instance owns the pipe, or the
    /// previous instance is still draining) retries after a pause;
    /// this instance then serves in-process semantics only until the
    /// name frees up.
    pub fn serve(shared: Arc<Shared>, pipe_name: String, sid: String, peer: Peer) {
        let Some(sd) = security_descriptor(&sid, peer) else {
            tracing::error!("IPC: security descriptor build failed; pipe server not started");
            return;
        };
        // An EasyKey that is closing has the name for a moment longer.
        const TAKEN: u32 = 10;
        let mut first = true;
        let mut failures = 0u32;
        loop {
            let handle = match create_instance(&pipe_name, sd, first) {
                Ok(handle) => handle,
                Err(error) => {
                    failures = failures.saturating_add(1);
                    if failures == TAKEN {
                        tracing::warn!(%error, ?peer, "IPC: the pipe cannot be made; another program may have its name");
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    continue;
                }
            };
            if std::mem::take(&mut failures) >= TAKEN {
                tracing::info!(?peer, "IPC: the pipe is there after all");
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
                            GetOverlappedResult(handle, &ov, &mut transferred, 1) != 0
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
            std::thread::spawn(move || connection(shared, handle_addr as HANDLE, peer));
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
                if started == 0
                    && (GetLastError() != ERROR_IO_PENDING
                        || GetOverlappedResult(handle, &ov, &mut written, 1) == 0)
                {
                    ok = false;
                    break;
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
            let done = started != 0
                || GetLastError() == ERROR_IO_PENDING
                    && GetOverlappedResult(handle, &ov, &mut read, 1) != 0;
            CloseHandle(event);
            (done && read > 0).then_some(read as usize)
        }
    }

    /// One TIP connection: a writer thread pushes the snapshot on
    /// connect and on every publish; this thread reads what the TIP
    /// reports until it disconnects.
    fn connection(shared: Arc<Shared>, handle: HANDLE, peer: Peer) {
        let closed = Arc::new(AtomicBool::new(false));
        let writer = {
            let shared = shared.clone();
            let closed = closed.clone();
            let handle_addr = handle as usize;
            std::thread::spawn(move || writer(shared, handle_addr as HANDLE, closed, peer))
        };

        // A sandbox speaks for itself only, whatever it says.
        let sandbox = (peer == Peer::Sandbox).then(|| {
            let mut pid = 0;
            unsafe { GetNamedPipeClientProcessId(handle, &mut pid) };
            pid
        });
        // The host process, on the connection its TIP keeps open.
        let mut host = None;
        let mut pending = String::new();
        let mut buf = [0u8; 4096];
        while let Some(n) = overlapped_read(handle, &mut buf) {
            pending.push_str(&String::from_utf8_lossy(&buf[..n]));
            if pending.len() > 64 * 1024 {
                break; // schema lines are a few hundred bytes
            }
            while let Some(pos) = pending.find('\n') {
                let line: String = pending.drain(..=pos).collect();
                if let Some(pid) = parse_tip_activation(line.trim()) {
                    host = Some(sandbox.unwrap_or(pid));
                } else if let Some(mut focus) = parse_tip_focus(line.trim()) {
                    focus.pid = sandbox.unwrap_or(focus.pid);
                    let front = crate::focus_win::processes_in_front;
                    shared.hear(focus, sandbox.is_some(), front);
                } else if sandbox.is_some() {
                    // Nothing else is taken from there.
                } else if let Some(word) = parse_word_restored(line.trim()) {
                    if let Ok(handler) = shared.on_restored.lock() {
                        if let Some(handler) = handler.as_ref() {
                            handler(word);
                        }
                    }
                }
            }
        }
        if let Some(pid) = host {
            shared.change_owners(|owners| owners.forget(pid));
        }
        {
            // The writer looks at this and then waits, in one hold of the
            // lock: without it here, it could miss the call.
            let _state = shared.state.lock();
            closed.store(true, Ordering::SeqCst);
        }
        shared.changed.notify_all();
        // Ends a write that the TIP does not read. Only then is nobody left
        // who uses the handle: Windows may give its number to another file.
        unsafe { DisconnectNamedPipe(handle) };
        let _ = writer.join();
        unsafe { CloseHandle(handle) };
    }

    fn writer(shared: Arc<Shared>, handle: HANDLE, closed: Arc<AtomicBool>, peer: Peer) {
        let mut last_sent: Option<u64> = None;
        // Revision 0 is "no words", which is how a TIP starts.
        let mut words_sent = 0;
        // An empty table is how a TIP starts, too.
        let mut shortcuts_sent = Vec::new();
        let mut aside_sent = false;
        loop {
            let line = {
                let Ok(mut state) = shared.state.lock() else {
                    return;
                };
                loop {
                    if closed.load(Ordering::SeqCst) {
                        return;
                    }
                    let aside = peer == Peer::Sandbox
                        && shared
                            .words
                            .lock()
                            .is_ok_and(|words| hook_types_in_sandboxes(&state.settings, &words.1));
                    if last_sent != Some(state.revision) || aside_sent != aside {
                        last_sent = Some(state.revision);
                        aside_sent = aside;
                        break settings_wire_line(&state.settings, aside);
                    }
                    if peer == Peer::Sandbox {
                        let Ok(next) = shared.changed.wait(state) else {
                            return;
                        };
                        state = next;
                        continue;
                    }
                    let shortcuts = crate::hook::active_shortcuts(&state.settings);
                    if shortcuts != shortcuts_sent {
                        shortcuts_sent = shortcuts;
                        break shortcuts_wire_line(&shortcuts_sent);
                    }
                    if let Ok(words) = shared.words.lock() {
                        if words_sent != words.0 {
                            words_sent = words.0;
                            break words_wire_line(&words.1);
                        }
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
        }
        // Write side is dead: disconnect so the reader thread's
        // blocking read fails instead of leaking the connection.
        unsafe { DisconnectNamedPipe(handle) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Encoding, InputMethod, Mode};

    #[test]
    fn detached_snapshot_follows_a_publish() {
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
            ..Settings::default()
        };
        let value: serde_json::Value =
            serde_json::from_str(&settings_wire_line(&settings, false)).unwrap();
        assert_eq!(value["type"], "settings");
        assert_eq!(value["schema_version"], "1.7.0");
        assert_eq!(value["enabled"], true);
        assert_eq!(value["method"], "simple-telex");
        assert_eq!(value["mode"], "ev");
        assert_eq!(value["free_mark"], true);
        assert_eq!(value["smart_typing"], false);
        assert_eq!(value["modern_marks"], true);
        assert_eq!(value["code_table"], "tcvn3");
        assert_eq!(value["pass_through"], false);
        assert_eq!(value["raw_password"], true);
        assert_eq!(value["correct_previous"], true);
        assert_eq!(value["learn_corrections"], false);
    }

    #[test]
    fn a_sandbox_types_itself_only_when_it_misses_nothing() {
        let quiet = Settings {
            learn_corrections: false,
            shortcuts: Vec::new(),
            ..Settings::default()
        };
        let ipc = ShellIpc::detached(quiet.clone());
        ipc.shared.change_owners(|owners| {
            owners.sandboxed.insert(7);
            owners.note(TipFocus {
                pid: 7,
                tid: 1,
                seq: 1,
                owns: true,
                chosen: true,
            });
        });
        assert_eq!(ipc.tip_active(), Some(true));
        let mut learning = quiet.clone();
        learning.learn_corrections = true;
        ipc.publish_settings(learning).unwrap();
        assert_eq!(ipc.tip_active(), Some(false), "the hook types");
        assert!(!ipc.tip_owns(7));
        ipc.publish_settings(quiet).unwrap();
        assert_eq!(ipc.tip_active(), Some(true));
    }

    #[test]
    fn shortcuts_go_out_as_pairs() {
        assert_eq!(
            shortcuts_wire_line(&[("ko".into(), "không".into())]),
            r#"{"entries":[["ko","không"]],"schema_version":"1.7.0","type":"shortcuts"}"#
        );
    }

    #[test]
    fn own_words_go_out_as_hashes_only() {
        use easykey_engine::private::WordRule;
        let words = PrivateWords::from_words([1, 2], [("bimat", WordRule::Keep)]);
        let line = words_wire_line(&words);
        assert!(!line.contains("bimat"), "{line}");
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["type"], "private_dict");
        assert_eq!(value["key"], "00000000000000010000000000000002");
        assert_eq!(value["entries"][0][0].as_str().unwrap().len(), 16);
        assert_eq!(value["entries"][0][1], "keep");
    }

    #[test]
    fn word_restored_parse_is_major_gated() {
        let line = |version: &str| {
            format!(r#"{{"type":"word_restored","schema_version":"{version}","word":"banr"}}"#)
        };
        assert_eq!(parse_word_restored(&line("1.3.0")).as_deref(), Some("banr"));
        assert_eq!(parse_word_restored(&line("2.0.0")), None);
        assert_eq!(parse_tip_activation(&line("1.3.0")), None);
    }

    #[test]
    fn tip_activation_parse_is_major_gated() {
        let line = |version: &str, active: bool| {
            format!(
                r#"{{"type":"tip_activation","schema_version":"{version}","pid":7,"active":{active},"profile_langid":1066}}"#
            )
        };
        assert_eq!(parse_tip_activation(&line("1.0.0", true)), Some(7));
        assert_eq!(parse_tip_activation(&line("1.9.9", false)), Some(7));
        assert_eq!(parse_tip_activation(&line("2.0.0", true)), None);
        assert_eq!(parse_tip_activation(&line("", true)), None);
        assert_eq!(
            parse_tip_activation(r#"{"type":"settings","schema_version":"1.0.0","active":true}"#),
            None
        );
        assert_eq!(parse_tip_activation("not json"), None);
    }

    #[test]
    fn the_hook_yields_only_where_a_tip_has_the_focus() {
        let focus = |pid, seq, owns| TipFocus {
            pid,
            tid: pid + 1,
            seq,
            owns,
            chosen: true,
        };
        let mut owners = TipOwners::default();
        assert_eq!(owners.active(), None);
        owners.note(focus(10, 1, true));
        assert_eq!(owners.active(), Some(true));
        // On to an app without a TIP: the hook types there.
        owners.note(focus(10, 2, false));
        assert_eq!(owners.active(), Some(false));
        // From one TIP to another, the "lost" line coming late.
        owners.note(focus(10, 3, true));
        owners.note(focus(20, 1, true));
        owners.note(focus(10, 4, false));
        assert_eq!(owners.pids().collect::<Vec<_>>(), [20]);
        // A line overtaken by a newer one of the same thread is ignored.
        owners.note(focus(20, 3, false));
        owners.note(focus(20, 2, true));
        assert_eq!(owners.active(), Some(false));
        // An app that crashes with the focus gives it up.
        owners.note(focus(20, 4, true));
        owners.forget(20);
        assert_eq!(owners.active(), Some(false));
    }

    /// App 10 has the focus of a text and then app 20, without a TIP, comes
    /// to the front. Gives the answer to "is there a TIP that types?".
    fn after_a_look(ipc: &ShellIpc, front: &[u32], hung: bool) -> Option<bool> {
        let (behind, look) = {
            let mut owners = ipc.shared.tip_owners.lock().unwrap();
            owners.looks += 1;
            owners.resume(Some(front));
            (owners.behind(Some(front)), owners.looks)
        };
        let front = || Some(front.to_vec());
        ipc.shared
            .leave_out_hung(behind, look, front, |pid, _| hung && pid == 10);
        ipc.tip_active()
    }

    /// While app 20 is in front.
    fn report(ipc: &ShellIpc, pid: u32, seq: u64, owns: bool) {
        report_in(ipc, &[20], pid, seq, owns);
    }

    fn report_in(ipc: &ShellIpc, front: &[u32], pid: u32, seq: u64, owns: bool) {
        let focus = TipFocus {
            pid,
            tid: pid + 1,
            seq,
            owns,
            chosen: true,
        };
        ipc.shared.hear(focus, false, || Some(front.to_vec()));
    }

    #[test]
    fn the_hook_types_when_the_owner_hangs_behind_another_app() {
        let ipc = ShellIpc::detached(Settings::default());
        report(&ipc, 10, 1, true);
        assert_eq!(after_a_look(&ipc, &[10], true), Some(true), "in front");
        assert_eq!(after_a_look(&ipc, &[20], false), Some(true), "answers");
        assert_eq!(after_a_look(&ipc, &[20], true), Some(false), "hangs");
        assert!(!ipc.tip_owns(10));
        assert_eq!(ipc.is_chosen(11), Some(true));
        // Another TIP is an owner as ever.
        report(&ipc, 20, 1, true);
        assert_eq!(after_a_look(&ipc, &[20], true), Some(true));
        assert!(ipc.tip_owns(20) && !ipc.tip_owns(10));
    }

    #[test]
    fn an_app_that_hung_is_an_owner_again_in_front() {
        let hung = || {
            let ipc = ShellIpc::detached(Settings::default());
            report(&ipc, 10, 1, true);
            assert_eq!(after_a_look(&ipc, &[20], true), Some(false));
            ipc
        };
        // It has no news, or still hangs: what it said last counts.
        assert_eq!(after_a_look(&hung(), &[10], false), Some(true));
        assert_eq!(after_a_look(&hung(), &[10], true), Some(true));
        // Nobody can tell what is in front.
        let ipc = hung();
        ipc.front_moved(true, || None, |_, _| panic!("nobody to ask"));
        assert_eq!(ipc.tip_active(), Some(true));
        // It wakes up behind: an old "yes" takes nothing from the app in front.
        let ipc = hung();
        report(&ipc, 10, 2, true);
        assert_eq!(ipc.tip_active(), Some(false));
        report(&ipc, 10, 3, false);
        assert_eq!(ipc.tip_active(), Some(false));
        // Later it gets the focus like any other, even before Windows says
        // that it is in front.
        report(&ipc, 10, 4, true);
        assert_eq!(ipc.tip_active(), Some(true));
    }

    #[test]
    fn a_part_of_the_window_in_front_is_an_owner_again_with_a_new_yes() {
        let ipc = ShellIpc::detached(Settings::default());
        let (sender, heard) = std::sync::mpsc::channel();
        ipc.on_tip_focus(move |tip, left_out| {
            let _ = sender.send((tip, left_out.to_vec()));
        });
        let last = || heard.try_iter().last().unwrap();
        report(&ipc, 10, 5, true);
        assert_eq!(after_a_look(&ipc, &[20], true), Some(false));
        assert_eq!(last(), (Some(false), vec![10]), "the hook knows of it");
        // Process 10 shows a page inside 20. A line that was overtaken is no
        // news.
        report_in(&ipc, &[20, 10], 10, 4, true);
        assert_eq!(last(), (Some(false), vec![10]));
        report_in(&ipc, &[20, 10], 10, 6, true);
        assert_eq!(last(), (Some(true), vec![]));
        // In a sandbox where the hook types all the same it is not left out.
        assert_eq!(after_a_look(&ipc, &[20], true), Some(false));
        ipc.shared.change_owners(|owners| {
            owners.sandboxed.insert(10);
            owners.sandboxes_stand_aside = true;
        });
        assert_eq!(last(), (Some(false), vec![]));
    }

    #[test]
    fn an_answer_that_comes_too_late_changes_nothing() {
        let ipc = ShellIpc::detached(Settings::default());
        report(&ipc, 10, 1, true);
        let ask = |front: fn() -> Option<Vec<u32>>, meanwhile: &dyn Fn()| {
            let (behind, look) = {
                let owners = ipc.shared.tip_owners.lock().unwrap();
                (owners.behind(Some(&[20])), owners.looks)
            };
            assert_eq!(behind.len(), 1);
            ipc.shared.leave_out_hung(behind, look, front, |_, _| {
                meanwhile();
                true
            });
            ipc.tip_active()
        };
        // The person is back in it, and Windows has said so or not yet.
        let back = || ipc.front_moved(false, || Some(vec![10]), |_, _| true);
        assert_eq!(ask(|| Some(vec![20]), &back), Some(true));
        assert_eq!(ask(|| Some(vec![10]), &|| ()), Some(true));
        // It spoke after all.
        let speak = || report(&ipc, 10, 2, true);
        assert_eq!(ask(|| Some(vec![20]), &speak), Some(true));
        assert_eq!(ask(|| Some(vec![20]), &|| ()), Some(false));
    }

    #[test]
    fn only_a_settled_look_asks_and_never_on_the_thread_of_the_caller() {
        let ipc = ShellIpc::detached(Settings::default());
        report(&ipc, 10, 1, true);
        let (sender, active) = std::sync::mpsc::channel();
        ipc.on_tip_focus(move |tip, _| {
            let _ = sender.send((tip, std::thread::current().id()));
        });
        let front = || Some(vec![20]);
        ipc.front_moved(false, front, |_, _| panic!("too early"));
        assert!(active.try_recv().is_err());
        ipc.front_moved(true, front, |pid, tid| (pid, tid) == (10, 11));
        let (tip, thread) = active
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(tip, Some(false));
        assert_ne!(thread, std::thread::current().id());
    }

    #[test]
    fn the_way_shown_follows_the_keyboard_but_not_a_look_at_settings() {
        let shell =
            crate::ShellState::load(std::rc::Rc::new(crate::settings::MemorySettingsStore::new()));
        let report = |pid, seq, owns| {
            let tid = pid + 1;
            let focus = TipFocus {
                pid,
                tid,
                seq,
                owns,
                chosen: true,
            };
            shell.ipc.shared.hear(focus, false, || None);
        };
        shell.app_in_front(crate::apps::FrontApp {
            path: r"C:\Windows\notepad.exe".into(),
            pid: 10,
            ..Default::default()
        });
        assert!(!shell.front_by_tip.get());
        report(10, 1, true);
        shell.tip_focus_changed(|_| true);
        assert!(shell.front_by_tip.get());
        // Off to the tray and the Settings window.
        report(10, 2, false);
        shell.tip_focus_changed(|_| false);
        assert!(shell.front_by_tip.get());
        // The search box of the Start menu has a TIP of its own.
        report(20, 1, true);
        shell.tip_focus_changed(|_| false);
        assert!(shell.front_by_tip.get());
        // Another keyboard, chosen in the app itself.
        report(20, 2, false);
        shell.tip_focus_changed(|_| true);
        assert!(!shell.front_by_tip.get());
    }

    #[test]
    fn tip_focus_parses_whole_or_not_at_all() {
        let line =
            r#"{"type":"tip_focus","schema_version":"1.7.0","pid":7,"tid":8,"seq":9,"owns":true}"#;
        let expected = TipFocus {
            pid: 7,
            tid: 8,
            seq: 9,
            owns: true,
            chosen: true,
        };
        assert_eq!(parse_tip_focus(line), Some(expected));
        let left = line.replace("true}", "false,\"chosen\":false}");
        assert!(parse_tip_focus(&left).is_some_and(|focus| !focus.owns && !focus.chosen));
        assert_eq!(parse_tip_focus(&line.replace("1.7.0", "2.0.0")), None);
        assert_eq!(parse_tip_focus(&line.replace("7", "-7")), None);
    }

    #[cfg(windows)]
    fn test_pipe_name() -> String {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        format!(r"\\.\pipe\EasyKey2.test-{}-{unique}", std::process::id())
    }

    /// The server makes the pipe in a thread of its own.
    #[cfg(windows)]
    fn connect(name: &str) -> std::fs::File {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(name)
            {
                Ok(file) => return file,
                Err(_) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(err) => panic!("connect to test pipe {name}: {err}"),
            }
        }
    }

    /// Nobody may be left with the handle of a connection that is over,
    /// neither a writer that sleeps nor one that the TIP does not read.
    #[cfg(windows)]
    #[test]
    fn a_connection_ends_with_its_writer() {
        use std::io::Write;
        let name = test_pipe_name();
        let ipc = ShellIpc::with_pipe_name(Settings::default(), &name);
        // This test and the two servers.
        const IDLE: usize = 3;
        let wait_for = |users| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while Arc::strong_count(&ipc.shared) != users {
                assert!(std::time::Instant::now() < deadline, "not {users} users");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        for _ in 0..50 {
            let file = connect(&name);
            wait_for(IDLE + 2);
            drop(file);
            wait_for(IDLE);
        }

        // More than the pipe holds, to a TIP that never reads.
        let replacement = "a".repeat(300 * 1024);
        ipc.publish_settings(Settings {
            shortcuts_enabled: true,
            shortcuts: vec![crate::settings::ShortcutEntry {
                trigger: "ko".into(),
                replacement,
            }],
            ..Settings::default()
        })
        .unwrap();
        let mut file = connect(&name);
        wait_for(IDLE + 2);
        std::thread::sleep(std::time::Duration::from_millis(100));
        // No line is that long: the shell hangs up.
        let _ = file.write_all(&[b'a'; 80 * 1024]);
        wait_for(IDLE);
        drop(file);
    }

    /// A browser page or a document that is open in a program of its own
    /// with fewer rights, and no app container, must not read the shortcuts.
    #[cfg(windows)]
    #[test]
    fn a_process_of_low_integrity_reads_only_the_pipe_for_sandboxes() {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::Security::*;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        let name = test_pipe_name();
        let _ipc = ShellIpc::with_pipe_name(Settings::default(), &name);
        let apps = Peer::Sandbox.pipe_name(&name);
        drop((connect(&name), connect(&apps)));

        let read = |name: String| {
            // SAFETY: plain calls with locals that outlive them. The thread,
            // which is its own, ends with the lower rights.
            let asked = std::thread::spawn(move || unsafe {
                let mut token = std::ptr::null_mut();
                let rights = TOKEN_DUPLICATE | TOKEN_QUERY;
                assert_ne!(OpenProcessToken(GetCurrentProcess(), rights, &mut token), 0);
                let token = OwnedHandle::from_raw_handle(token);
                let mut low = std::ptr::null_mut();
                let made = DuplicateTokenEx(
                    token.as_raw_handle(),
                    TOKEN_ADJUST_DEFAULT | TOKEN_IMPERSONATE | TOKEN_QUERY,
                    std::ptr::null(),
                    SecurityImpersonation,
                    TokenImpersonation,
                    &mut low,
                );
                assert_ne!(made, 0);
                let low = OwnedHandle::from_raw_handle(low);
                let mut sid = [0u32; 17];
                let mut size = std::mem::size_of_val(&sid) as u32;
                let sid: PSID = sid.as_mut_ptr().cast();
                let none = std::ptr::null_mut();
                assert_ne!(CreateWellKnownSid(WinLowLabelSid, none, sid, &mut size), 0);
                const SE_GROUP_INTEGRITY: u32 = 0x20;
                let label = TOKEN_MANDATORY_LABEL {
                    Label: SID_AND_ATTRIBUTES {
                        Sid: sid,
                        Attributes: SE_GROUP_INTEGRITY,
                    },
                };
                let lowered = SetTokenInformation(
                    low.as_raw_handle(),
                    TokenIntegrityLevel,
                    (&raw const label).cast(),
                    std::mem::size_of_val(&label) as u32 + size,
                );
                assert_ne!(lowered, 0);
                assert_ne!(ImpersonateLoggedOnUser(low.as_raw_handle()), 0);
                // Between two connections the server makes the next one.
                let mut tries = 0;
                loop {
                    match std::fs::File::open(&name).map(drop).map_err(|e| e.kind()) {
                        Err(kind)
                            if kind != std::io::ErrorKind::PermissionDenied && tries < 100 =>
                        {
                            tries += 1;
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                        opened => break opened,
                    }
                }
            });
            asked.join().unwrap()
        };
        assert_eq!(read(name), Err(std::io::ErrorKind::PermissionDenied));
        assert_eq!(read(apps), Ok(()));
    }

    #[cfg(windows)]
    #[test]
    fn windows_pipe_roundtrip() {
        use std::io::{BufRead, BufReader, Write};
        let name = test_pipe_name();
        let ipc = ShellIpc::with_pipe_name(Settings::default(), &name);

        let mut file = connect(&name);
        let mut reader = BufReader::new(file.try_clone().unwrap());

        // Snapshot on connect: default Vietnamese/telex.
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["type"], "settings");
        assert_eq!(value["mode"], "v");
        assert_eq!(value["method"], "telex");
        assert_eq!(ipc.tip_active(), None);

        // The host says hello, then that its text has the focus.
        file.write_all(
            concat!(
                r#"{"type":"tip_activation","schema_version":"1.0.0","pid":7,"active":true,"profile_langid":1066}"#,
                "\n",
                r#"{"type":"tip_focus","schema_version":"1.7.0","pid":7,"tid":8,"seq":1,"owns":true}"#,
                "\n",
            )
            .as_bytes(),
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

        // A new shortcut brings the settings and then the table.
        let entry = |trigger: &str| crate::settings::ShortcutEntry {
            trigger: trigger.into(),
            replacement: "không".into(),
        };
        ipc.publish_settings(Settings {
            shortcuts_enabled: true,
            shortcuts: vec![entry("ko")],
            ..Settings::default()
        })
        .unwrap();
        for kind in ["settings", "shortcuts"] {
            line.clear();
            reader.read_line(&mut line).unwrap();
            let value: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(value["type"], kind);
        }
        assert!(line.contains(r#"["ko","không"]"#), "{line}");

        // Own words follow as a line of their own.
        ipc.publish_words(Arc::new(PrivateWords::from_words(
            [1, 2],
            [("as", easykey_engine::private::WordRule::Keep)],
        )));
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert_eq!(
            line.trim_end(),
            words_wire_line(&ipc.shared.words.lock().unwrap().1)
        );

        // A word taken back comes in on a short connection, the way the
        // TIP sends it: write, flush until read, close.
        let (sender, restored) = std::sync::mpsc::channel();
        ipc.on_restored(move |word| {
            let _ = sender.send(word);
        });
        let mut short = connect(&name);
        writeln!(
            short,
            r#"{{"type":"word_restored","schema_version":"1.3.0","word":"banr"}}"#
        )
        .unwrap();
        short.sync_all().unwrap();
        drop(short);
        assert_eq!(
            restored.recv_timeout(std::time::Duration::from_secs(5)),
            Ok("banr".to_string())
        );
        assert!(ipc.tip_owns(7) && !ipc.tip_owns(8));

        // The host goes away without a word.
        let (sender, active) = std::sync::mpsc::channel();
        ipc.on_tip_focus(move |tip, _| {
            let _ = sender.send(tip);
        });
        drop((reader, file));
        assert_eq!(
            active.recv_timeout(std::time::Duration::from_secs(5)),
            Ok(Some(false))
        );
    }
}
