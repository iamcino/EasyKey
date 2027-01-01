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

use crate::apps::Reach;
use crate::settings::{Encoding, InputMethod, Mode, Settings};
use easykey_engine::private::PrivateWords;
use easykey_engine::{
    convert_code_table, CodeTable, Context, Edit, Engine, Key, Method, Mode as EngineMode, Surface,
};
use std::sync::Arc;

/// One keystroke as the hook sees it, after the Windows edge has
/// translated virtual-key + modifiers. Keys that never compose
/// always reach the host: `Other` is a pure modifier and leaves the
/// word alone, `Command` (Home, Delete, function keys, Ctrl+V...) may
/// move the caret or change the text, so the word is over.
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
    Command,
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
            HookKey::CapsLock | HookKey::Command | HookKey::Other => None,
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
    /// The key by itself does what the plan says: if the host reads it as
    /// this character, let the real key through.
    pub plain: Option<char>,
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
            plain: None,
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
            plain: None,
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
    /// or F1-F24. Two modifiers or more do without a key ("Ctrl+Shift",
    /// `vk` is 0). Anything else yields `None` (no hook-side switch).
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
        chord.vk = key.unwrap_or(0);
        let needed = if key.is_some() { 1 } else { 2 };
        (chord.modifiers().count_ones() >= needed).then_some(chord)
    }

    /// The modifiers as the bits [`modifier_bit`] gives.
    fn modifiers(&self) -> u8 {
        u8::from(self.ctrl)
            | u8::from(self.alt) << 1
            | u8::from(self.shift) << 2
            | u8::from(self.win) << 3
    }

    pub fn matches(&self, vk: u32, ctrl: bool, alt: bool, shift: bool, win: bool) -> bool {
        self.vk != 0
            && self.vk == vk
            && self.ctrl == ctrl
            && self.alt == alt
            && self.shift == shift
            && self.win == win
    }
}

/// "Ctrl+Alt+Shift+Win+Z", the form [`SwitchChord::parse`] reads.
impl std::fmt::Display for SwitchChord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let held = [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.win, "Win"),
        ];
        let names: Vec<&str> = held.iter().filter(|m| m.0).map(|m| m.1).collect();
        f.write_str(&names.join("+"))?;
        if self.vk != 0 {
            f.write_str("+")?;
        }
        match self.vk {
            0 => Ok(()),
            0x20 => f.write_str("Space"),
            vk @ 0x70..=0x87 => write!(f, "F{}", vk - 0x70 + 1),
            vk => write!(f, "{}", char::from_u32(vk).unwrap_or('?')),
        }
    }
}

/// One bit for Ctrl, Alt, Shift and Win each, left or right.
pub fn modifier_bit(vk: u32) -> Option<u8> {
    match vk {
        0x11 | 0xA2 | 0xA3 => Some(1),
        0x12 | 0xA4 | 0xA5 => Some(2),
        0x10 | 0xA0 | 0xA1 => Some(4),
        0x5B | 0x5C => Some(8),
        _ => None,
    }
}

/// Watches for a chord of modifiers alone. It counts when the first of them
/// is let go, and only if nothing else was pressed: `Ctrl+Shift+S` belongs to
/// the app.
#[derive(Debug, Default)]
pub struct ModifierTap {
    most: u8,
    spoiled: bool,
}

impl ModifierTap {
    /// One key event; `held` are the modifiers held before it. True when the
    /// chord was pressed.
    pub fn key(&mut self, vk: u32, down: bool, held: u8, chord: Option<&SwitchChord>) -> bool {
        if held == 0 {
            *self = Self::default();
        }
        match (modifier_bit(vk), down) {
            (Some(bit), true) => {
                self.most |= held | bit;
                false
            }
            (Some(_), false) => {
                // What follows is letting go of the others.
                !std::mem::replace(&mut self.spoiled, true)
                    && chord.is_some_and(|chord| chord.vk == 0 && chord.modifiers() == self.most)
            }
            (None, _) => {
                self.spoiled |= down;
                false
            }
        }
    }

    /// A mouse button or the wheel was used.
    pub fn spoil(&mut self) {
        self.spoiled = true;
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

/// Follows the chat of a game: Enter opens it, Enter, Esc or a click
/// closes it. A chat command (`/dance`) is no text to put marks on.
#[derive(Debug, Default)]
pub struct ChatWatch {
    reach: Reach,
    enter_down: bool,
    /// Nothing was typed into this chat line yet.
    empty: bool,
    command: bool,
}

impl ChatWatch {
    pub fn reach(&self) -> Reach {
        self.reach
    }

    pub fn set_reach(&mut self, reach: Reach) {
        if self.reach != reach {
            self.reach = reach;
            self.empty = true;
            self.command = false;
        }
    }

    /// Enter went down or up. Did it open (`true`) or close the chat?
    pub fn enter(&mut self, down: bool) -> Option<bool> {
        let held = std::mem::replace(&mut self.enter_down, down);
        if !down || held {
            return None;
        }
        let open = match self.reach {
            Reach::Game => true,
            Reach::Chat => false,
            _ => return None,
        };
        self.set_reach(if open { Reach::Chat } else { Reach::Game });
        Some(open)
    }

    /// Esc or a click. Did it close the chat?
    pub fn leave(&mut self) -> bool {
        let open = self.reach == Reach::Chat;
        if open {
            self.set_reach(Reach::Game);
        }
        open
    }

    /// Is this key part of a chat command, up to and with the space after it?
    pub fn in_command(&mut self, key: HookKey) -> bool {
        if self.reach != Reach::Chat {
            return false;
        }
        if let HookKey::Char(c) = key {
            self.command |= self.empty && c == '/';
            self.empty = false;
        }
        let command = self.command;
        self.command &= key != HookKey::Char(' ');
        command
    }
}

/// What the apps get for the chosen encoding.
pub fn code_table(settings: &Settings) -> CodeTable {
    match settings.encoding {
        Encoding::Unicode if settings.combining_marks => CodeTable::UnicodeCombining,
        Encoding::Unicode => CodeTable::Unicode,
        Encoding::Tcvn3 => CodeTable::Tcvn3,
        Encoding::VniWindows => CodeTable::VniWindows,
    }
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
        code_table: code_table(settings),
        shortcuts_in_english: settings.shortcuts_in_english,
        dictionary: true,
        correct_previous: settings.correct_previous,
        esc_restore: settings.esc_restore,
        quick_typing: settings.quick_typing,
        first_consonants: settings.first_consonants,
        last_consonants: settings.last_consonants,
        sentence_caps: settings.sentence_caps,
        match_shortcut_case: settings.match_shortcut_case,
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
    words: Arc<PrivateWords>,
    learn: bool,
    held: Option<Held>,
}

/// What the app shows since [`HookDriver::hold`] began.
struct Held {
    /// The text from before, with its marks.
    before: Vec<char>,
    /// The keys as typed.
    keys: Vec<char>,
}

/// User shortcut table for both engines: the persisted entries
/// when shortcuts are enabled, else empty.
pub fn active_shortcuts(settings: &Settings) -> Vec<(String, String)> {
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
        let shortcuts = active_shortcuts(settings);
        let mut engine = Engine::new(ctx);
        engine.set_shortcuts(shortcuts.clone());
        HookDriver {
            engine,
            ctx,
            shortcuts,
            words: Arc::default(),
            learn: settings.learn_corrections,
            held: None,
        }
    }

    /// Install the user's own words.
    pub fn set_words(&mut self, words: Arc<PrivateWords>) {
        self.engine.set_private_words(words.clone());
        self.words = words;
    }

    /// The word the last key took back with Esc, while the user lets
    /// EasyKey remember those.
    pub fn take_restored(&mut self) -> Option<String> {
        self.engine.take_restored().filter(|_| self.learn)
    }

    /// Rebuild the engine context from current settings. Safe to
    /// call between compositions; mid-composition it applies to the
    /// next keystroke, matching the engine's own context semantics.
    pub fn refresh(&mut self, settings: &Settings) {
        self.ctx = hook_context(settings);
        self.shortcuts = active_shortcuts(settings);
        self.learn = settings.learn_corrections;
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
        engine.set_private_words(self.words.clone());
        self.engine = engine;
        self.held = None;
    }

    /// English is not EasyKey's to type: the app gets the real key, as
    /// games and remote desktops need it.
    pub fn leaves_keys_alone(&self) -> bool {
        self.ctx.mode == EngineMode::E && !self.ctx.shortcuts_in_english
    }

    /// The real key goes to the app while nobody knows yet whether this is
    /// a password field. The word is followed all the same, so that the
    /// next [`Self::feed`] can put its marks right. `goes_on`: the caret is
    /// most likely where it was, so a word in progress goes on too.
    pub fn hold(&mut self, key: HookKey, goes_on: bool) {
        match key {
            HookKey::Other | HookKey::CapsLock => {}
            HookKey::Char(c) => {
                let mut held = self.held.take().unwrap_or_else(|| {
                    if !goes_on {
                        self.reset();
                    }
                    Held {
                        before: self.engine.before_caret(usize::MAX).to_vec(),
                        keys: Vec::new(),
                    }
                });
                self.engine.feed(Key::Char(c));
                held.keys.push(c);
                self.held = Some(held);
            }
            HookKey::Back => {
                let held = self.held.take();
                let goes_on = held.as_ref().map_or(goes_on, |h| !h.before.is_empty());
                let mut held = held.unwrap_or_else(|| Held {
                    before: self.engine.before_caret(usize::MAX).to_vec(),
                    keys: Vec::new(),
                });
                if goes_on && self.loses_the_same(&held) {
                    if held.keys.pop().is_none() {
                        held.before.pop();
                    }
                    self.held = Some(held);
                    return;
                }
                // The app loses the last key, not the last letter of the word.
                let mut keys = held.keys;
                keys.pop();
                self.reset();
                for c in keys {
                    self.hold(HookKey::Char(c), false);
                }
            }
            _ => self.reset(),
        }
    }

    /// Backspace for the engine, where it surely takes the same letter as in
    /// the app: both have the same text, and not a line break last, with which
    /// a chat has sent the text away.
    fn loses_the_same(&mut self, held: &Held) -> bool {
        let shown = [held.before.as_slice(), &held.keys].concat();
        let Some((last, rest)) = shown.split_last() else {
            return false;
        };
        // One letter may be several characters in an old code table.
        let one = convert_code_table(&last.to_string(), self.ctx.code_table);
        if last.is_control()
            || one.chars().count() != 1
            || self.engine.before_caret(usize::MAX) != shown
        {
            return false;
        }
        self.engine.feed(Key::Back);
        self.engine.before_caret(usize::MAX) == rest
    }

    /// Replaces the keys the app shows raw by the text they stand for.
    fn catch_up(&mut self, held: Held, edit: &Edit) -> OutputPlan {
        let mut plan = OutputPlan::from_edit(edit);
        let mut text = self.engine.before_caret(usize::MAX);
        // This key itself goes to the app as a tap. A line break from before
        // stands there already.
        if let (Some(_), [rest @ .., _]) = (plan.tap_vk, text) {
            text = rest;
        }
        let shown = [held.before, held.keys].concat();
        let same = shown.iter().zip(text).take_while(|(a, b)| a == b).count();
        // One letter may be several characters in an old code table.
        let convert = |text: &[char]| {
            convert_code_table(&text.iter().collect::<String>(), self.ctx.code_table)
        };
        plan.backspaces = convert(&shown[same..]).chars().count();
        plan.text = convert(&text[same..]);
        plan
    }

    /// The answer came and it is no password: puts the marks on what the app
    /// shows raw, without waiting for the next key.
    pub fn settle(&mut self) -> Option<OutputPlan> {
        let held = self.held.take()?;
        if self.leaves_keys_alone() {
            return None;
        }
        let plan = self.catch_up(held, &Edit::default());
        (plan.backspaces > 0 || !plan.text.is_empty()).then_some(plan)
    }

    /// Current engine context (mode, method, password flag...).
    pub fn context(&self) -> Context {
        self.ctx
    }

    /// Feed one hook keystroke. Returns the engine edit and the
    /// output plan for the Windows edge. `HookKey::Other` and
    /// `HookKey::CapsLock` never reach the engine and yield a
    /// pass-through plan; `HookKey::Command` also ends the word.
    /// Backspace and Esc go to the host when the engine has nothing
    /// to delete or restore. Arrow keys feed the engine (so the word
    /// commits) but are reproduced as key taps: the host must move
    /// its own caret, which injected text alone cannot do.
    pub fn feed(&mut self, key: HookKey) -> (Edit, OutputPlan) {
        let Some(engine_key) = key.as_engine_key() else {
            if key == HookKey::Command {
                self.reset();
            }
            return (Edit::default(), OutputPlan::pass_through());
        };
        if self.leaves_keys_alone() {
            return (Edit::default(), OutputPlan::pass_through());
        }
        if key == HookKey::Esc && !self.engine.esc_restores() {
            self.reset();
            return (Edit::default(), OutputPlan::pass_through());
        }
        let held = self.held.take();
        if held.is_some() && !matches!(key, HookKey::Char(_) | HookKey::Back | HookKey::Enter) {
            // The caret leaves the word: it stays as the app shows it.
            self.reset();
            return (Edit::default(), OutputPlan::pass_through());
        }
        // What the edit may delete: two words at most.
        let before = self.engine.before_caret(256).to_vec();
        let edit = self.engine.feed(engine_key);
        if key == HookKey::Back && edit == Edit::default() {
            self.reset();
            return (edit, OutputPlan::pass_through());
        }
        if let Some(held) = held {
            let mut plan = self.catch_up(held, &edit);
            if let HookKey::Char(c) = key {
                let only = plan.text.chars().eq([c]);
                plan.plain = (only && plan.backspaces == 0).then_some(c);
            }
            return (edit, plan);
        }
        let mut plan = OutputPlan::from_edit(&edit);
        if let Some(kept) = before.len().checked_sub(edit.replace) {
            // The engine rewrites the word at every key. Hosts drop and mix
            // up long runs of sent keys, so send only what differs.
            let deleted = &before[kept..];
            let same = deleted
                .iter()
                .zip(plan.text.chars())
                .take_while(|(old, new)| **old == *new)
                .count();
            // One letter may be several characters in an old code table.
            let table = self.ctx.code_table;
            let deleted: String = deleted[same..].iter().collect();
            let text: String = plan.text.chars().skip(same).collect();
            plan.backspaces = convert_code_table(&deleted, table).chars().count();
            plan.text = convert_code_table(&text, table);
        }
        if let HookKey::Char(c) = key {
            let only = plan.text.chars().eq([c]);
            plan.plain = (only && plan.backspaces == 0).then_some(c);
        }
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
        // After "tieeng", typing "s" (tone) rewrites the word from the
        // letter that changes, and the original keystroke is suppressed
        // so the host never sees a doubled "s".
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieeng");
        let (_edit, plan) = driver.feed(HookKey::Char('s'));
        assert!(plan.suppressed);
        assert_eq!((plan.backspaces, plan.text.as_str()), (3, "\u{1ebf}ng"));
        assert_eq!(plan.plain, None);
    }

    #[test]
    fn hook_leaves_keys_that_only_add_a_letter_to_the_host() {
        let mut driver = HookDriver::new(&telex_settings());
        let mut real = String::new();
        for c in "chaof banj ".chars() {
            let (_edit, plan) = driver.feed(HookKey::Char(c));
            real.extend(plan.plain);
        }
        assert_eq!(real, "chao ban ");
        assert_eq!(driver.text(), "ch\u{e0}o b\u{1ea1}n ");
    }

    #[test]
    fn keys_held_for_the_password_check_need_no_further_key() {
        let mut driver = HookDriver::new(&telex_settings());
        for c in "vieetj ".chars() {
            driver.hold(HookKey::Char(c), false);
        }
        let plan = driver.settle().unwrap();
        assert_eq!((plan.backspaces, plan.text.as_str()), (5, "\u{1ec7}t "));
        assert_eq!(driver.settle(), None);
        // And typing goes on from there.
        let (_, plan) = feed_text(&mut driver, "nams");
        assert_eq!((plan.backspaces, plan.text.as_str()), (2, "\u{e1}m"));
        driver.reset();
        driver.hold(HookKey::Char('a'), false);
        assert_eq!(driver.settle(), None);
    }

    #[test]
    fn keys_held_for_the_password_check_get_their_marks_later() {
        // (typed before the answer, after it, what the app shows then)
        for (early, late, expected) in [
            ("tieen", "gs vieetj ", "ti\u{1ebf}ng vi\u{1ec7}t "),
            ("tieengs", " ", "ti\u{1ebf}ng "),
            ("tieengs v", "ieetj ", "ti\u{1ebf}ng vi\u{1ec7}t "),
            ("tieengs", "<", "ti\u{1ebf}n"),
            ("tieengx<", "s", "ti\u{1ebf}ng"),
            ("<<tie", "engs", "ti\u{1ebf}ng"),
            ("cmd", " ", "cmd "),
            ("tieengs", "\n", "ti\u{1ebf}ng\n"),
        ] {
            let key = |c| match c {
                '<' => HookKey::Back,
                '\n' => HookKey::Enter,
                c => HookKey::Char(c),
            };
            let mut driver = HookDriver::new(&telex_settings());
            let mut app = String::new();
            for c in early.chars() {
                driver.hold(key(c), false);
                match c {
                    '<' => drop(app.pop()),
                    c => app.push(c),
                }
            }
            for c in late.chars() {
                let (_edit, plan) = driver.feed(key(c));
                assert!(plan.suppressed);
                for _ in 0..plan.backspaces {
                    app.pop();
                }
                app.push_str(&plan.text);
                if plan.tap_vk == Some(VK_RETURN_CODE) {
                    app.push('\n');
                }
            }
            assert_eq!(app, expected, "{early:?} then {late:?}");
        }
    }

    #[test]
    fn a_word_goes_on_while_its_field_is_in_doubt() {
        // (typed before the doubt, during it, after it, what the app shows)
        for (before, during, after, expected) in [
            ("tiee", "ng", "s ", "ti\u{1ebf}ng "),
            (
                "xin chaof\n",
                "dd",
                "aay ",
                "xin ch\u{e0}o\n\u{111}\u{e2}y ",
            ),
            (
                "xin chaof\n",
                "tieengs v",
                "ieetj ",
                "xin ch\u{e0}o\nti\u{1ebf}ng vi\u{1ec7}t ",
            ),
            ("xin ", "ddx<", "i ", "xin \u{111}i "),
            ("tieengs", " ", "nhes ", "ti\u{1ebf}ng nh\u{e9} "),
            ("tieengs", "", "", "ti\u{1ebf}ng"),
            ("tiee", "n<", "ngs ", "ti\u{1ebf}ng "),
            ("tiee", "<", "eengs ", "ti\u{1ebf}ng "),
            ("tieengs", " <", "f ", "ti\u{1ec1}ng "),
            ("a\n", "dd", "\n", "a\n\u{111}\n"),
        ] {
            let key = |c| match c {
                '<' => HookKey::Back,
                '\n' => HookKey::Enter,
                c => HookKey::Char(c),
            };
            let mut driver = HookDriver::new(&telex_settings());
            let mut app = String::new();
            let show = |app: &mut String, plan: OutputPlan| {
                for _ in 0..plan.backspaces {
                    app.pop();
                }
                app.push_str(&plan.text);
                if plan.tap_vk == Some(VK_RETURN_CODE) {
                    app.push('\n');
                }
            };
            for c in before.chars() {
                let plan = driver.feed(key(c)).1;
                show(&mut app, plan);
            }
            for c in during.chars() {
                driver.hold(key(c), true);
                match c {
                    '<' => drop(app.pop()),
                    c => app.push(c),
                }
            }
            if let Some(plan) = driver.settle() {
                show(&mut app, plan);
            }
            for c in after.chars() {
                let plan = driver.feed(key(c)).1;
                show(&mut app, plan);
            }
            assert_eq!(app, expected, "{before:?} {during:?} {after:?}");
        }
    }

    #[test]
    fn a_line_break_from_before_stays_where_it_is() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "a");
        driver.feed(HookKey::Enter);
        driver.hold(HookKey::Char('d'), true);
        let (_edit, plan) = driver.feed(HookKey::Back);
        assert_eq!((plan.backspaces, plan.text.as_str()), (1, ""));
    }

    #[test]
    fn keys_held_in_a_password_field_are_forgotten() {
        let mut driver = HookDriver::new(&telex_settings());
        for c in "tieengs".chars() {
            driver.hold(HookKey::Char(c), false);
        }
        driver.reset();
        assert_eq!(driver.text(), "");
        let (_edit, plan) = driver.feed(HookKey::Char('a'));
        assert_eq!((plan.backspaces, plan.plain), (0, Some('a')));
    }

    #[test]
    fn hook_boundary_commits_and_passes_boundary_through_plan() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieengs");
        let composed = driver.text();
        assert_eq!(composed, "ti\u{1ebf}ng");
        // Space commits: the word stands already, only the boundary is
        // typed, and the composition closes.
        let (edit, plan) = driver.feed(HookKey::Char(' '));
        assert!(edit.commit);
        assert!(plan.commit);
        assert_eq!((plan.backspaces, plan.text.as_str()), (0, " "));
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
    fn own_words_and_esc_work_on_the_hook_path() {
        use easykey_engine::private::WordRule;
        let mut driver = HookDriver::new(&telex_settings());
        driver.set_words(Arc::new(PrivateWords::from_words(
            [1, 2],
            [("as", WordRule::Keep)],
        )));
        driver.reset();
        feed_text(&mut driver, "as ");
        assert_eq!(driver.text(), "as ");
        for learn in [false, true] {
            driver.refresh(&Settings {
                learn_corrections: learn,
                ..telex_settings()
            });
            feed_text(&mut driver, "banr");
            driver.feed(HookKey::Esc);
            assert_eq!(driver.take_restored(), learn.then(|| "banr".to_string()));
            driver.reset();
        }
    }

    #[test]
    fn hook_settles_an_early_tone_at_the_word_break() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "sasnh");
        assert_eq!(driver.text(), "sasnh");
        let (_edit, plan) = driver.feed(HookKey::Char(' '));
        assert_eq!((plan.backspaces, plan.text.as_str()), (4, "\u{e1}nh "));
    }

    #[test]
    fn hook_enter_splits_into_text_plus_return_tap() {
        // The host must handle Enter natively (default buttons,
        // newlines): the plan taps Return instead of injecting a
        // Unicode CR.
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieengs");
        let (edit, plan) = driver.feed(HookKey::Enter);
        assert!(edit.commit);
        assert_eq!((plan.backspaces, plan.text.as_str()), (0, ""));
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
        assert_eq!((plan.backspaces, plan.text.as_str()), (1, "h\u{f4}ng "));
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
        for alone in ["Ctrl+Shift", "Ctrl+Alt+Shift", "Alt+Win"] {
            let chord = SwitchChord::parse(alone).unwrap();
            assert_eq!(chord.to_string(), alone);
            assert!(!chord.matches(0, true, true, true, false));
        }
        for bad in ["Z", "Shift", "Alt+", "Alt+Z+X", "Alt+Tab", "", "Alt+F25"] {
            assert_eq!(SwitchChord::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_chord_of_modifiers_counts_when_let_go_and_only_alone() {
        let chord = SwitchChord::parse("Ctrl+Alt+Shift");
        // Keys down and up as they come; how often the chord counted.
        let count = |keys: &[(u32, bool)]| {
            let (mut tap, mut held, mut times) = (ModifierTap::default(), 0u8, 0);
            for &(vk, down) in keys {
                times += u32::from(tap.key(vk, down, held, chord.as_ref()));
                if let Some(bit) = modifier_bit(vk) {
                    held = if down { held | bit } else { held & !bit };
                }
            }
            times
        };
        let (c, a, s) = (0xA2, 0xA4, 0xA0);
        let all = [(c, true), (a, true), (s, true)];
        let up = [(s, false), (c, false), (a, false)];
        let with = |middle: &[(u32, bool)]| [&all[..], middle, &up[..]].concat();
        assert_eq!(count(&with(&[])), 1);
        // Held down, the last key repeats.
        assert_eq!(count(&with(&[(s, true), (s, true)])), 1);
        assert_eq!(count(&[with(&[]), with(&[])].concat()), 2);
        // Ctrl+Alt+Shift+S belongs to the app.
        assert_eq!(count(&with(&[(0x53, true), (0x53, false)])), 0);
        // One is missing.
        assert_eq!(count(&[(c, true), (a, true), (a, false), (c, false)]), 0);
        // A letter before does not matter.
        assert_eq!(
            count(&[&[(0x53, true), (0x53, false)], &with(&[])[..]].concat()),
            1
        );
    }

    #[test]
    fn english_mode_leaves_every_key_to_the_app() {
        let mut settings = Settings {
            mode: Mode::English,
            ..telex_settings()
        };
        let mut driver = HookDriver::new(&settings);
        for key in [HookKey::Char('w'), HookKey::Char(' '), HookKey::Enter] {
            assert_eq!(driver.feed(key).1, OutputPlan::pass_through(), "{key:?}");
        }
        settings.shortcuts_in_english = true;
        driver.refresh(&settings);
        assert!(driver.feed(HookKey::Char('w')).1.suppressed);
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
    fn hook_backspace_and_esc_reach_the_host_when_there_is_no_word() {
        let mut driver = HookDriver::new(&telex_settings());
        for key in [HookKey::Back, HookKey::Esc] {
            assert_eq!(driver.feed(key).1, OutputPlan::pass_through(), "{key:?}");
        }
        // Esc with nothing to put back closes the dialog, not the word.
        feed_text(&mut driver, "nam");
        assert_eq!(driver.feed(HookKey::Esc).1, OutputPlan::pass_through());
        assert_eq!(driver.text(), "");
    }

    /// What the focused app shows after these keys: `<` Backspace, `~` Esc.
    fn typed(settings: &Settings, keys: &str) -> String {
        let mut driver = HookDriver::new(settings);
        let mut app: Vec<char> = Vec::new();
        for c in keys.chars() {
            let key = match c {
                '<' => HookKey::Back,
                '~' => HookKey::Esc,
                c => HookKey::Char(c),
            };
            let (_edit, plan) = driver.feed(key);
            if !plan.suppressed && c == '<' {
                app.pop();
            }
            app.truncate(app.len().saturating_sub(plan.backspaces));
            app.extend(plan.text.chars());
        }
        app.into_iter().collect()
    }

    #[test]
    fn the_chat_of_a_game_opens_and_closes() {
        let mut chat = ChatWatch::default();
        assert_eq!(chat.enter(true), None, "not in a game");
        chat.enter(false);
        chat.set_reach(Reach::Game);
        assert!(!chat.in_command(HookKey::Char('/')), "no chat is open");
        assert_eq!(chat.enter(true), Some(true));
        assert_eq!(chat.enter(true), None, "held down");
        assert_eq!(chat.enter(false), None);
        let typed = |chat: &mut ChatWatch, text: &str| -> Vec<bool> {
            text.chars()
                .map(|c| chat.in_command(HookKey::Char(c)))
                .collect()
        };
        assert_eq!(typed(&mut chat, "a /b"), [false; 4]);
        assert_eq!(chat.enter(true), Some(false));
        chat.enter(false);
        assert_eq!(chat.enter(true), Some(true));
        let raw = [true, true, true, false, false];
        assert_eq!(typed(&mut chat, "/w ab"), raw, "marks after the command");
        assert!(chat.leave());
        assert!(!chat.leave());
        assert_eq!(chat.reach(), Reach::Game);
    }

    #[test]
    fn hook_types_in_the_chosen_code_table() {
        for (encoding, combining_marks) in [
            (Encoding::Unicode, false),
            (Encoding::Unicode, true),
            (Encoding::Tcvn3, false),
            (Encoding::VniWindows, false),
        ] {
            let settings = Settings {
                encoding,
                combining_marks,
                ..telex_settings()
            };
            let table = hook_context(&settings).code_table;
            for (keys, text) in [
                ("tieengs vieetj ", "tiếng việt "),
                ("dduwowngf <", "đường"),
                ("dduwowngf <<<", "đườ"),
                ("dduwowngf ~", "dduwowngf "),
                ("ra dduwowngf <<<<<<<", "ra"),
            ] {
                assert_eq!(
                    typed(&settings, keys),
                    convert_code_table(text, table),
                    "{encoding:?} {keys}"
                );
            }
        }
    }

    #[test]
    fn hook_follows_the_typing_options() {
        let mut settings = shortcut_settings();
        assert_eq!(typed(&settings, "Ko fair cca. xin "), "Ko fair cca. xin ");
        settings.match_shortcut_case = true;
        settings.first_consonants = true;
        settings.quick_typing = true;
        settings.last_consonants = true;
        settings.sentence_caps = true;
        assert_eq!(
            typed(&settings, "Ko fair cca dag. xin "),
            "Kh\u{f4}ng ph\u{1ea3}i cha dang. Xin "
        );
        settings.esc_restore = false;
        assert_eq!(typed(&settings, "vieetj~ "), "vi\u{1ec7}t ");
    }

    #[test]
    fn quick_consonants_do_not_hide_punctuation_from_the_correction() {
        let mut settings = telex_settings();
        settings.mode = Mode::Mixed;
        settings.correct_previous = true;
        for quick in [false, true] {
            settings.first_consonants = quick;
            settings.last_consonants = quick;
            for end in " .,?!;:)-/".chars() {
                for (keys, words) in [
                    ("this the", "this the"),
                    ("this is", "this is"),
                    ("tieesng vieejt", "ti\u{1ebf}ng vi\u{1ec7}t"),
                ] {
                    assert_eq!(
                        typed(&settings, &format!("{keys}{end}")),
                        format!("{words}{end}")
                    );
                }
            }
        }
    }

    #[test]
    fn hook_command_key_ends_the_word() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieng");
        assert_eq!(driver.feed(HookKey::Command).1, OutputPlan::pass_through());
        // After Home, "s" must not rewrite the word it left.
        let (_edit, plan) = driver.feed(HookKey::Char('s'));
        assert_eq!((plan.backspaces, plan.text.as_str()), (0, "s"));
    }

    #[test]
    fn hook_backspace_edits_visible_word() {
        let mut driver = HookDriver::new(&telex_settings());
        feed_text(&mut driver, "tieengs");
        let (_edit, plan) = driver.feed(HookKey::Back);
        assert!(plan.suppressed);
        assert_eq!((plan.backspaces, plan.text.as_str()), (1, ""));
    }

    #[test]
    fn hook_english_mode_passes_through_literally() {
        let mut settings = telex_settings();
        settings.mode = Mode::English;
        let mut driver = HookDriver::new(&settings);
        let (_edit, plan) = feed_text(&mut driver, "tieengs");
        assert_eq!(plan, OutputPlan::pass_through());
        assert_eq!(driver.text(), "");
    }
}
