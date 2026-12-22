//! EasyKey 2.0 TIP shell.
//!
//! COM server + language profile (`com`, Windows only).
//! composition: engine `Edit`s mapped onto one TSF composition range.
//! panic boundary + kill switch: every FFI entry runs inside
//! `guard`, a panic becomes pass-through, never crosses into the host
//! (R-PERF-2); `PassThrough`/`bad_versions` read at activation (R-UPD-4).
//! IPC schema (`ipc`).
//! Clean-room: written from docs/ + corpus only; 1.x source not opened.

#[cfg(windows)]
mod com;
pub mod ipc;

use easykey_engine::{CodeTable, Context, Engine, Key, Method, Mode, Revision, Surface};

pub const TIP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DISPLAY_NAME: &str = "EasyKey 2.0";
pub const LANGID_VI_VN: u16 = 0x042A;
pub const LANGID_EN_US: u16 = 0x0409;

/// Run `f` behind the panic boundary. On panic return `fallback`
/// (pass-through at every FFI entry) and latch the session dead so a
/// faulting TIP never keeps eating keys in the host process.
pub fn guard<T>(dead: &mut bool, fallback: T, f: impl FnOnce() -> T) -> T {
    if *dead {
        return fallback;
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => {
            *dead = true;
            fallback
        }
    }
}

/// Kill-switch decision read at activation (R-UPD-4): explicit
/// PassThrough flag, or this version listed in bad_versions.
pub fn kill_switch_active(pass_through_flag: bool, bad_versions: &[String]) -> bool {
    pass_through_flag || bad_versions.iter().any(|v| v == TIP_VERSION)
}

/// Does the host label this field as a secret (TSF input scopes)?
/// `IS_PASSWORD`, the numeric password and the three PIN scopes.
pub fn is_password_scope(scopes: &[i32]) -> bool {
    const IS_PASSWORD: i32 = 31;
    const NUMERIC_PASSWORD_TO_ALPHANUMERIC_PIN_SET: std::ops::RangeInclusive<i32> = 63..=66;
    scopes
        .iter()
        .any(|s| *s == IS_PASSWORD || NUMERIC_PASSWORD_TO_ALPHANUMERIC_PIN_SET.contains(s))
}

/// One composition session: feeds keys to the engine and tracks the
/// visible composition text so the COM layer can SetText the range.
pub struct Session {
    engine: Engine,
    ctx: Context,
    visible: String,
    pub dead: bool,
    pub pass_through: bool,
    /// Setting "Auto-raw in password fields" (default on).
    pub raw_password: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionAction {
    /// Key not eaten; host receives it untouched.
    PassThrough,
    /// Composition range must now show this text (still composing).
    Update(String),
    /// Composition finished with this final text; end the range.
    Commit(String),
    /// The same, and the committed text just before the range changes too.
    CommitAndRevise(String, Revision),
}

impl Session {
    pub fn new(ctx: Context, pass_through: bool) -> Self {
        Session {
            engine: Engine::new(ctx),
            ctx,
            visible: String::new(),
            dead: false,
            pass_through,
            raw_password: true,
        }
    }

    pub fn visible(&self) -> &str {
        &self.visible
    }

    /// Apply one shell settings snapshot received over the pipe into
    /// the engine Context. The registry kill switch always wins; a
    /// disabled or pass-through snapshot passes keys through. An
    /// unusable snapshot (bad major, unknown wire value) is refused
    /// whole and leaves the session untouched. Returns applied.
    pub fn apply_settings(&mut self, s: &ipc::SettingsSnapshot, kill_switch: bool) -> bool {
        if !ipc::snapshot_usable(s) {
            return false;
        }
        let method = match s.method.as_str() {
            "telex" => Method::Telex,
            "vni" => Method::Vni,
            "simple-telex" => Method::SimpleTelex,
            _ => return false,
        };
        let mode = match s.mode.as_str() {
            "v" => Mode::V,
            "ev" => Mode::Ev,
            "e" => Mode::E,
            _ => return false,
        };
        let code_table = match s.code_table.as_str() {
            "unicode" => CodeTable::Unicode,
            "tcvn3" => CodeTable::Tcvn3,
            "vni-windows" => CodeTable::VniWindows,
            "unicode-combining" => CodeTable::UnicodeCombining,
            _ => return false,
        };
        self.ctx = Context {
            method,
            mode,
            surface: Surface::Tsf,
            free_mark: s.free_mark,
            smart_typing: s.smart_typing,
            modern_marks: s.modern_marks,
            password: self.ctx.password,
            code_table,
            shortcuts_in_english: self.ctx.shortcuts_in_english,
            dictionary: true,
        };
        self.engine.set_context(self.ctx);
        self.pass_through = kill_switch || !s.enabled || s.pass_through;
        self.raw_password = s.raw_password;
        true
    }

    /// Forget the current word. The host ended the composition or the
    /// caret went elsewhere; text already in the document stays there.
    pub fn reset(&mut self) {
        self.engine = Engine::new(self.ctx);
        self.visible.clear();
    }

    pub fn feed(&mut self, key: Key) -> SessionAction {
        if self.pass_through || self.dead {
            return SessionAction::PassThrough;
        }
        let mut dead = self.dead;
        let action = guard(&mut dead, SessionAction::PassThrough, || {
            let mut edit = self.engine.feed(key);
            // The composition range holds the current word only.
            let revision = self.engine.take_revision();
            if let Some(revision) = &revision {
                edit.replace -= revision.before.chars().count();
                edit.insert.drain(..revision.after.len());
            }
            let keep = self.visible.chars().count().saturating_sub(edit.replace);
            let mut next: String = self.visible.chars().take(keep).collect();
            next.push_str(&edit.insert);
            if edit.commit {
                self.visible.clear();
                match revision {
                    Some(revision) => SessionAction::CommitAndRevise(next, revision),
                    None => SessionAction::Commit(next),
                }
            } else if next.is_empty() && edit.insert.is_empty() && edit.replace == 0 {
                SessionAction::PassThrough
            } else {
                self.visible = next.clone();
                SessionAction::Update(next)
            }
        });
        self.dead = dead;
        if self.dead {
            self.visible.clear();
        }
        action
    }

    /// Fault-injection hook for the acceptance test: the next feed
    /// panics inside the boundary and must degrade to pass-through.
    #[cfg(test)]
    fn feed_panicking(&mut self) -> SessionAction {
        let mut dead = self.dead;
        let a = guard(&mut dead, SessionAction::PassThrough, || {
            panic!("injected TIP fault");
        });
        self.dead = dead;
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_str(s: &mut Session, text: &str) -> SessionAction {
        let mut last = SessionAction::PassThrough;
        for c in text.chars() {
            last = s.feed(Key::Char(c));
        }
        last
    }

    #[test]
    fn compose_gate_tieengs() {
        let mut s = Session::new(Context::default(), false);
        assert_eq!(
            type_str(&mut s, "tieengs"),
            SessionAction::Update("tiếng".into())
        );
        // Boundary commits the composed word plus the space.
        assert_eq!(
            s.feed(Key::Char(' ')),
            SessionAction::Commit("tiếng ".into())
        );
    }

    #[test]
    fn secret_input_scopes_are_recognised() {
        for secret in [31, 63, 64, 65, 66] {
            assert!(is_password_scope(&[0, secret]), "{secret}");
        }
        // Default, user name, private browsing, maps, search.
        for plain in [0, 5, 50, 61, 62] {
            assert!(!is_password_scope(&[plain]), "{plain}");
        }
        assert!(!is_password_scope(&[]));
    }

    #[test]
    fn a_revision_is_split_from_the_composition() {
        let ctx = Context {
            mode: Mode::Ev,
            dictionary: true,
            ..Context::default()
        };
        let mut s = Session::new(ctx, false);
        assert_eq!(type_str(&mut s, "as "), SessionAction::Commit("á ".into()));
        assert_eq!(
            type_str(&mut s, "far "),
            SessionAction::CommitAndRevise(
                "far ".into(),
                Revision {
                    before: "á ".into(),
                    after: "as ".into(),
                }
            )
        );
    }

    #[test]
    fn reset_drops_the_old_word() {
        let mut s = Session::new(Context::default(), false);
        type_str(&mut s, "tieen");
        s.reset();
        assert_eq!(s.visible(), "");
        // The old letters neither come back nor take the new tone.
        assert_eq!(type_str(&mut s, "as"), SessionAction::Update("á".into()));
    }

    #[test]
    fn raw_password_setting_reaches_the_session() {
        let mut s = Session::new(Context::default(), false);
        assert!(s.raw_password, "raw until the shell says otherwise");
        let off = ipc::SettingsSnapshot {
            raw_password: false,
            ..ipc::SettingsSnapshot::default()
        };
        assert!(s.apply_settings(&off, false));
        assert!(!s.raw_password);
    }

    #[test]
    fn backspace_recomposes() {
        let mut s = Session::new(Context::default(), false);
        type_str(&mut s, "tieengs");
        let a = s.feed(Key::Back);
        assert!(matches!(a, SessionAction::Update(_)), "{a:?}");
    }

    #[test]
    fn panic_boundary_passes_through_and_latches() {
        let mut s = Session::new(Context::default(), false);
        type_str(&mut s, "tie");
        assert_eq!(s.feed_panicking(), SessionAction::PassThrough);
        assert!(s.dead);
        // Host keeps typing: every later key passes through untouched.
        assert_eq!(s.feed(Key::Char('a')), SessionAction::PassThrough);
        assert_eq!(s.feed(Key::Char(' ')), SessionAction::PassThrough);
    }

    #[test]
    fn ipc_snapshot_drives_session_method_and_mode() {
        // Default session is Telex/V; a VNI snapshot must reach the
        // engine: tie61ng1 composes only under VNI.
        let mut s = Session::new(Context::default(), false);
        let vni = ipc::SettingsSnapshot {
            method: "vni".into(),
            ..ipc::SettingsSnapshot::default()
        };
        assert!(s.apply_settings(&vni, false));
        assert_eq!(
            type_str(&mut s, "tie61ng1"),
            SessionAction::Update("tiếng".into())
        );
        assert_eq!(
            s.feed(Key::Char(' ')),
            SessionAction::Commit("tiếng ".into())
        );
        // Live flip to English mode: keys pass literally.
        let english = ipc::SettingsSnapshot {
            mode: "e".into(),
            ..ipc::SettingsSnapshot::default()
        };
        assert!(s.apply_settings(&english, false));
        assert_eq!(
            type_str(&mut s, "tieengs"),
            SessionAction::Update("tieengs".into())
        );
    }

    #[test]
    fn ipc_snapshot_pass_through_and_kill_switch_win() {
        let mut s = Session::new(Context::default(), false);
        let off = ipc::SettingsSnapshot {
            enabled: false,
            ..ipc::SettingsSnapshot::default()
        };
        assert!(s.apply_settings(&off, false));
        assert_eq!(s.feed(Key::Char('a')), SessionAction::PassThrough);
        let on = ipc::SettingsSnapshot::default();
        assert!(s.apply_settings(&on, true), "kill switch still applies");
        assert_eq!(s.feed(Key::Char('a')), SessionAction::PassThrough);
        assert!(s.apply_settings(&on, false));
        assert_eq!(
            type_str(&mut s, "tieengs"),
            SessionAction::Update("tiếng".into())
        );
    }

    #[test]
    fn ipc_bad_snapshot_refused_whole() {
        let mut s = Session::new(Context::default(), false);
        let bad = ipc::SettingsSnapshot {
            schema_version: "2.0.0".into(),
            method: "vni".into(),
            ..ipc::SettingsSnapshot::default()
        };
        assert!(!s.apply_settings(&bad, false));
        // Still Telex: the refused VNI snapshot changed nothing.
        assert_eq!(
            type_str(&mut s, "tieengs"),
            SessionAction::Update("tiếng".into())
        );
    }

    #[test]
    fn kill_switch_decision() {
        assert!(kill_switch_active(true, &[]));
        assert!(kill_switch_active(false, &[TIP_VERSION.to_string()]));
        assert!(!kill_switch_active(false, &["0.0.1".into()]));
        let mut s = Session::new(Context::default(), true);
        assert_eq!(s.feed(Key::Char('a')), SessionAction::PassThrough);
    }
}
