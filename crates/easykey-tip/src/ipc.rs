//! IPC schema. Versioned JSON messages over the
//! per-user named pipe `\\.\pipe\EasyKey2.<user-sid>` (architecture §6).
//! The schema file is `docs/ipc-schema.json`; these are the generated
//! contract the hook, the UI and the private dictionary build against.
//! Breaking changes bump the major number of `IPC_SCHEMA_VERSION`.

use easykey_engine::private::{PrivateWords, WordRule};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub const IPC_SCHEMA_VERSION: &str = "1.7.0";
pub const IPC_PIPE_PREFIX: &str = r"\\.\pipe\EasyKey2.";

/// Settings snapshot the shell (single writer) pushes to TIPs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingsSnapshot {
    pub schema_version: String,
    pub enabled: bool,
    pub method: String, // telex | vni | simple-telex
    pub mode: String,   // v | ev | e
    pub free_mark: bool,
    pub smart_typing: bool,
    pub modern_marks: bool,
    pub code_table: String,
    pub pass_through: bool,
    /// Added in 1.1.0. A 1.0 shell does not send it: stay raw.
    #[serde(default = "on")]
    pub raw_password: bool,
    /// Added in 1.2.0. The next word may correct the one before it.
    #[serde(default = "on")]
    pub correct_previous: bool,
    /// Added in 1.2.0. Report words taken back with Esc.
    #[serde(default)]
    pub learn_corrections: bool,
    /// Added in 1.3.0, all of them typing options of the engine `Context`.
    #[serde(default = "on")]
    pub esc_restore: bool,
    #[serde(default)]
    pub quick_typing: bool,
    #[serde(default)]
    pub first_consonants: bool,
    #[serde(default)]
    pub last_consonants: bool,
    #[serde(default)]
    pub sentence_caps: bool,
    #[serde(default)]
    pub match_shortcut_case: bool,
    #[serde(default)]
    pub shortcuts_in_english: bool,
    /// Added in 1.5.0. The shell runs as administrator, so its hook also
    /// sees keys typed into elevated windows.
    #[serde(default)]
    pub elevated: bool,
}

fn on() -> bool {
    true
}

impl Default for SettingsSnapshot {
    fn default() -> Self {
        SettingsSnapshot {
            schema_version: IPC_SCHEMA_VERSION.into(),
            enabled: true,
            method: "telex".into(),
            mode: "v".into(),
            free_mark: false,
            smart_typing: true,
            modern_marks: false,
            code_table: "unicode".into(),
            pass_through: false,
            raw_password: true,
            correct_previous: true,
            learn_corrections: false,
            esc_restore: true,
            quick_typing: false,
            first_consonants: false,
            last_consonants: false,
            sentence_caps: false,
            match_shortcut_case: false,
            shortcuts_in_english: false,
            elevated: false,
        }
    }
}

/// Keyed-hash snapshot of the user's own words (architecture §6.3). Never
/// carries plaintext words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrivateDictSnapshot {
    pub schema_version: String,
    /// Hash key of this shell run, 32 hex digits.
    pub key: String,
    /// (siphash24 hex, kind) pairs; kind: keep | vi | en | lean.
    pub entries: Vec<(String, String)>,
}

impl PrivateDictSnapshot {
    /// `None` on another major or a bad key. An entry of an unknown kind
    /// is left out.
    pub fn to_words(&self) -> Option<PrivateWords> {
        if !version_compatible(&self.schema_version) || !self.key.is_ascii() {
            return None;
        }
        let hex = |text: &str| u64::from_str_radix(text, 16).ok();
        let key = [hex(self.key.get(..16)?)?, hex(self.key.get(16..32)?)?];
        let entries = self
            .entries
            .iter()
            .filter_map(|(hash, kind)| Some((hex(hash)?, WordRule::parse_wire(kind)?)))
            .collect();
        Some(PrivateWords::from_hashes(key, entries))
    }
}

/// The user's shortcut table, empty while shortcuts are off (since 1.3.0).
/// Plain text: the text service has to type the replacement itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShortcutsSnapshot {
    pub schema_version: String,
    /// (trigger, replacement) pairs.
    pub entries: Vec<(String, String)>,
}

/// TIP -> shell, only while `learn_corrections` is on: the user took this
/// word back with Esc. Never sent from a password field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordRestored {
    pub schema_version: String,
    pub word: String,
}

/// TIP -> shell activation report (architecture §2 path selection).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TipActivation {
    pub schema_version: String,
    pub pid: u32,
    pub active: bool,
    pub profile_langid: u16,
}

/// TIP -> shell: the text this thread's TIP can write to gained or lost
/// the focus. The hook stays away while one has it (R-ARCH-2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TipFocus {
    pub schema_version: String,
    pub pid: u32,
    pub tid: u32,
    /// Grows with every report of this process.
    pub seq: u64,
    pub owns: bool,
    /// EasyKey is the keyboard chosen for the thread. Since 1.7.0.
    pub chosen: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcMessage {
    Settings(SettingsSnapshot),
    PrivateDict(PrivateDictSnapshot),
    Shortcuts(ShortcutsSnapshot),
    TipActivation(TipActivation),
    TipFocus(TipFocus),
    WordRestored(WordRestored),
    Ping { schema_version: String },
}

pub fn encode(msg: &IpcMessage) -> Result<String, serde_json::Error> {
    serde_json::to_string(msg)
}

pub fn decode(line: &str) -> Result<IpcMessage, serde_json::Error> {
    serde_json::from_str(line)
}

/// Major-version gate: a peer on another major is refused, never guessed.
pub fn version_compatible(peer: &str) -> bool {
    peer.split('.').next() == IPC_SCHEMA_VERSION.split('.').next()
}

/// Per-user pipe name for a SID string (`S-1-5-21-...`).
pub fn pipe_name_for_sid(sid: &str) -> String {
    format!("{IPC_PIPE_PREFIX}{sid}")
}

/// The pipe for Store apps and other sandboxes beside [`pipe_name_for_sid`].
/// It carries no words and no shortcuts.
pub fn sandbox_pipe_name(pipe_name: &str) -> String {
    format!("{pipe_name}.apps")
}

/// A snapshot is usable only on a compatible major with known wire
/// values. Unknown values are refused, never guessed.
pub fn snapshot_usable(s: &SettingsSnapshot) -> bool {
    version_compatible(&s.schema_version)
        && matches!(s.method.as_str(), "telex" | "vni" | "simple-telex")
        && matches!(s.mode.as_str(), "v" | "ev" | "e")
        && matches!(
            s.code_table.as_str(),
            "unicode" | "tcvn3" | "vni-windows" | "unicode-combining"
        )
}

type ShortcutTable = Arc<Vec<(String, String)>>;

/// Latest settings pushed by the shell, shared between the pipe client
/// thread (writer) and every Session in this host process (readers).
/// `None` until the shell first connects: Sessions then keep the
/// default Context plus the registry kill switch, as before IPC.
#[derive(Clone, Default)]
pub struct SettingsFeed {
    inner: Arc<Mutex<Option<SettingsSnapshot>>>,
    words: Arc<Mutex<Arc<PrivateWords>>>,
    shortcuts: Arc<Mutex<ShortcutTable>>,
    refused: Arc<AtomicBool>,
}

impl SettingsFeed {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn latest(&self) -> Option<SettingsSnapshot> {
        self.inner.lock().ok().and_then(|g| g.clone())
    }

    /// Windows does not let this process open the pipe: a Store app or
    /// another sandbox. The shell cannot be heard here, nor told that this
    /// TIP types, so the hook does the typing and the TIP stands aside.
    pub fn refused(&self) -> bool {
        self.refused.load(Ordering::SeqCst)
    }

    /// The user's own words; empty until the shell sends some.
    pub fn words(&self) -> Arc<PrivateWords> {
        self.words.lock().map(|w| w.clone()).unwrap_or_default()
    }

    pub fn store_words(&self, words: PrivateWords) {
        if let Ok(mut guard) = self.words.lock() {
            *guard = Arc::new(words);
        }
    }

    /// The shortcut table; empty until the shell sends one.
    pub fn shortcuts(&self) -> ShortcutTable {
        self.shortcuts.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn store_shortcuts(&self, entries: Vec<(String, String)>) {
        if let Ok(mut guard) = self.shortcuts.lock() {
            *guard = Arc::new(entries);
        }
    }

    /// Store a pushed snapshot. Returns true when it was usable and
    /// actually changed the feed.
    pub fn store(&self, s: SettingsSnapshot) -> bool {
        if !snapshot_usable(&s) {
            return false;
        }
        match self.inner.lock() {
            Ok(mut g) if g.as_ref() != Some(&s) => {
                *g = Some(s);
                true
            }
            _ => false,
        }
    }
}

/// When to look for the shell again. Twice a second for as long as someone
/// uses the app and a little longer. The apps left open behind it, dozens of
/// them, look rarely: without the shell each would wake the processor twice a
/// second for nothing.
#[cfg_attr(not(windows), allow(dead_code))]
struct Retry {
    connected: AtomicBool,
    /// Has the app been used since the last look?
    used: Mutex<bool>,
    told: Condvar,
    /// Looks since then.
    looks: AtomicU32,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Retry {
    const SOON: Duration = Duration::from_millis(500);
    const RARELY: Duration = Duration::from_secs(15);
    /// How often in a row at the quick pace: ten seconds.
    const QUICK_LOOKS: u32 = 20;

    const fn new() -> Self {
        Retry {
            connected: AtomicBool::new(false),
            used: Mutex::new(false),
            told: Condvar::new(),
            looks: AtomicU32::new(0),
        }
    }

    fn connected(&self) {
        self.connected.store(true, Ordering::Relaxed);
        self.looks.store(0, Ordering::Relaxed);
    }

    fn lost(&self) {
        self.connected.store(false, Ordering::Relaxed);
    }

    fn in_use(&self) {
        if self.connected.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut used) = self.used.lock() {
            *used = true;
            self.told.notify_one();
        }
    }

    fn wait(&self) {
        std::thread::sleep(Self::SOON);
        let quick = self.looks.fetch_add(1, Ordering::Relaxed) < Self::QUICK_LOOKS;
        let Ok(mut used) = self.used.lock() else {
            return;
        };
        if !quick {
            used = match self
                .told
                .wait_timeout_while(used, Self::RARELY, |used| !*used)
            {
                Ok((used, _)) => used,
                Err(_) => return,
            };
        }
        if std::mem::take(&mut *used) {
            self.looks.store(0, Ordering::Relaxed);
        }
    }
}

#[cfg(windows)]
mod client {
    use super::*;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::sync::atomic::AtomicU64;
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Once, OnceLock};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL, HMODULE};
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
    };
    use windows::Win32::Security::{
        GetAce, GetSidSubAuthority, GetTokenInformation, IsWellKnownSid, TokenUser,
        WinBuiltinAdministratorsSid, ACL, LABEL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
        PSECURITY_DESCRIPTOR, PSID, SYSTEM_MANDATORY_LABEL_ACE, TOKEN_QUERY, TOKEN_USER,
    };
    use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
    use windows::Win32::System::LibraryLoader::{
        GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// The type of an entry that is an integrity label, and the level of an
    /// ordinary program.
    const SYSTEM_MANDATORY_LABEL_ACE_TYPE: u8 = 0x11;
    const MEDIUM: u32 = 0x2000;

    static STARTED: Once = Once::new();
    /// What each thread of this process last said about its focus.
    static FOCUS: Mutex<Option<HashMap<u32, (bool, bool)>>> = Mutex::new(None);
    static FOCUS_SEQ: AtomicU64 = AtomicU64::new(1);

    /// Someone is typing or moving about in this app. Costs next to nothing
    /// while the shell is there.
    pub fn in_use() {
        RETRY.in_use();
    }

    static RETRY: Retry = Retry::new();

    /// Start the per-process pipe client exactly once. It reconnects
    /// with backoff forever: the shell may start after the host, and a
    /// shell restart must re-push settings without a host restart.
    pub fn spawn(feed: SettingsFeed) {
        STARTED.call_once(|| {
            start_thread("easykey-tip-ipc", move || run(feed));
        });
    }

    /// The threads run as long as the process. COM unloads this DLL when it
    /// is done with it, whatever `DllCanUnloadNow` says: so it is pinned, or
    /// they would be left without their code. On ARM64 this is the DLL of the
    /// build in use, which the small one before it never lets go either.
    pub(super) fn start_thread(name: &str, work: impl FnOnce() + Send + 'static) -> bool {
        let mut module = HMODULE::default();
        // SAFETY: the address of this function is one inside the module.
        let pinned = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
                PCWSTR(spawn as *const () as *const u16),
                &mut module,
            )
        };
        let thread = std::thread::Builder::new().name(name.into());
        pinned.is_ok() && thread.spawn(work).is_ok()
    }

    /// Something the host did not let the TIP do. Says what, never which text.
    /// The first few times only: the caller is waiting.
    pub fn trouble(what: &str, code: i32) {
        static SAID: AtomicU64 = AtomicU64::new(0);
        if SAID.fetch_add(1, Ordering::Relaxed) < 20 {
            log(&format!("trouble: {what} code={code:#010x}"));
        }
    }

    const LOG_LIMIT: usize = 256 * 1024;

    /// Once for each `kind`: a change of the mode reaches every open app, and
    /// with a line of each the log would hold nothing else.
    fn log_once(kind: &str, line: &str) {
        static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let news = SAID.lock().is_ok_and(|mut said| {
            let news = !said.iter().any(|old| old == kind);
            if news {
                said.push(kind.into());
            }
            news
        });
        if news {
            log(line);
        }
    }

    fn log(line: &str) {
        // Best-effort receipt log so a test can prove the TIP, not the
        // hook, received a snapshot. Never on the key path, never
        // allowed to fail the host.
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            let path = std::path::Path::new(&dir)
                .join("EasyKey")
                .join("tip-ipc.log");
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            log_to(&path, &format!("pid={} {line}\n", std::process::id()));
        }
    }

    pub(super) fn log_to(path: &std::path::Path, line: &str) {
        // Every app writes here, some of them for days.
        let mut kept = String::new();
        if std::fs::metadata(path).is_ok_and(|file| file.len() > LOG_LIMIT as u64) {
            // Only one app gets to move it, and starts the next one.
            let full = path.with_extension(format!("{}.old", std::process::id()));
            if std::fs::rename(path, &full).is_ok() {
                let old = std::fs::read(&full).unwrap_or_default();
                kept = troubles(&String::from_utf8_lossy(&old));
                let _ = std::fs::remove_file(&full);
            }
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            // In one piece, or the lines of two apps mix.
            let _ = f.write_all((kept + line).as_bytes());
        }
    }

    /// What a full log leaves to the next one: the newest lines about trouble.
    fn troubles(log: &str) -> String {
        let mut room = LOG_LIMIT / 4;
        let mut lines: Vec<&str> = log
            .lines()
            .rev()
            .filter(|line| line.contains(" trouble: "))
            .take_while(|line| {
                let fits = line.len() < room;
                room = room.saturating_sub(line.len() + 1);
                fits
            })
            .collect();
        lines.reverse();
        lines.iter().flat_map(|line| [line, "\n"]).collect()
    }

    fn run(feed: SettingsFeed) {
        let mut last = String::new();
        loop {
            let attempt = connect_once(&feed);
            RETRY.lost();
            match attempt {
                Ok(()) => {
                    log("pipe closed by shell; reconnecting");
                    last.clear();
                }
                Err(e) => {
                    let refused = e.kind() == std::io::ErrorKind::PermissionDenied;
                    feed.refused.store(refused, Ordering::SeqCst);
                    let failure = format!("pipe connect/read failed: {e}; retrying");
                    if failure != last {
                        log(&failure);
                        last = failure;
                    }
                }
            }
            RETRY.wait();
        }
    }

    fn connect_once(feed: &SettingsFeed) -> std::io::Result<()> {
        let sid = current_user_sid().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "current user SID unavailable")
        })?;
        let (file, name) = open_pipe(&sid)?;
        feed.refused.store(false, Ordering::SeqCst);
        RETRY.connected();
        log(&format!("connected {name}"));
        // Say which process this is: when the connection ends, so does what
        // its threads said about the focus.
        let mut writer = file.try_clone()?;
        let activation = IpcMessage::TipActivation(TipActivation {
            schema_version: IPC_SCHEMA_VERSION.into(),
            pid: std::process::id(),
            active: true,
            profile_langid: crate::LANGID_VI_VN,
        });
        if let Ok(line) = encode(&activation) {
            let _ = writeln!(writer, "{line}");
            let _ = writer.flush();
        }
        // A shell that has just started knows nothing of the focus yet.
        let owning: Vec<u32> = FOCUS.lock().map_or(Vec::new(), |focus| {
            let threads = focus.iter().flatten();
            threads
                .filter(|(_, (owns, _))| *owns)
                .map(|(t, _)| *t)
                .collect()
        });
        for tid in owning {
            send_focus(tid, true, true);
        }
        let reader = BufReader::new(file);
        for line in reader.lines() {
            let line = line?;
            match decode(line.trim()) {
                Ok(IpcMessage::Settings(s)) => {
                    let usable = snapshot_usable(&s);
                    let desc =
                        format!(
                        "{} settings method={} mode={} code_table={} enabled={} pass_through={}",
                        if usable { "applied" } else { "ignored (unusable)" },
                        s.method,
                        s.mode,
                        s.code_table,
                        s.enabled,
                        s.pass_through
                    );
                    feed.store(s);
                    log_once(&desc, &desc);
                }
                Ok(IpcMessage::PrivateDict(d)) => {
                    // Counts only: no word and no hash in the log.
                    match d.to_words() {
                        Some(words) => {
                            let count = words.entries().len();
                            log_once("own words", &format!("applied {count} own words"));
                            feed.store_words(words);
                        }
                        None => log("ignored own words (unusable)"),
                    }
                }
                Ok(IpcMessage::Shortcuts(s)) if version_compatible(&s.schema_version) => {
                    // The count only, never the text.
                    let count = s.entries.len();
                    log_once("shortcuts", &format!("applied {count} shortcuts"));
                    feed.store_shortcuts(s.entries);
                }
                Ok(_) => {}
                Err(e) => log(&format!("ignored undecodable line: {e}")),
            }
        }
        Ok(())
    }

    /// Tell the shell about a word taken back with Esc.
    pub fn report_restored(word: String) {
        send(IpcMessage::WordRestored(WordRestored {
            schema_version: IPC_SCHEMA_VERSION.into(),
            word,
        }));
    }

    /// Tell the shell whether the text of the calling thread's TIP has the
    /// focus, if that is news.
    pub fn report_focus(owns: bool, chosen: bool, context_flags: Option<u32>) {
        let tid = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        let news = FOCUS.lock().is_ok_and(|mut focus| {
            let last = focus.get_or_insert_default().insert(tid, (owns, chosen));
            last != Some((owns, chosen))
        });
        in_use();
        if news {
            // Each kind of box once, or the log grows with every click.
            let line = format!("focus owns={owns} context={context_flags:x?}");
            log_once(&line, &line);
            send_focus(tid, owns, chosen);
        }
    }

    /// EasyKey is the keyboard chosen for this thread, under `langid` now.
    /// Always told: who owns the text has not changed.
    pub fn report_language(owns: bool, langid: u16) {
        let line = format!("chosen under {langid:#06x}");
        log_once(&line, &line);
        let tid = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        if let Ok(mut focus) = FOCUS.lock() {
            focus.get_or_insert_default().insert(tid, (owns, true));
        }
        send_focus(tid, owns, true);
    }

    fn send_focus(tid: u32, owns: bool, chosen: bool) {
        send(IpcMessage::TipFocus(TipFocus {
            schema_version: IPC_SCHEMA_VERSION.into(),
            pid: std::process::id(),
            tid,
            seq: FOCUS_SEQ.fetch_add(1, Ordering::SeqCst),
            owns,
            chosen,
        }));
    }

    /// Send from a thread of its own, in order; the host never waits.
    fn send(message: IpcMessage) {
        static OUT: OnceLock<Option<Sender<IpcMessage>>> = OnceLock::new();
        let out = OUT.get_or_init(|| {
            let (sender, messages) = channel::<IpcMessage>();
            start_thread("easykey-tip-send", move || {
                for message in messages {
                    let _ = send_now(&message);
                }
            })
            .then_some(sender)
        });
        if let Some(out) = out {
            let _ = out.send(message);
        }
    }

    /// The shell's pipe, or the one for sandboxes where Windows refuses it
    /// or someone else has taken its name.
    fn open_pipe(sid: &str) -> std::io::Result<(std::fs::File, String)> {
        let name = pipe_name_for_sid(sid);
        match open_checked(&name, sid, true) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                let name = sandbox_pipe_name(&name);
                Ok((open_checked(&name, sid, false)?, name))
            }
            opened => Ok((opened?, name)),
        }
    }

    pub(super) fn open_checked(
        name: &str,
        sid: &str,
        labelled: bool,
    ) -> std::io::Result<std::fs::File> {
        // Everything but adding instances of the pipe, which only the shell
        // may do: read and write, attributes, synchronize.
        const TALK: u32 = 0x0012_019B;
        let file = std::fs::OpenOptions::new()
            .access_mode(TALK)
            // Who serves it may ask who this is, and not act as them.
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(name)?;
        if !is_the_shells(&file, sid, labelled) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("{name} is not the shell's"),
            ));
        }
        Ok(file)
    }

    /// Did the shell of this user make the pipe? Any program can take the name
    /// while the shell is not there. Windows lets none name another owner, or
    /// a label above its own. This asks the pipe and not its process, which a
    /// sandbox may not look at.
    ///
    /// `labelled`: it must have the label that the shell gives its main pipe.
    /// The one for sandboxes has a low label, as their own pipes would.
    fn is_the_shells(pipe: &std::fs::File, sid: &str, labelled: bool) -> bool {
        let mut owner = PSID::default();
        let mut labels: *mut ACL = std::ptr::null_mut();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `owner` and `labels` point into `descriptor`, which is freed
        // last. An entry of this type holds its SID from `SidStart` on.
        unsafe {
            let read = GetSecurityInfo(
                HANDLE(pipe.as_raw_handle()),
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION,
                Some(&mut owner),
                None,
                None,
                Some(&mut labels),
                Some(&mut descriptor),
            );
            if read.is_err() {
                return false;
            }
            // What an administrator's program makes is the administrators'.
            let owned = sid_text(owner).as_deref() == Some(sid)
                || IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool();
            let mut entry = std::ptr::null_mut();
            let level = (!labels.is_null() && GetAce(labels, 0, &mut entry).is_ok())
                .then(|| &*entry.cast::<SYSTEM_MANDATORY_LABEL_ACE>())
                .filter(|label| label.Header.AceType == SYSTEM_MANDATORY_LABEL_ACE_TYPE)
                .map(|label| *GetSidSubAuthority(PSID((&raw const label.SidStart) as _), 0));
            let _ = LocalFree(Some(HLOCAL(descriptor.0)));
            owned && (!labelled || level.is_some_and(|level| level >= MEDIUM))
        }
    }

    /// One message on a connection of its own: the main one is synchronous
    /// and always inside a read, so a write there would wait for the
    /// shell's next message.
    fn send_now(message: &IpcMessage) -> std::io::Result<()> {
        const ERROR_PIPE_BUSY: i32 = 231;
        let Some(sid) = current_user_sid() else {
            return Ok(());
        };
        let line = encode(message)?;
        let mut tries = 0;
        let mut pipe = loop {
            match open_pipe(&sid).map(|(pipe, _)| pipe) {
                // Between two connections the shell opens the next instance.
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && tries < 100 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(5));
                }
                opened => break opened?,
            }
        };
        writeln!(pipe, "{line}")?;
        // Returns once the shell has read it; closing earlier could drop it.
        pipe.sync_all()
    }

    /// String SID of the current process token user.
    pub fn current_user_sid() -> Option<String> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
            let mut needed = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
            if needed == 0 {
                let _ = CloseHandle(token);
                return None;
            }
            let mut buf = vec![0u8; needed as usize];
            let ok = GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
                needed,
                &mut needed,
            )
            .is_ok();
            let _ = CloseHandle(token);
            if !ok {
                return None;
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            sid_text(user.User.Sid)
        }
    }

    unsafe fn sid_text(sid: PSID) -> Option<String> {
        let mut text = windows::core::PWSTR::null();
        ConvertSidToStringSidW(sid, &mut text).ok()?;
        let sid = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.as_ptr() as *mut core::ffi::c_void)));
        sid
    }
}

#[cfg(windows)]
pub use client::{
    in_use, report_focus, report_language, report_restored, spawn as spawn_pipe_client,
    trouble as report_trouble,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_thread_starts_once_its_code_is_sure_to_stay() {
        let (done, ran) = std::sync::mpsc::channel();
        assert!(client::start_thread("test", move || done.send(()).unwrap()));
        assert!(ran.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn a_full_log_leaves_its_trouble_to_the_next() {
        let folder = std::env::temp_dir().join(format!("easykey-log-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("tip-ipc.log");
        let usual = "pid=7 applied settings method=telex mode=v\n".repeat(7_000);
        let trouble = "pid=8 trouble: text not written code=0x80004005\n";
        std::fs::write(&path, format!("{usual}{trouble}")).unwrap();
        client::log_to(&path, "pid=9 connected\n");
        let next = std::fs::read_to_string(&path).unwrap();
        assert_eq!(next, format!("{trouble}pid=9 connected\n"));

        // And no more of it than leaves room for what comes.
        let many: String = (0..9_000)
            .map(|n| format!("pid={n} trouble: text not written\n"))
            .collect();
        std::fs::write(&path, many).unwrap();
        client::log_to(&path, "pid=9 connected\n");
        let next = std::fs::read_to_string(&path).unwrap();
        assert!((60_000..70_000).contains(&next.len()), "{}", next.len());
        assert!(next.ends_with("pid=8999 trouble: text not written\npid=9 connected\n"));
        assert!(next.starts_with("pid="));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// The label is what the shell gives the pipe since 2.0, and what one
    /// gives it that wants no reader below it either.
    #[cfg(windows)]
    #[test]
    fn only_a_pipe_of_the_shell_is_believed() {
        use std::os::windows::io::{FromRawHandle, OwnedHandle};
        use windows::core::HSTRING;
        use windows::Win32::Foundation::{LocalFree, HLOCAL};
        use windows::Win32::Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        };
        use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
        use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
        use windows::Win32::System::Pipes::{CreateNamedPipeW, PIPE_TYPE_BYTE};

        let sid = client::current_user_sid().unwrap();
        let believed = |label: &str, owner: &str, labelled: bool| {
            let name = format!(r"\\.\pipe\EasyKey2.test-tip-{}", std::process::id());
            // Of an elevated test the administrators would be the owner.
            let rights = HSTRING::from(format!("O:{sid}D:(A;;GA;;;{sid}){label}"));
            let mut descriptor = PSECURITY_DESCRIPTOR::default();
            // SAFETY: plain calls with locals that outlive them.
            let _pipe = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    &rights,
                    SDDL_REVISION_1,
                    &mut descriptor,
                    None,
                )
                .unwrap();
                let attributes = SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: descriptor.0,
                    bInheritHandle: false.into(),
                };
                let pipe = CreateNamedPipeW(
                    &HSTRING::from(&name),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE,
                    1,
                    0,
                    0,
                    0,
                    Some(&attributes),
                );
                let _ = LocalFree(Some(HLOCAL(descriptor.0)));
                OwnedHandle::from_raw_handle(pipe.0)
            };
            client::open_checked(&name, owner, labelled)
                .map(drop)
                .map_err(|e| e.kind())
        };
        let refused = Err(std::io::ErrorKind::PermissionDenied);
        for label in ["S:(ML;;NW;;;ME)", "S:(ML;;NWNR;;;ME)"] {
            assert_eq!(believed(label, &sid, true), Ok(()), "{label}");
            assert_eq!(believed(label, "S-1-5-21-1-2-3-1001", true), refused);
        }
        for label in ["", "S:(ML;;NW;;;LW)"] {
            assert_eq!(believed(label, &sid, true), refused, "{label}");
        }
        assert_eq!(believed("S:(ML;;NW;;;LW)", &sid, false), Ok(()));
    }

    #[test]
    fn an_app_left_alone_looks_for_the_shell_rarely() {
        let retry = std::sync::Arc::new(Retry::new());
        retry.looks.store(Retry::QUICK_LOOKS, Ordering::Relaxed);
        let (told, looked) = std::sync::mpsc::channel();
        let looking = retry.clone();
        std::thread::spawn(move || {
            looking.wait();
            let _ = told.send(());
        });
        let quick = Retry::SOON * 3;
        assert!(looked.recv_timeout(quick).is_err(), "it looked too soon");
        // One key, and it looks at once, and quickly from then on.
        retry.in_use();
        assert!(looked.recv_timeout(quick).is_ok(), "a key did not wake it");
        assert_eq!(retry.looks.load(Ordering::Relaxed), 0);
        retry.wait();
        assert_eq!(retry.looks.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn ipc_roundtrip_settings() {
        let m = IpcMessage::Settings(SettingsSnapshot::default());
        let s = encode(&m).unwrap();
        assert_eq!(decode(&s).unwrap(), m);
        assert!(s.contains(IPC_SCHEMA_VERSION));
    }

    #[test]
    fn settings_from_a_1_0_shell_keep_password_fields_raw() {
        let mut value = serde_json::to_value(IpcMessage::Settings(SettingsSnapshot {
            raw_password: false,
            ..SettingsSnapshot::default()
        }))
        .unwrap();
        value.as_object_mut().unwrap().remove("raw_password");
        match decode(&value.to_string()).unwrap() {
            IpcMessage::Settings(s) => assert!(s.raw_password),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn own_words_arrive_as_hashes() {
        let key = [0x0123_4567_89ab_cdef, 2];
        let words =
            PrivateWords::from_words(key, [("mask", WordRule::Keep), ("đắk", WordRule::Vi)]);
        let mut snapshot = PrivateDictSnapshot {
            schema_version: IPC_SCHEMA_VERSION.into(),
            key: format!("{:016x}{:016x}", key[0], key[1]),
            entries: words
                .entries()
                .iter()
                .map(|(hash, rule)| (format!("{hash:016x}"), rule.as_wire().into()))
                .collect(),
        };
        let line = encode(&IpcMessage::PrivateDict(snapshot.clone())).unwrap();
        assert!(!line.contains("mask") && !line.contains("đắk"));
        let IpcMessage::PrivateDict(back) = decode(&line).unwrap() else {
            panic!("{line}");
        };
        assert_eq!(back.to_words(), Some(words));

        snapshot.key = "short".into();
        assert_eq!(snapshot.to_words(), None);
        snapshot.schema_version = "2.0.0".into();
        assert_eq!(snapshot.to_words(), None);
    }

    #[test]
    fn ipc_version_gate() {
        assert!(version_compatible("1.9.9"));
        assert!(!version_compatible("2.0.0"));
        assert!(!version_compatible(""));
    }

    #[test]
    fn pipe_name_is_schema_shape() {
        assert_eq!(
            pipe_name_for_sid("S-1-5-21-1-2-3-1001"),
            r"\\.\pipe\EasyKey2.S-1-5-21-1-2-3-1001"
        );
    }

    #[test]
    fn feed_refuses_unusable_snapshots() {
        let feed = SettingsFeed::new();
        assert!(feed.latest().is_none());
        let good = SettingsSnapshot {
            method: "vni".into(),
            mode: "e".into(),
            ..SettingsSnapshot::default()
        };
        assert!(feed.store(good.clone()));
        assert_eq!(feed.latest(), Some(good.clone()));
        assert!(!feed.store(good), "unchanged snapshot is not a change");
        for bad in [
            SettingsSnapshot {
                schema_version: "2.0.0".into(),
                ..SettingsSnapshot::default()
            },
            SettingsSnapshot {
                method: "bogus".into(),
                ..SettingsSnapshot::default()
            },
            SettingsSnapshot {
                mode: "bogus".into(),
                ..SettingsSnapshot::default()
            },
            SettingsSnapshot {
                code_table: "bogus".into(),
                ..SettingsSnapshot::default()
            },
        ] {
            assert!(!feed.store(bad));
        }
        assert_eq!(feed.latest().unwrap().method, "vni");
    }
}
