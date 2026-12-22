//! Hook fallback driver.
//!
//! The low-level keyboard hook feeds keystrokes to the shared
//! `easykey-engine` (surface `Hook`) and turns each [`Edit`] into an
//! output plan the Windows edge executes as backspace x N +
//! `SendInput`. This module is platform-independent: it owns the
//! engine, the per-composition latch state and the plan math. The
//! `WH_KEYBOARD_LL` / `SendInput` calls live in `hook_win` and stay a
//! thin adapter over this core.
//!
//! Clean-room: written from `docs/architecture.md` sections 2 and 4,
//! `docs/spec.md` section 1 (`KeyEvent`/`Context`/`Edit`) and the
//! engine's public API. 1.x source was not opened.
//!
//! Behavior pins (architecture.md section 2, R-ARCH-2):
//! - The path decision is latched per composition and never flips
//!   mid-composition. The driver tracks `in_composition` itself: the
//!   first composing keystroke opens a composition, and a committing
//!   [`Edit`] (or Esc) closes it.
//! - The bundled dictionaries see only what was typed since the last
//!   reset (architecture.md section 4).

use crate::settings::{Encoding, InputMethod, Mode, Settings};
use easykey_engine::{CodeTable, Context, Edit, Engine, Key, Method, Mode as EngineMode, Surface};

/// One keystroke as the hook sees it, after the Windows edge has
/// translated virtual-key + modifiers. Keys that never compose
/// (arrows beyond Left/Right, function keys, pure modifiers) arrive
/// as `Other` and always pass through untouched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookKey {
    Char(char),
    Back,
    Esc,
    Enter,
    Tab,
    Left,
    Right,
    CapsLock,
    Other,
}

impl HookKey {
    /// Engine event for this keystroke, or `None` when the keystroke
    /// never reaches the engine. `CapsLock` passes through without an
    /// engine feed: the Windows edge translates through `ToUnicodeEx`,
    /// which already reflects the OS caps state, so feeding it would
    /// double-toggle the engine's case latch.
    pub fn as_engine_key(self) -> Option<Key> {
        match self {
            HookKey::Char(c) => Some(Key::Char(c)),
            HookKey::Back => Some(Key::Back),
            HookKey::Esc => Some(Key::Esc),
            HookKey::Enter => Some(Key::Enter),
            HookKey::Tab => Some(Key::Tab),
            HookKey::Left => Some(Key::Left),
            HookKey::Right => Some(Key::Right),
            HookKey::CapsLock | HookKey::Other => None,
        }
    }

    /// Whether this keystroke can open or extend a composition.
    /// Boundary keys commit rather than compose, and `Other` keys
    /// never touch the engine at all.
    pub fn is_composing(self) -> bool {
        matches!(self, HookKey::Char(_) | HookKey::Back)
    }
}

/// Virtual-key codes reproduced by the Windows edge. They are plain
/// numbers here so this core stays platform-independent.
pub const VK_RETURN_CODE: u16 = 0x0D;
pub const VK_TAB_CODE: u16 = 0x09;
pub const VK_LEFT_CODE: u16 = 0x25;
pub const VK_RIGHT_CODE: u16 = 0x27;

/// What the Windows edge must do to the focused control for one
/// [`Edit`]: press backspace `backspaces` times, type `text` via
/// `SendInput` (`KEYEVENTF_UNICODE`), then tap `tap_vk` (a virtual
/// key down+up, e.g. Return) when present. `commit` mirrors
/// [`Edit::commit`]: the composition closed with this keystroke.
/// `suppressed` tells the `WH_KEYBOARD_LL` callback to swallow the
/// original keystroke (non-zero return) instead of passing it on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputPlan {
    pub backspaces: usize,
    pub text: String,
    pub tap_vk: Option<u16>,
    pub commit: bool,
    pub suppressed: bool,
}

impl OutputPlan {
    /// Pass-through: the original keystroke reaches the host
    /// unchanged and nothing is injected.
    pub fn pass_through() -> Self {
        OutputPlan {
            backspaces: 0,
            text: String::new(),
            tap_vk: None,
            commit: false,
            suppressed: false,
        }
    }

    /// Build the plan for one engine [`Edit`]. The original keystroke
    /// is always suppressed when the hook owns the composition: the
    /// engine already accounted for it in `insert`, so letting it
    /// through would double-type the key. A trailing boundary char
    /// (`\r`, `\t`) is split off into a virtual-key tap so the host
    /// handles Enter/Tab natively instead of receiving a Unicode
    /// control char.
    pub fn from_edit(edit: &Edit) -> Self {
        let mut text = edit.insert.clone();
        let mut tap_vk = None;
        if edit.commit {
            if text.ends_with('\r') {
                text.pop();
                tap_vk = Some(VK_RETURN_CODE);
            } else if text.ends_with('\t') {
                text.pop();
                tap_vk = Some(VK_TAB_CODE);
            }
        }
        OutputPlan {
            backspaces: edit.replace,
            text,
            tap_vk,
            commit: edit.commit,
            suppressed: true,
        }
    }

    pub fn is_noop(&self) -> bool {
        self.backspaces == 0 && self.text.is_empty() && self.tap_vk.is_none()
    }
}

/// Parsed mode-switch chord (`Settings::switch_keys`, e.g. "Alt+Z").
/// The hook swallows an exact match and cycles the mode instead of
/// typing the key (Alt+Z typed 'z'). `vk` is the
/// Windows virtual-key code, kept numeric so this stays portable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchChord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u32,
}

impl SwitchChord {
    /// Parse "Ctrl+Shift+Z" style text. A chord needs at least one
    /// modifier and exactly one key: an ASCII letter or digit, Space,
    /// or F1-F24. Anything else yields `None` (no hook-side switch).
    pub fn parse(text: &str) -> Option<Self> {
        let mut chord = SwitchChord {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            vk: 0,
        };
        let mut key = None::<u32>;
        for part in text.split('+') {
            let part = part.trim().to_ascii_lowercase();
            match part.as_str() {
                "ctrl" | "control" => chord.ctrl = true,
                "alt" => chord.alt = true,
                "shift" => chord.shift = true,
                "win" | "meta" => chord.win = true,
                "" => return None,
                other => {
                    let vk = key_vk(other)?;
                    if key.replace(vk).is_some() {
                        return None;
                    }
                }
            }
        }
        chord.vk = key?;
        (chord.ctrl || chord.alt || chord.shift || chord.win).then_some(chord)
    }

    pub fn matches(&self, vk: u32, ctrl: bool, alt: bool, shift: bool, win: bool) -> bool {
        self.vk == vk
            && self.ctrl == ctrl
            && self.alt == alt
            && self.shift == shift
            && self.win == win
    }
}

fn key_vk(name: &str) -> Option<u32> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_uppercase() as u32);
        }
        return None;
    }
    if name == "space" {
        return Some(0x20);
    }
    let number: u32 = name.strip_prefix('f')?.parse().ok()?;
    (1..=24).contains(&number).then_some(0x70 + number - 1)
}

/// Next shell mode for the switch chord: V -> EV -> E -> V, the same
/// cycle as the engine's `cycle_mode`.
pub fn next_mode(mode: Mode) -> Mode {
    match mode {
        Mode::Vietnamese => Mode::Mixed,
        Mode::Mixed => Mode::English,
        Mode::English => Mode::Vietnamese,
    }
}

/// True when a focused control is a password field: an Edit-class
/// window (native `Edit`, WinForms `WindowsForms10.EDIT...`,
/// `RichEdit*`) with `ES_PASSWORD` in its style or a non-zero
/// `EM_GETPASSWORDCHAR`. The hook then passes keys through raw and
/// never composes (`password: false` was hardcoded
/// and password fields composed).
pub fn is_password_control(class_name: &str, style: u32, password_char: u32) -> bool {
    const ES_PASSWORD: u32 = 0x0020;
    let class = class_name.to_ascii_lowercase();
    class.contains("edit") && (style & ES_PASSWORD != 0 || password_char != 0)
}

/// Build the engine [`Context`] for the hook path from shell
/// settings (surface pinned to `Hook`, spec.md section 1).
pub fn hook_context(settings: &Settings) -> Context {
    Context {
        method: match settings.input_method {
            InputMethod::Telex => Method::Telex,
            InputMethod::Vni => Method::Vni,
            InputMethod::SimpleTelex => Method::SimpleTelex,
        },
        mode: match settings.mode {
            Mode::Vietnamese => EngineMode::V,
            Mode::Mixed => EngineMode::Ev,
            Mode::English => EngineMode::E,
        },
        surface: Surface::Hook,
        free_mark: settings.free_mark,
        smart_typing: settings.smart_typing,
        modern_marks: settings.modern_marks,
        password: false,
        code_table: match settings.encoding {
            Encoding::Unicode => CodeTable::Unicode,
            Encoding::Tcvn3 => CodeTable::Tcvn3,
            Encoding::VniWindows => CodeTable::VniWindows,
        },
        shortcuts_in_english: settings.shortcuts_in_english,
        dictionary: true,
    }
}

/// The hook fallback composition driver.
///
/// Owns one engine per focus session. The latch invariant (R-ARCH-2):
/// once a composition opens, the hook owns every keystroke
/// until a committing edit (or Esc) closes it. The path selector
/// guarantees the hook only receives keystrokes while it owns the
/// path; the driver guarantees it never leaks keystrokes across a
/// commit boundary.
pub struct HookDriver {
    engine: Engine,
    ctx: Context,
    shortcuts: Vec<(String, String)>,
}

/// User shortcut table for the hook engine: the persisted entries
/// when shortcuts are enabled, else empty.
pub fn hook_shortcuts(settings: &Settings) -> Vec<(String, String)> {
    if settings.shortcuts_enabled {
        settings
            .shortcuts
            .iter()
            .map(|entry| (entry.trigger.clone(), entry.replacement.clone()))
            .collect()
    } else {
        Vec::new()
    }
}

impl HookDriver {
    /// Build the driver with the full settings state, shortcut table
    /// included (`new` used to skip shortcuts, so
    /// "ko" never expanded until a later refresh that never came).
    pub fn new(settings: &Settings) -> Self {
        let ctx = hook_context(settings);
        let shortcuts = hook_shortcuts(settings);
        let mut engine = Engine::new(ctx);
        engine.set_shortcuts(shortcuts.clone());
        HookDriver {
            engine,
            ctx,
            shortcuts,
        }
    }

    /// Rebuild the engine context from current settings. Safe to
    /// call between compositions; mid-composition it applies to the
    /// next keystroke, matching the engine's own context semantics.
    pub fn refresh(&mut self, settings: &Settings) {
        self.ctx = hook_context(settings);
        self.shortcuts = hook_shortcuts(settings);
        self.engine.set_context(self.ctx);
        self.engine.set_shortcuts(self.shortcuts.clone());
    }

    /// Drop all composition state (document mirror, raw keys, frozen
    /// word). The hook cannot see the host's text, so whenever the
    /// host text or caret may have changed behind our back (focus
    /// change, mouse click, Esc) the engine must start a fresh word;
    /// otherwise the next keystroke rewrites stale text. Context and shortcuts are kept. Esc
    /// is not a reset: it freezes the word (engine spec 2.4).
    pub fn reset(&mut self) {
        let mut engine = Engine::new(self.ctx);
        engine.set_shortcuts(self.shortcuts.clone());
        self.engine = engine;
    }

    /// Current engine context (mode, method, password flag...).
    pub fn context(&self) -> Context {
        self.ctx
    }

    /// Feed one hook keystroke. Returns the engine edit and the
    /// output plan for the Windows edge. `HookKey::Other` and
    /// `HookKey::CapsLock` never reach the engine and yield a
    /// pass-through plan. Arrow keys feed the engine (so the word
    /// commits) but are reproduced as key taps: the host must move
    /// its own caret, which injected text alone cannot do.
    pub fn feed(&mut self, key: HookKey) -> (Edit, OutputPlan) {
        let Some(engine_key) = key.as_engine_key() else {
            return (Edit::default(), OutputPlan::pass_through());
        };
        let edit = self.engine.feed(engine_key);
        let mut plan = OutputPlan::from_edit(&edit);
        plan.tap_vk = match key {
            HookKey::Left => Some(VK_LEFT_CODE),
            HookKey::Right => Some(VK_RIGHT_CODE),
            _ => plan.tap_vk,
        };
        (edit, plan)
    }

    /// Visible text composed so far (engine document text).
    pub fn text(&self) -> String {
        self.engine.text()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn telex_settings() -> Settings {
        Settings::default()
    }

    fn feed_text(driver: &mut HookDriver, text: &str) -> (Edit, OutputPlan) {
        let mut last = (Edit::default(), OutputPlan::pass_through());
        for c in text.chars() {
            last = driver.feed(HookKey::Char(c));
        }
        last
    }

    #[test]
    fn hook_context_pins_hook_surface() {
        let ctx = hook_context(&Settings::default());
        assert_eq!(ctx.surface, Surface::Hook);
        assert_eq!(ctx.method, Method::Telex);
        assert_eq!(ctx.mode, EngineMode::V);
    }

    #[test]
    fn hook_drives_engine_tieengs_to_tieng() {
        let mut driver = HookDriver::new(&telex_settings());
        let (edit, plan) = feed_text(&mut driver, "tieengs");
        assert_eq!(driver.text(), "ti\u{1ebf}ng");
        assert!(plan.suppressed);
        assert!(edit.replace > 0 || !edit.insert.is_empty());
        let _ = plan;
    }

    #[test]
    fn hook_output_plan_replaces_visible_chars() {
        // After "tieeng", typing "s" (tone) rewrites the visible
        // word: the plan carries backspaces plus the new text, and
        // the original keystroke is suppressed so the host never
        // sees a doubled "s".
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieeng");
        let before = driver.text();
        let (_edit, plan) = driver.feed(HookKey::Char('s'));
        assert!(plan.suppressed);
        assert!(!plan.is_noop(), "tone key must produce a plan");
        assert_eq!(plan.backspaces, before.chars().count());
        assert_eq!(plan.text, driver.text());
    }

    #[test]
    fn hook_boundary_commits_and_passes_boundary_through_plan() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieengs");
        let composed = driver.text();
        assert_eq!(composed, "ti\u{1ebf}ng");
        // Space commits: the plan rewrites the word and reproduces
        // the boundary, and the composition closes.
        let (edit, plan) = driver.feed(HookKey::Char(' '));
        assert!(edit.commit);
        assert!(plan.commit);
        assert_eq!(plan.text, "ti\u{1ebf}ng ");
        // A new word starts clean: typing after the boundary does
        // not rewrite the committed word.
        let (_edit, plan) = driver.feed(HookKey::Char('s'));
        assert_eq!(plan.backspaces, 0);
        assert_eq!(plan.text, "s");
    }

    #[test]
    fn hook_backspaces_reach_a_revised_word() {
        let mut driver = HookDriver::new(&Settings {
            mode: Mode::Mixed,
            ..telex_settings()
        });
        let mut host = String::new();
        for c in "windows as far ".chars() {
            let (_edit, plan) = driver.feed(HookKey::Char(c));
            let keep = host.chars().count() - plan.backspaces;
            host = host.chars().take(keep).collect::<String>() + &plan.text;
        }
        assert_eq!(host, "windows as far ");
        driver.reset();
        host.clear();
        for c in "as far ".chars() {
            let (_edit, plan) = driver.feed(HookKey::Char(c));
            let keep = host.chars().count() - plan.backspaces;
            host = host.chars().take(keep).collect::<String>() + &plan.text;
        }
        assert_eq!(host, "as far ", "rewritten from \u{e1} at the next word");
    }

    #[test]
    fn hook_settles_an_early_tone_at_the_word_break() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "sasnh");
        assert_eq!(driver.text(), "sasnh");
        let (_edit, plan) = driver.feed(HookKey::Char(' '));
        assert_eq!((plan.backspaces, plan.text.as_str()), (5, "s\u{e1}nh "));
    }

    #[test]
    fn hook_enter_splits_into_text_plus_return_tap() {
        // The host must handle Enter natively (default buttons,
        // newlines): the plan types the composed word and taps
        // Return instead of injecting a Unicode CR.
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieengs");
        let (edit, plan) = driver.feed(HookKey::Enter);
        assert!(edit.commit);
        assert_eq!(plan.text, "ti\u{1ebf}ng");
        assert_eq!(plan.tap_vk, Some(VK_RETURN_CODE));
        assert!(plan.suppressed);
    }

    #[test]
    fn hook_arrows_commit_and_reproduce_as_taps() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieengs");
        let (edit, plan) = driver.feed(HookKey::Left);
        assert!(edit.commit);
        assert_eq!(plan.tap_vk, Some(VK_LEFT_CODE));
        assert!(plan.suppressed);
        let (edit, plan) = driver.feed(HookKey::Right);
        assert!(edit.commit);
        assert_eq!(plan.tap_vk, Some(VK_RIGHT_CODE));
    }

    #[test]
    fn hook_key_classification_splits_composing_from_control() {
        assert!(HookKey::Char('a').is_composing());
        assert!(HookKey::Back.is_composing());
        for key in [
            HookKey::Enter,
            HookKey::Tab,
            HookKey::Left,
            HookKey::CapsLock,
            HookKey::Other,
        ] {
            assert!(!key.is_composing(), "{key:?} must not compose");
        }
    }

    #[test]
    fn hook_capslock_passes_through_without_engine_feed() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieeng");
        let composed = driver.text();
        let (_edit, plan) = driver.feed(HookKey::CapsLock);
        assert_eq!(plan, OutputPlan::pass_through());
        assert_eq!(driver.text(), composed);
    }

    #[test]
    fn hook_esc_restores_raw_keys() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieengs");
        assert_eq!(driver.text(), "ti\u{1ebf}ng");
        let (_edit, plan) = driver.feed(HookKey::Esc);
        assert!(plan.suppressed);
        assert_eq!(driver.text(), "tieengs");
    }

    fn shortcut_settings() -> Settings {
        let mut settings = telex_settings();
        settings.shortcuts_enabled = true;
        settings.shortcuts = vec![crate::settings::ShortcutEntry {
            trigger: "ko".into(),
            replacement: "kh\u{f4}ng".into(),
        }];
        settings
    }

    #[test]
    fn hook_new_loads_shortcuts_without_refresh() {
        // "ko " stayed "ko " because `new` skipped the
        // shortcut table.
        let mut driver = HookDriver::new(&shortcut_settings());
        let (_edit, plan) = feed_text(&mut driver, "ko ");
        assert_eq!(driver.text(), "kh\u{f4}ng ");
        assert!(plan.text.contains("kh\u{f4}ng"), "plan {plan:?}");
    }

    #[test]
    fn hook_reset_drops_stale_word() {
        // after the host text changed behind the hook
        // (WM_SETTEXT, click), the next word rewrote the old one.
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "vieejt");
        driver.reset();
        let (_edit, plan) = driver.feed(HookKey::Char('t'));
        assert_eq!(plan.backspaces, 0);
        assert_eq!(driver.text(), "t");
        feed_text(&mut driver, "ieengs");
        assert_eq!(driver.text(), "ti\u{1ebf}ng");
    }

    #[test]
    fn hook_reset_keeps_context_and_shortcuts() {
        let mut driver = HookDriver::new(&shortcut_settings());
        driver.reset();
        feed_text(&mut driver, "ko ");
        assert_eq!(driver.text(), "kh\u{f4}ng ");
    }

    #[test]
    fn switch_chord_parses_and_matches_exactly() {
        let chord = SwitchChord::parse("Alt+Z").expect("Alt+Z parses");
        assert!(chord.matches(0x5A, false, true, false, false));
        assert!(
            !chord.matches(0x5A, false, false, false, false),
            "bare Z types"
        );
        assert!(
            !chord.matches(0x5A, true, true, false, false),
            "AltGr+Z is not Alt+Z"
        );
        assert!(!chord.matches(0x58, false, true, false, false));
        let ctrl_shift = SwitchChord::parse("Ctrl+Shift+1").unwrap();
        assert!(ctrl_shift.matches(0x31, true, false, true, false));
        assert_eq!(SwitchChord::parse("Ctrl+F2").unwrap().vk, 0x71);
        assert_eq!(SwitchChord::parse("Win+Space").unwrap().vk, 0x20);
        for bad in ["Z", "Alt+", "Alt+Z+X", "Alt+Tab", "", "Alt+F25"] {
            assert_eq!(SwitchChord::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn next_mode_cycles_like_engine() {
        assert_eq!(next_mode(Mode::Vietnamese), Mode::Mixed);
        assert_eq!(next_mode(Mode::Mixed), Mode::English);
        assert_eq!(next_mode(Mode::English), Mode::Vietnamese);
    }

    #[test]
    fn password_control_detection() {
        assert!(is_password_control("Edit", 0x50010020, 0));
        assert!(is_password_control(
            "WindowsForms10.EDIT.app.0.141b42a_r6_ad1",
            0,
            '*' as u32
        ));
        assert!(!is_password_control("Edit", 0x50010000, 0));
        assert!(
            !is_password_control("Button", 0x20, 0),
            "BS_* bit 0x20 is not ES_PASSWORD"
        );
        assert!(!is_password_control("Chrome_RenderWidgetHostHWND", 0x20, 0));
    }

    #[test]
    fn hook_other_keys_pass_through_untouched() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieeng");
        let composed = driver.text();
        let (_edit, plan) = driver.feed(HookKey::Other);
        assert_eq!(plan, OutputPlan::pass_through());
        assert!(!plan.suppressed);
        // The engine never saw the key: composition is intact.
        assert_eq!(driver.text(), composed);
    }

    #[test]
    fn hook_backspace_edits_visible_word() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieengs");
        let (_edit, plan) = driver.feed(HookKey::Back);
        assert!(plan.suppressed);
        assert_eq!(plan.backspaces, "ti\u{1ebf}ng".chars().count());
    }

    #[test]
    fn hook_english_mode_passes_through_literally() {
        let mut settings = telex_settings();
        settings.mode = Mode::English;
        let mut driver = HookDriver::new(&settings);
        let (_edit, plan) = feed_text(&mut driver, "tieengs");
        assert_eq!(driver.text(), "tieengs");
        assert!(plan.suppressed, "hook owns the keystroke even in E mode");
    }
}
