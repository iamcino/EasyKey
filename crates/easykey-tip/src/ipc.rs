//! IPC schema. Versioned JSON messages over the
//! per-user named pipe `\\.\pipe\EasyKey2.<user-sid>` (architecture §6).
//! The schema file is `docs/ipc-schema.json`; these are the generated
//! contract the hook, the UI and the private dictionary build against.
//! Breaking changes bump the major number of `IPC_SCHEMA_VERSION`.

use serde::{Deserialize, Serialize};

pub const IPC_SCHEMA_VERSION: &str = "1.1.0";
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
    #[serde(default = "raw_password_default")]
    pub raw_password: bool,
}

fn raw_password_default() -> bool {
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
        }
    }
}

/// Keyed-hash private-dictionary snapshot for TIPs (architecture §6.3).
/// Never carries plaintext words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrivateDictSnapshot {
    pub schema_version: String,
    pub key_id: String,
    /// (siphash24 hex, kind) pairs; kind: keep | expand | block.
    pub entries: Vec<(String, String)>,
}

/// TIP -> shell activation report (architecture §2 path selection).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TipActivation {
    pub schema_version: String,
    pub pid: u32,
    pub active: bool,
    pub profile_langid: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcMessage {
    Settings(SettingsSnapshot),
    PrivateDict(PrivateDictSnapshot),
    TipActivation(TipActivation),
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

/// Latest settings pushed by the shell, shared between the pipe client
/// thread (writer) and every Session in this host process (readers).
/// `None` until the shell first connects: Sessions then keep the
/// default Context plus the registry kill switch, as before IPC.
#[derive(Clone, Default)]
pub struct SettingsFeed {
    inner: std::sync::Arc<std::sync::Mutex<Option<SettingsSnapshot>>>,
}

impl SettingsFeed {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn latest(&self) -> Option<SettingsSnapshot> {
        self.inner.lock().ok().and_then(|g| g.clone())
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

#[cfg(windows)]
mod client {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::Once;

    static STARTED: Once = Once::new();

    /// Start the per-process pipe client exactly once. It reconnects
    /// with backoff forever: the shell may start after the host, and a
    /// shell restart must re-push settings without a host restart.
    pub fn spawn(feed: SettingsFeed) {
        STARTED.call_once(|| {
            let _ = std::thread::Builder::new()
                .name("easykey2-tip-ipc".into())
                .spawn(move || run(feed));
        });
    }

    fn log(line: &str) {
        // Best-effort receipt log so a test can prove the TIP, not the
        // hook, received a snapshot. Never on the key path, never
        // allowed to fail the host.
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            let path = std::path::Path::new(&dir)
                .join("EasyKey2")
                .join("tip-ipc.log");
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(f, "pid={} {line}", std::process::id());
            }
        }
    }

    fn run(feed: SettingsFeed) {
        loop {
            match connect_once(&feed) {
                Ok(()) => log("pipe closed by shell; reconnecting"),
                Err(e) => log(&format!("pipe connect/read failed: {e}; retrying")),
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }

    fn connect_once(feed: &SettingsFeed) -> std::io::Result<()> {
        let sid = current_user_sid().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "current user SID unavailable")
        })?;
        let name = pipe_name_for_sid(&sid);
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&name)?;
        log(&format!("connected {name}"));
        // Report activation so the shell selector idles its hook while
        // this TIP owns composition (R-ARCH-2, no double composition).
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
        let reader = BufReader::new(file);
        for line in reader.lines() {
            let line = line?;
            match decode(line.trim()) {
                Ok(IpcMessage::Settings(s)) => {
                    let desc = format!(
                        "settings method={} mode={} code_table={} enabled={} pass_through={}",
                        s.method, s.mode, s.code_table, s.enabled, s.pass_through
                    );
                    if feed.store(s) {
                        log(&format!("applied {desc}"));
                    } else {
                        log(&format!("ignored (unusable or unchanged) {desc}"));
                    }
                }
                Ok(_) => {}
                Err(e) => log(&format!("ignored undecodable line: {e}")),
            }
        }
        Ok(())
    }

    /// String SID of the current process token user.
    pub fn current_user_sid() -> Option<String> {
        use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
        use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
        use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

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
            let mut text = windows::core::PWSTR::null();
            ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
            let sid = text.to_string().ok();
            let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(
                text.as_ptr() as *mut core::ffi::c_void
            )));
            sid
        }
    }
}

#[cfg(windows)]
pub use client::spawn as spawn_pipe_client;

#[cfg(test)]
mod tests {
    use super::*;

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
