//! Windows edge for the hook fallback (thin adapter).
//!
//! Installs `WH_KEYBOARD_LL`, translates keystrokes to [`HookKey`],
//! feeds the [`HookDriver`], and executes [`OutputPlan`] as
//! backspace x N + `SendInput` (`KEYEVENTF_UNICODE`). All composition
//! policy lives in `hook`/`selector`/`legacy_guard`; this module only
//! adapts the OS.
//!
//! Feedback loop: injected input carries `INJECTED_MAGIC` in
//! `dwExtraInfo` and the callback ignores it, so our own `SendInput`
//! never re-enters the driver. `CapsLock` is passed through without
//! an engine feed: `ToUnicodeEx` already reflects the OS caps state
//! in the translated char, so feeding it would double-toggle the
//! engine's case latch. System keys (`WM_SYSKEYDOWN`, i.e. Alt
//! combinations) and Ctrl/Win chords pass through untouched.
//!
//! Clean-room: written from `docs/architecture.md` sections 2 and 4.
//! No 1.x code is in here (R-LIC-2).

#![cfg(windows)]

use crate::apps::Reach;
use crate::hook::{
    is_password_control, modifier_bit, ChatWatch, HookDriver, HookKey, ModifierTap, OutputPlan,
    SwitchChord,
};
use crate::password::{Answer, Kind, PasswordGate};
use crate::selector::{ActivePath, SelectorInputs};
use crate::settings::Settings;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Memory::VirtualLock;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetCurrentThreadId, GetProcessWorkingSetSize,
    SetProcessWorkingSetSize, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, MapVirtualKeyW, SendInput, ToUnicodeEx, HKL,
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC_EX, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN,
    VK_END, VK_ESCAPE, VK_HOME, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MEDIA_PLAY_PAUSE, VK_MENU, VK_NEXT, VK_NUMLOCK, VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT, VK_TAB, VK_UP, VK_VOLUME_MUTE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetAncestor, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetMessageW,
    GetWindowLongW, GetWindowThreadProcessId, PostMessageW, PostThreadMessageW,
    SendMessageTimeoutW, SetWindowsHookExW, UnhookWindowsHookEx, GA_ROOT, GUITHREADINFO, GWL_STYLE,
    HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, MSG, SMTO_ABORTIFHUNG, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP,
    WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_NCLBUTTONDOWN,
    WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_XBUTTONDOWN,
};

/// Marker placed in `dwExtraInfo` on our own injected input so the
/// low-level callback can tell it apart from physical keystrokes.
pub const INJECTED_MAGIC: usize = 0xE45_AFE_002;

/// Translates one low-level key event to a [`HookKey`]. Returns `None`
/// for key-up events and injected echoes (handled by the caller).
pub fn translate_hook_key(vk: u32, scan: u32, down: bool) -> HookKey {
    if !down {
        return HookKey::Other;
    }
    if is_modifier_key(vk) || is_media_key(vk) {
        return HookKey::Other;
    }
    // Ctrl/Win chords are shortcuts, not text: the host handles them,
    // Ctrl+Backspace included. AltGr
    // (Ctrl+Alt) still produces text via ToUnicodeEx, so it stays.
    let ctrl = modifier_down(VK_CONTROL);
    let alt = modifier_down(VK_MENU);
    let win = modifier_down(VK_LWIN) || modifier_down(VK_RWIN);
    // Alt-only chords (menu accelerators, Alt+Z) are commands, never
    // text: testing on Windows saw Alt+Z type 'z'.
    if win || (ctrl && !alt) || (alt && !ctrl) {
        return HookKey::Command;
    }
    if vk == VK_BACK as u32 {
        return HookKey::Back;
    }
    match to_unicode_char(vk, scan) {
        Some('\u{08}') => HookKey::Back,
        Some('\u{1B}') => HookKey::Esc,
        Some('\r') => HookKey::Enter,
        Some('\t') => HookKey::Tab,
        Some(c) if !c.is_control() => HookKey::Char(c),
        _ => HookKey::Command,
    }
}

/// Keys that only change what another key means. The low-level hook
/// reports the left and right ones apart.
fn is_modifier_key(vk: u32) -> bool {
    [
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
        VK_CAPITAL,
        VK_NUMLOCK,
        VK_SCROLL,
    ]
    .iter()
    .any(|key| u32::from(*key) == vk)
}

/// Volume and playback, from "mute" to "play": the word goes on after them.
fn is_media_key(vk: u32) -> bool {
    (u32::from(VK_VOLUME_MUTE)..=u32::from(VK_MEDIA_PLAY_PAUSE)).contains(&vk)
}

fn modifier_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

/// Does the app in front read this key as `c`? It may use another keyboard
/// layout than the shell.
fn host_reads(vk: u32, scan: u32, c: char) -> bool {
    let layout = unsafe {
        GetKeyboardLayout(GetWindowThreadProcessId(
            GetForegroundWindow(),
            std::ptr::null_mut(),
        ))
    };
    unicode_char_in(layout, vk, scan) == Some(c)
}

/// Japanese, Chinese or Korean is chosen for the app in front: its own
/// keyboard reads the letters there.
fn another_language_types() -> bool {
    const CHINESE: usize = 0x04;
    const JAPANESE: usize = 0x11;
    const KOREAN: usize = 0x12;
    let layout = unsafe {
        GetKeyboardLayout(GetWindowThreadProcessId(
            GetForegroundWindow(),
            std::ptr::null_mut(),
        ))
    };
    [CHINESE, JAPANESE, KOREAN].contains(&(layout as usize & 0x3FF))
}

fn to_unicode_char(vk: u32, scan: u32) -> Option<char> {
    unicode_char_in(unsafe { GetKeyboardLayout(0) }, vk, scan)
}

fn unicode_char_in(layout: HKL, vk: u32, scan: u32) -> Option<char> {
    // Leave the dead-key state alone: the host reads the key itself.
    const KEEP_STATE: u32 = 4;
    unsafe {
        let mut state = [0u8; 256];
        // Only these change which character a key gives. Each question costs
        // a call into Windows while the key waits, so ask no more.
        for key in [
            VK_SHIFT,
            VK_LSHIFT,
            VK_RSHIFT,
            VK_CONTROL,
            VK_LCONTROL,
            VK_RCONTROL,
            VK_MENU,
            VK_LMENU,
            VK_RMENU,
        ] {
            if modifier_down(key) {
                state[key as usize] = 0x80;
            }
        }
        state[VK_CAPITAL as usize] |= (GetKeyState(VK_CAPITAL as i32) & 1) as u8;
        let scan = if scan == 0 {
            MapVirtualKeyW(vk, MAPVK_VK_TO_VSC_EX)
        } else {
            scan
        };
        let mut buffer = [0u16; 4];
        let produced = ToUnicodeEx(
            vk,
            scan,
            state.as_ptr(),
            buffer.as_mut_ptr(),
            buffer.len() as i32,
            KEEP_STATE,
            layout,
        );
        if produced == 1 {
            char::from_u32(buffer[0] as u32)
        } else {
            None
        }
    }
}

/// Execute one [`OutputPlan`]: `backspaces` x Backspace key taps,
/// then the plan text as Unicode `SendInput` events, then the
/// trailing virtual-key tap (Return/Tab/arrows) when present. Every
/// injected event carries [`INJECTED_MAGIC`] so the hook callback
/// ignores it.
pub fn send_output_plan(plan: &OutputPlan) {
    send_plan(plan, false);
}

/// `completes`: the field puts the rest of an address after the caret and
/// selects it, so the first Backspace would only take that away. Selecting one
/// more letter to the left first makes it take both.
fn send_plan(plan: &OutputPlan, completes: bool) {
    if plan.is_noop() {
        return;
    }
    unsafe {
        let mut inputs: Vec<INPUT> =
            Vec::with_capacity(plan.backspaces * 2 + plan.text.encode_utf16().count() * 2 + 6);
        // With Shift held for a capital, only the arrow is missing.
        if completes && plan.backspaces > 0 {
            let shift = !modifier_down(VK_SHIFT);
            if shift {
                inputs.push(keybd_input(VK_SHIFT, 0, 0));
            }
            // Without this flag it is the arrow of the number pad, which
            // Windows does not combine with Shift.
            inputs.push(keybd_input(VK_LEFT, 0, KEYEVENTF_EXTENDEDKEY));
            inputs.push(keybd_input(
                VK_LEFT,
                0,
                KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
            ));
            if shift {
                inputs.push(keybd_input(VK_SHIFT, 0, KEYEVENTF_KEYUP));
            }
        }
        for _ in 0..plan.backspaces {
            push_vk_tap(&mut inputs, VK_BACK);
        }
        for unit in plan.text.encode_utf16() {
            push_unicode_char(&mut inputs, unit, false);
            push_unicode_char(&mut inputs, unit, true);
        }
        if let Some(vk) = plan.tap_vk {
            push_vk_tap(&mut inputs, vk);
        }
        if !inputs.is_empty() {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }
}

/// The app sees Alt or Win go down and up but not the key between them, and
/// would open its menu or the Start menu. A key that means nothing, pressed
/// before the release, keeps both closed.
fn hide_the_chord() {
    const UNASSIGNED: u16 = 0xE8;
    if ![VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(modifier_down) {
        return;
    }
    let mut inputs = Vec::with_capacity(2);
    push_vk_tap(&mut inputs, UNASSIGNED);
    let size = std::mem::size_of::<INPUT>() as i32;
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size) };
}

/// The text box of Notepad on Windows 11. While it checks spelling it falls
/// behind and reads all characters of one `SendInput` as the last of them.
/// A posted message carries its own character.
fn takes_posted_keys(control: HWND) -> Option<HWND> {
    (class_name(control) == "RichEditD2DPT").then_some(control)
}

/// [`send_output_plan`] with messages posted to `control`. False when
/// Windows refuses the first one; nothing is typed then.
fn post_output_plan(control: HWND, plan: &OutputPlan) -> bool {
    let taps = std::iter::repeat_n(VK_BACK, plan.backspaces).flat_map(posted_tap);
    let text = plan.text.encode_utf16().map(|c| (WM_CHAR, c as usize, 1));
    let messages = taps
        .chain(text)
        .chain(plan.tap_vk.into_iter().flat_map(posted_tap));
    for (index, (message, wparam, lparam)) in messages.enumerate() {
        let posted = unsafe { PostMessageW(control, message, wparam, lparam) } != 0;
        if !posted && index == 0 {
            return false;
        }
    }
    true
}

const CARET_KEYS: [u16; 9] = [
    VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_DELETE,
];

/// One of [`CARET_KEYS`] by itself. With Shift or Ctrl held it is left to
/// the app, which reads those keys from its own queue.
fn moves_the_caret(vk: u32) -> bool {
    CARET_KEYS.iter().any(|key| u32::from(*key) == vk)
        && ![VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
            .into_iter()
            .any(modifier_down)
}

/// The two messages of one key press, as the keyboard would send them.
fn posted_tap(vk: u16) -> [(u32, usize, isize); 2] {
    let scan = unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC_EX) } & 0xFF;
    let extended = CARET_KEYS.contains(&vk);
    let down = 1 | scan << 16 | u32::from(extended) << 24;
    let up = down | 0xC000_0000;
    [
        (WM_KEYDOWN, vk.into(), down as isize),
        (WM_KEYUP, vk.into(), up as isize),
    ]
}

fn push_vk_tap(inputs: &mut Vec<INPUT>, vk: u16) {
    inputs.push(keybd_input(vk, 0, 0));
    inputs.push(keybd_input(vk, 0, KEYEVENTF_KEYUP));
}

fn push_unicode_char(inputs: &mut Vec<INPUT>, unit: u16, key_up: bool) {
    let flags = KEYEVENTF_UNICODE | if key_up { KEYEVENTF_KEYUP } else { 0 };
    inputs.push(keybd_input(0, unit, flags));
}

fn keybd_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECTED_MAGIC,
            },
        },
    }
}

/// Returns true when a low-level hook event is our own injected
/// input and must be passed through without driver handling. Only
/// the magic marker counts: the OS `LLKHF_INJECTED` flag alone also
/// covers other senders (accessibility tools, the OSK), which must
/// still compose normally.
pub fn is_injected_echo(extra_info: usize, _flags: u32) -> bool {
    extra_info == INJECTED_MAGIC
}

/// Runtime state behind the `WH_KEYBOARD_LL` callback: the driver and the
/// path-ownership flag from the selector latch. `enabled` mirrors
/// the path selector for the current composition: while false the callback passes
/// everything through (TIP owns input, or the Legacy guard holds).
pub struct HookRuntime {
    pub driver: Mutex<HookDriver>,
    pub enabled: AtomicBool,
    /// Set by the mouse hook on any button press: the caret may have
    /// moved, so the next keystroke starts a fresh word.
    reset_pending: AtomicBool,
    /// Focused control seen on the previous keystroke (raw HWND).
    last_focus: AtomicUsize,
    /// Cached Win32 password verdict for `last_focus`.
    focus_is_password: AtomicBool,
    /// It answered that it is not one, so nobody else has to be asked.
    focus_is_plain_text: AtomicBool,
    /// UI Automation verdict for fields without a window of their own.
    password_gate: Mutex<PasswordGate>,
    /// A [`Kind`]: what the focused element is.
    kind: AtomicU8,
    /// Tab was what may have moved the focus last.
    moved_by_tab: AtomicBool,
    /// Legacy guard holds: the switch chord and input belong to Legacy.
    legacy_hold: AtomicBool,
    /// This version is marked bad (R-UPD-4): keys go through untouched.
    pass_through: AtomicBool,
    switch_chord: Mutex<Option<SwitchChord>>,
    convert_chord: Mutex<Option<SwitchChord>>,
    modifier_tap: Mutex<ModifierTap>,
    chat: Mutex<ChatWatch>,
    on_its_way: KeyOnItsWay,
    left_out: LeftOut,
    /// The two news that decide who types, from two threads: the
    /// shell's Legacy verdict and a TIP's focus report.
    news: Mutex<PathNews>,
}

/// The newest of both news. `enabled` is set from them in one place
/// ([`HookRuntime::hear`]), so the order they arrive in cannot leave
/// it stale. The hook thread never takes this lock; it only reads
/// `enabled`.
#[derive(Clone, Copy, Default, PartialEq)]
struct PathNews {
    legacy_hold: bool,
    tip_active: Option<bool>,
}

impl PathNews {
    fn hook_types(self) -> bool {
        let inputs = SelectorInputs {
            tip_active: self.tip_active,
            legacy_running: self.legacy_hold,
            secure_desktop: false,
        };
        inputs.decide().path == ActivePath::Hook
    }
}

/// Processes whose TIP does not count because they hung behind another app.
/// One may wake up and get the keys before the shell hears of it, and then
/// its TIP types.
#[derive(Default)]
struct LeftOut {
    any: AtomicBool,
    pids: Mutex<Vec<u32>>,
}

impl LeftOut {
    fn change(&self, change: impl FnOnce(&mut Vec<u32>)) {
        if let Ok(mut pids) = self.pids.lock() {
            change(&mut pids);
            self.any.store(!pids.is_empty(), Ordering::SeqCst);
        }
    }

    /// Does one of them get the keys? For the hook: waits for nobody. While
    /// the list changes the answer is yes, as letters typed twice are worse
    /// than one key without its mark.
    fn has_the_keys(&self, get_the_keys: impl FnOnce() -> [u32; 2]) -> bool {
        self.any.load(Ordering::SeqCst)
            && self.pids.try_lock().map_or(true, |pids| {
                get_the_keys().iter().any(|pid| pids.contains(pid))
            })
    }
}

/// Windows hands a key to the app only after the hook has let it go. What
/// EasyKey sends right then would overtake it, and the Backspaces would take
/// one letter too many. Once the hook hears of the next event, such as the
/// key coming up, the app has the key.
#[derive(Default)]
struct KeyOnItsWay {
    key: AtomicBool,
    /// Something waits for the key to arrive.
    awaited: AtomicBool,
}

impl KeyOnItsWay {
    fn let_go(&self) {
        self.key.store(true, Ordering::SeqCst);
    }

    /// The next event is here. True when what waited can go on.
    fn arrived(&self) -> bool {
        self.key.store(false, Ordering::SeqCst);
        self.awaited.swap(false, Ordering::SeqCst)
    }

    /// Must the caller wait for [`Self::arrived`]?
    fn must_wait(&self) -> bool {
        let wait = self.key.load(Ordering::SeqCst);
        self.awaited.store(wait, Ordering::SeqCst);
        wait
    }
}

impl HookRuntime {
    pub fn new(driver: HookDriver) -> Self {
        HookRuntime {
            driver: Mutex::new(driver),
            enabled: AtomicBool::new(false),
            reset_pending: AtomicBool::new(false),
            last_focus: AtomicUsize::new(0),
            focus_is_password: AtomicBool::new(false),
            focus_is_plain_text: AtomicBool::new(false),
            password_gate: Mutex::new(PasswordGate::default()),
            kind: AtomicU8::new(Kind::Text as u8),
            moved_by_tab: AtomicBool::new(false),
            legacy_hold: AtomicBool::new(false),
            pass_through: AtomicBool::new(false),
            switch_chord: Mutex::new(None),
            convert_chord: Mutex::new(None),
            modifier_tap: Mutex::default(),
            chat: Mutex::default(),
            on_its_way: KeyOnItsWay::default(),
            left_out: LeftOut::default(),
            news: Mutex::new(PathNews::default()),
        }
    }

    /// Apply current settings: engine context, shortcuts, switch chord.
    pub fn refresh(&self, settings: &Settings) {
        if let Ok(mut driver) = self.driver.lock() {
            driver.refresh(settings);
        }
        if let Ok(mut chord) = self.switch_chord.lock() {
            *chord = SwitchChord::parse(&settings.switch_keys);
        }
        if let Ok(mut chord) = self.convert_chord.lock() {
            *chord = SwitchChord::parse(&settings.convert_keys);
        }
    }

    /// Store one piece of news and set `enabled` from the newest of both.
    /// `enabled` is written under the lock too: of two threads that decide at
    /// the same time, the one with the older news must not write last.
    fn hear(&self, change: impl FnOnce(&mut PathNews)) {
        let Ok(mut news) = self.news.lock() else {
            return;
        };
        let before = *news;
        change(&mut news);
        let now = *news;
        self.legacy_hold.store(now.legacy_hold, Ordering::SeqCst);
        let enabled = now.hook_types();
        let changed = self.enabled.swap(enabled, Ordering::SeqCst) != enabled;
        drop(news);
        if now != before {
            tracing::info!(
                enabled,
                legacy_hold = now.legacy_hold,
                tip_active = ?now.tip_active,
                "who types"
            );
        }
        if changed {
            self.reset_driver();
            self.focus_may_move(false);
        }
    }

    /// Legacy guard verdict changed: hold or release the hook. The
    /// composition state is dropped either way. Whether the hook then
    /// types is decided with the newest TIP news in [`Self::hear`].
    pub fn set_legacy_hold(&self, hold: bool) {
        self.hear(|news| news.legacy_hold = hold);
        self.reset_driver();
    }

    /// A TIP gained or lost the text that has the focus (`None`: no TIP has
    /// said anything yet). `left_out`: processes whose TIP is not counted in
    /// that and may type all the same once they are in front.
    pub fn set_tip_active(&self, tip_active: Option<bool>, left_out: &[u32]) {
        // First the new ones too, and those that count again until the hook
        // is off: it must not type for a moment in between.
        self.left_out.change(|pids| pids.extend(left_out));
        self.hear(|news| news.tip_active = tip_active);
        self.left_out.change(|pids| *pids = left_out.to_vec());
    }

    /// Is it the hook that types the next key?
    fn types(&self, get_the_keys: impl FnOnce() -> [u32; 2]) -> bool {
        if !self.enabled.load(Ordering::SeqCst) || self.pass_through.load(Ordering::SeqCst) {
            return false;
        }
        if self.left_out.has_the_keys(get_the_keys) {
            self.reset_driver();
            return false;
        }
        true
    }

    /// Start from one path decision, so the hook is active only when
    /// the selector chose Hook.
    pub fn from_latch(driver: HookDriver, inputs: SelectorInputs) -> Self {
        let runtime = Self::new(driver);
        runtime.init_from_inputs(inputs);
        runtime
    }

    /// Seed both news at once, without dropping a word or a field:
    /// there is none yet.
    pub fn init_from_inputs(&self, inputs: SelectorInputs) {
        if let Ok(mut news) = self.news.lock() {
            news.legacy_hold = inputs.legacy_running;
            news.tip_active = inputs.tip_active;
            self.legacy_hold.store(news.legacy_hold, Ordering::SeqCst);
            self.enabled.store(news.hook_types(), Ordering::SeqCst);
        }
    }

    fn reset_driver(&self) {
        if let Ok(mut driver) = self.driver.lock() {
            driver.reset();
        }
    }

    fn is(&self, kind: Kind) -> bool {
        self.kind.load(Ordering::SeqCst) == kind as u8
    }

    /// Switch chord check on the raw key-down, before translation.
    fn takes_chord(&self, chord: &Mutex<Option<SwitchChord>>, vk: u32) -> bool {
        let chord = chord.lock().ok().and_then(|chord| *chord);
        let Some(chord) = chord.filter(|chord| chord.vk == vk) else {
            return false;
        };
        chord.matches(
            vk,
            modifier_down(VK_CONTROL),
            modifier_down(VK_MENU),
            modifier_down(VK_SHIFT),
            modifier_down(VK_LWIN) || modifier_down(VK_RWIN),
        )
    }

    /// The same for a chord of modifiers alone, which counts on release.
    fn take_modifier_chord(&self, vk: u32, down: bool) -> bool {
        let held = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .into_iter()
            .filter(|vk| modifier_down(*vk))
            .filter_map(|vk| modifier_bit(vk.into()))
            .fold(0, |all, bit| all | bit);
        let chord = self.switch_chord.lock().ok().and_then(|chord| *chord);
        self.modifier_tap
            .lock()
            .is_ok_and(|mut tap| tap.key(vk, down, held, chord.as_ref()))
    }

    fn switch_mode(&self) {
        self.reset_driver();
        hide_the_chord();
        if let Some(handler) = SWITCH_HANDLER.get() {
            handler();
        }
    }

    /// Track the focused control. A focus change resets the engine
    /// (the old word is gone) and re-probes the password verdict.
    fn observe_focus(&self) {
        let focus = focused_control();
        if self.last_focus.swap(focus as usize, Ordering::SeqCst) != focus as usize {
            self.reset_driver();
            let password = control_is_password(focus);
            self.focus_is_password
                .store(password == Some(true), Ordering::SeqCst);
            self.focus_is_plain_text
                .store(password == Some(false), Ordering::SeqCst);
        }
        if self.reset_pending.swap(false, Ordering::SeqCst) {
            self.reset_driver();
        }
        let stale = self
            .password_gate
            .lock()
            .is_ok_and(|gate| gate.is_stale_for(focus as usize));
        if stale {
            self.focus_may_move(false);
        }
    }

    /// Probing costs the focused app some work, so ask only while the
    /// hook is the path that types.
    fn password_check_on(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// Focus moved or is about to: drop the old verdict, ask again.
    fn focus_may_move(&self, tab: bool) {
        if !self.password_check_on() {
            return;
        }
        self.moved_by_tab.store(tab, Ordering::SeqCst);
        self.kind.store(Kind::Text as u8, Ordering::SeqCst);
        let window = focused_control();
        if let Ok(mut gate) = self.password_gate.lock() {
            if is_browser(window) {
                gate.will_answer(window as usize);
            }
            gate.invalidate(now_ms());
        }
        crate::password_win::request();
    }

    fn password_question(&self) -> Option<PasswordQuestion> {
        if !self.password_check_on() {
            return None;
        }
        let gate = *self.password_gate.lock().ok()?;
        let window = focused_control() as usize;
        Some(PasswordQuestion {
            generation: gate.generation(),
            window,
            known: gate.knows(window),
            in_doubt: gate.is_in_doubt(),
            // A Tab from before the doubt has nothing to do with it.
            tab: self.moved_by_tab.load(Ordering::SeqCst) && !gate.is_in_doubt(),
            waiting_since: gate.waiting_since(),
        })
    }

    /// See [`PasswordGate::doubt`].
    fn focus_in_doubt(&self, now_ms: u64, told: bool) {
        if !self.password_check_on() {
            return;
        }
        let window = focused_control();
        if let Ok(mut gate) = self.password_gate.lock() {
            if is_browser(window) {
                gate.will_answer(window as usize);
            }
            gate.doubt(now_ms, window as usize, told);
        }
    }

    /// An app told of a focus move in `window` that it made at `at_ms`. Its
    /// next key may go into a password already, if it is the app in front.
    fn focus_told(&self, at_ms: u64, window: HWND) {
        let root = unsafe { GetAncestor(window, GA_ROOT) };
        if !root.is_null() && root == unsafe { GetForegroundWindow() } {
            self.focus_in_doubt(at_ms, true);
        }
    }

    fn on_hook_event(&self, vk: u32, scan: u32, down: bool, extra_info: usize, flags: u32) -> bool {
        // Swallow only owned keystrokes the driver consumes.
        // Everything else (ups, our own echoes, pass-through path,
        // keys the engine never sees) flows to CallNextHookEx.
        if is_injected_echo(extra_info, flags) {
            return false;
        }
        part::start();
        if self.on_its_way.arrived() {
            tell_hook_thread(WM_SETTLE);
        }
        let swallowed = self.on_key(vk, scan, down);
        part::done("rest");
        if down && !swallowed {
            self.on_its_way.let_go();
        }
        swallowed
    }

    fn on_key(&self, vk: u32, scan: u32, down: bool) -> bool {
        let legacy = self.legacy_hold.load(Ordering::SeqCst);
        if self.reach() == Reach::Nothing {
            return false;
        }
        if self.take_modifier_chord(vk, down) && !legacy {
            self.switch_mode();
        }
        let chat = self.watch_chat(vk, down);
        if !down {
            return false;
        }
        if !legacy && self.takes_chord(&self.switch_chord, vk) {
            self.switch_mode();
            return true;
        }
        if self.reach() != Reach::Game && self.takes_chord(&self.convert_chord, vk) {
            hide_the_chord();
            if let Some(handler) = CONVERT_HANDLER.get() {
                handler();
            }
            return true;
        }
        if chat == Some(false) && vk == VK_ESCAPE as u32 {
            // The game closes its chat with this key, so it must get it.
            self.reset_driver();
            tell_chat(false);
            return false;
        }
        part::done("chords");
        let swallowed = (chat.is_some() || self.reach() != Reach::Game) && self.type_key(vk, scan);
        if let Some(open) = chat {
            // After the key: Enter still ends the last word of the chat.
            tell_chat(open);
        }
        swallowed
    }

    fn reach(&self) -> Reach {
        self.chat
            .lock()
            .map_or(Reach::Everything, |chat| chat.reach())
    }

    /// Did this key open (`true`) or close the chat of a game?
    fn watch_chat(&self, vk: u32, down: bool) -> Option<bool> {
        let enter = vk == VK_RETURN as u32;
        if !enter && !(down && vk == VK_ESCAPE as u32) {
            return None;
        }
        // Alt+Enter is full screen.
        if [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
            .into_iter()
            .any(modifier_down)
        {
            return None;
        }
        let mut chat = self.chat.lock().ok()?;
        if enter {
            chat.enter(down)
        } else {
            chat.leave().then_some(false)
        }
    }

    /// Runs on the thread of the hooks, so no key comes in between.
    fn settle(&self) {
        let elsewhere = self.reset_pending.load(Ordering::SeqCst)
            || self.focus_is_password.load(Ordering::SeqCst)
            || self.password_gate.lock().map_or(true, |gate| {
                gate.is_waiting() || gate.holds_raw(now_ms(), focused_control() as usize)
            });
        let types = self.types(processes_with_the_keys);
        // With one of these down, a sent key would be a command.
        let command = [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
            .into_iter()
            .any(modifier_down);
        if elsewhere || !types || command || self.on_its_way.must_wait() {
            return;
        }
        let plan = self
            .driver
            .lock()
            .ok()
            .and_then(|mut driver| driver.settle());
        if let Some(plan) = plan {
            send_plan(&plan, self.is(Kind::Completes));
        }
    }

    fn type_key(&self, vk: u32, scan: u32) -> bool {
        if !self.types(processes_with_the_keys) {
            return false;
        }
        if another_language_types() {
            self.reset_driver();
            return false;
        }
        part::done("layout");
        self.observe_focus();
        part::done("focus");
        let posts_to = takes_posted_keys(focused_control());
        // Password fields never compose: raw keys reach the host.
        let (raw, waiting, in_doubt) = if self.focus_is_password.load(Ordering::SeqCst) {
            (true, false, false)
        } else if posts_to.is_some() || self.focus_is_plain_text.load(Ordering::SeqCst) {
            // The box owns a window, so that check has the answer. The other
            // one waits for the app, which may be busy.
            (false, false, false)
        } else {
            // One look for all: the answer may come at any moment.
            self.password_gate
                .lock()
                .map_or((true, false, false), |gate| {
                    (
                        gate.holds_raw(now_ms(), focused_control() as usize),
                        gate.is_waiting(),
                        gate.is_in_doubt(),
                    )
                })
        };
        part::done("password");
        if waiting && !raw && !in_doubt {
            tracing::info!("typing without an answer about the field");
        }
        if vk == VK_TAB as u32 {
            self.focus_may_move(true);
        }
        if vk == VK_RETURN as u32 {
            // From the address bar into the page, or from a name to its
            // password.
            self.kind.store(Kind::Text as u8, Ordering::SeqCst);
            self.focus_in_doubt(now_ms(), false);
            crate::password_win::request();
        }
        // A new name for a file has a text box with a window of its own.
        if self.is(Kind::List) && !self.focus_is_plain_text.load(Ordering::SeqCst) {
            self.reset_driver();
            return false;
        }
        part::done("log");
        let key = translate_hook_key(vk, scan, true);
        part::done("character");
        if self.chat.lock().is_ok_and(|mut chat| chat.in_command(key)) {
            self.reset_driver();
            return false;
        }
        if raw {
            match self.driver.lock() {
                Ok(mut driver) if waiting => driver.hold(key, in_doubt),
                Ok(mut driver) => driver.reset(),
                Err(_) => {}
            }
            return false;
        }
        let driver = self.driver.lock();
        part::done("turn");
        let plan = match driver {
            Ok(driver) if driver.leaves_keys_alone() => return false,
            Ok(mut driver) => {
                let plan = driver.feed(key).1;
                if let (Some(word), Some(handler)) =
                    (driver.take_restored(), RESTORED_HANDLER.get())
                {
                    handler(word);
                }
                plan
            }
            Err(_) => return false,
        };
        part::done("engine");
        if let Some(control) = posts_to {
            // Posted keys overtake real ones, so every key that types goes
            // the same way, also one that changes nothing before it.
            let plan = match key {
                HookKey::Back if !plan.suppressed => OutputPlan {
                    backspaces: 1,
                    suppressed: true,
                    ..plan
                },
                HookKey::Command if moves_the_caret(vk) => OutputPlan {
                    tap_vk: Some(vk as u16),
                    suppressed: true,
                    ..plan
                },
                _ => plan,
            };
            if !plan.suppressed {
                return false;
            }
            if !post_output_plan(control, &plan) {
                send_output_plan(&plan);
            }
            return true;
        }
        if !plan.suppressed || plan.plain.is_some_and(|c| host_reads(vk, scan, c)) {
            return false;
        }
        send_plan(&plan, self.is(Kind::Completes));
        part::done("send");
        true
    }
}

static SHARED_RUNTIME: AtomicUsize = AtomicUsize::new(0);

type SwitchHandler = Box<dyn Fn() + Send + Sync>;
static SWITCH_HANDLER: OnceLock<SwitchHandler> = OnceLock::new();

/// Register the shell callback run when a switch chord fires. The shell
/// knows the mode in use, picks the next one and calls [`refresh_shared`],
/// which feeds it back to the driver.
pub fn set_switch_handler(handler: SwitchHandler) {
    let _ = SWITCH_HANDLER.set(handler);
}

static CONVERT_HANDLER: OnceLock<SwitchHandler> = OnceLock::new();

/// Register the shell callback for the keys that convert the copied text.
pub fn set_convert_handler(handler: SwitchHandler) {
    let _ = CONVERT_HANDLER.set(handler);
}

type ChatHandler = Box<dyn Fn(bool) + Send + Sync>;
static CHAT_HANDLER: OnceLock<ChatHandler> = OnceLock::new();

/// Register the shell callback for the chat of a game that opens (`true`)
/// or closes. The shell answers with [`refresh_shared`].
pub fn set_chat_handler(handler: ChatHandler) {
    let _ = CHAT_HANDLER.set(handler);
}

fn tell_chat(open: bool) {
    if let Some(handler) = CHAT_HANDLER.get() {
        handler(open);
    }
}

type RestoredHandler = Box<dyn Fn(String) + Send + Sync>;
static RESTORED_HANDLER: OnceLock<RestoredHandler> = OnceLock::new();

/// Register the shell callback for a word taken back with Esc. It runs
/// inside the hook, so it only hands the word on.
pub fn set_restored_handler(handler: RestoredHandler) {
    let _ = RESTORED_HANDLER.set(handler);
}

/// Give the installed hook the user's own words.
pub fn set_words_shared(words: Arc<easykey_engine::private::PrivateWords>) {
    if let Some(runtime) = shared() {
        if let Ok(mut driver) = runtime.driver.lock() {
            driver.set_words(words);
        }
    }
}

fn shared() -> Option<&'static HookRuntime> {
    let ptr = SHARED_RUNTIME.load(Ordering::SeqCst) as *const HookRuntime;
    // SAFETY: the pointer comes from an `Arc` that is never released
    // (see `install_for_shared`).
    unsafe { ptr.as_ref() }
}

/// See [`HookRuntime::set_tip_active`].
pub fn set_tip_active_shared(tip_active: Option<bool>, left_out: &[u32]) {
    if let Some(runtime) = shared() {
        runtime.set_tip_active(tip_active, left_out);
    }
}

/// The kill switch, for the hook path. The TIP reads the registry itself.
pub fn set_pass_through_shared(on: bool) {
    if let Some(runtime) = shared() {
        runtime.pass_through.store(on, Ordering::SeqCst);
        runtime.reset_driver();
    }
}

/// Push settings to the installed hook (no-op before install). Called
/// from every settings write path so tray/Settings/switch-chord mode
/// changes reach the hook engine.
pub fn refresh_shared(settings: &Settings, reach: Reach) {
    if let Some(runtime) = shared() {
        if let Ok(mut chat) = runtime.chat.lock() {
            chat.set_reach(reach);
        }
        runtime.refresh(settings);
    }
}

/// What the password worker should look at.
pub(crate) struct PasswordQuestion {
    pub generation: u32,
    /// The focused window.
    pub window: usize,
    /// See [`PasswordGate::waiting_since`].
    pub waiting_since: Option<u64>,
    /// See [`PasswordGate::knows`].
    pub known: bool,
    pub tab: bool,
    /// See [`PasswordGate::doubt`].
    pub in_doubt: bool,
}

/// `None` while no check is wanted.
pub(crate) fn password_question() -> Option<PasswordQuestion> {
    shared()?.password_question()
}

/// See [`HookRuntime::focus_told`].
pub(crate) fn focus_told(at_ms: u64, window: HWND) {
    if let Some(runtime) = shared() {
        runtime.focus_told(at_ms, window);
    }
}

pub(crate) fn password_answer(generation: u32, window: usize, answer: Answer, kind: Kind) {
    if let Some(runtime) = shared() {
        if let Ok(mut gate) = runtime.password_gate.lock() {
            if gate.generation() == generation {
                runtime.kind.store(kind as u8, Ordering::SeqCst);
            }
            if gate.resolve(generation, window, answer) && answer == Answer::NotPassword {
                tell_hook_thread(WM_SETTLE);
            }
        }
    }
}

pub(crate) fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// The processes of the focused control and of the window in front.
fn processes_with_the_keys() -> [u32; 2] {
    [focused_control(), unsafe { GetForegroundWindow() }].map(|window| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        pid
    })
}

fn focused_control() -> HWND {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_null() {
            return foreground;
        }
        let thread = GetWindowThreadProcessId(foreground, std::ptr::null_mut());
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(thread, &mut info) != 0 && !info.hwndFocus.is_null() {
            info.hwndFocus
        } else {
            foreground
        }
    }
}

fn class_name(hwnd: HWND) -> String {
    let mut class = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..len.max(0) as usize])
}

/// Chrome, Edge, Firefox and the apps made from them.
fn is_browser(hwnd: HWND) -> bool {
    let class = class_name(hwnd);
    class.starts_with("Chrome_") || class.starts_with("Mozilla")
}

/// `None` when the control cannot tell: not a text box of Windows, or its
/// app is busy.
fn control_is_password(hwnd: HWND) -> Option<bool> {
    const EM_GETPASSWORDCHAR: u32 = 0x00D2;
    if hwnd.is_null() {
        return None;
    }
    unsafe {
        let class = class_name(hwnd);
        if !class.to_ascii_lowercase().contains("edit") {
            return None;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let mut password_char: usize = 0;
        // Bounded cross-process query: a hung host cannot stall the
        // low-level hook past 30 ms.
        let answered = SendMessageTimeoutW(
            hwnd,
            EM_GETPASSWORDCHAR,
            0,
            0,
            SMTO_ABORTIFHUNG,
            30,
            &mut password_char,
        ) != 0;
        let password = is_password_control(&class, style, password_char as u32);
        (password || answered).then_some(password)
    }
}

/// A fault in here must not end the program: the key or click goes on to the
/// app, and the next word starts afresh.
fn guarded(callback: impl FnOnce() -> bool) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(callback)).unwrap_or_else(|_| {
        tracing::error!("a fault while handling a key or click");
        if let Some(runtime) = shared() {
            runtime.driver.clear_poison();
            runtime.password_gate.clear_poison();
            runtime.modifier_tap.clear_poison();
            runtime.chat.clear_poison();
            runtime.switch_chord.clear_poison();
            runtime.convert_chord.clear_poison();
            runtime.reset_pending.store(true, Ordering::SeqCst);
        }
        false
    })
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded(|| {
        on_mouse_event(code, wparam as u32);
        false
    });
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

fn on_mouse_event(code: i32, message: u32) {
    if code == HC_ACTION as i32 && message != WM_MOUSEMOVE {
        if let Some(runtime) = shared() {
            if let Ok(mut tap) = runtime.modifier_tap.lock() {
                tap.spoil();
            }
        }
    }
    if code == HC_ACTION as i32
        && matches!(
            message,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_NCLBUTTONDOWN
        )
    {
        if let Some(runtime) = shared() {
            runtime.reset_pending.store(true, Ordering::SeqCst);
            if runtime.chat.lock().is_ok_and(|mut chat| chat.leave()) {
                tell_chat(false);
            }
            runtime.focus_may_move(false);
        }
    }
}

/// Windows reads a page of the program from the disk when it is first used,
/// and drops pages nobody used for a while. On a busy disk a word that was not
/// typed lately then holds its key for a second. The word lists are less than
/// a megabyte, so they stay in memory.
fn keep_word_lists() -> bool {
    let lists = easykey_engine::dict::word_lists();
    let size: usize = lists.iter().map(|list| list.len() + 2 * 4096).sum();
    // SAFETY: the lists are part of the program and stay where they are.
    unsafe {
        let process = GetCurrentProcess();
        let (mut least, mut most) = (0, 0);
        // A process may only keep what fits in the least it always has.
        let kept = GetProcessWorkingSetSize(process, &mut least, &mut most) != 0
            && SetProcessWorkingSetSize(process, least + size, most + size) != 0
            && lists
                .iter()
                .all(|list| VirtualLock(list.as_ptr().cast(), list.len()) != 0);
        if !kept {
            let error = std::io::Error::last_os_error();
            tracing::warn!(%error, "the word lists may leave the memory");
        }
        kept
    }
}

/// Share the runtime with the hook callbacks, then install them. Returns
/// once they are in place, or false when Windows refuses the keyboard one.
/// They stay until the process ends, and so does the runtime.
///
/// Windows holds the pointer still until the mouse hook has returned, and it
/// calls the hooks on the thread that installed them. So they get a thread
/// that does nothing else: on the one that draws, each frame of our own
/// windows would make the pointer stutter.
pub fn install_for_shared(runtime: &Arc<HookRuntime>) -> bool {
    SHARED_RUNTIME.store(Arc::into_raw(runtime.clone()) as usize, Ordering::SeqCst);
    crate::password_win::start();
    // Not on the thread of the hooks: this reads the disk.
    std::thread::spawn(keep_word_lists);
    let (installed, answer) = std::sync::mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("easykey2-hooks".into())
        .spawn(move || unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let mut hooks = set_hooks();
            HOOK_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
            let _ = installed.send(hooks.is_some());
            // Windows runs the hooks inside this call.
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                if message.message == WM_SETTLE {
                    guarded(|| {
                        if let Some(runtime) = shared() {
                            runtime.settle();
                        }
                        false
                    });
                }
                if message.message != WM_RENEW {
                    continue;
                }
                // The new ones first: no key can come between.
                if let Some(new) = set_hooks() {
                    if let Some(old) = hooks.replace(new) {
                        old.into_iter().for_each(|hook| {
                            UnhookWindowsHookEx(hook);
                        });
                    }
                }
            }
        });
    thread.is_ok() && answer.recv().unwrap_or(false)
}

/// Which part of the work on a key took the longest, to tell where it waited.
/// Only the thread of the hooks asks.
mod part {
    use std::cell::Cell;

    thread_local! {
        static LAST: Cell<u64> = const { Cell::new(0) };
        static LONGEST: Cell<(&str, u64)> = const { Cell::new(("", 0)) };
    }

    pub fn start() {
        LAST.set(super::now_ms());
        LONGEST.set(("", 0));
    }

    /// The part `name` ends here.
    pub fn done(name: &'static str) {
        let now = super::now_ms();
        let took = now.saturating_sub(LAST.replace(now));
        if took > LONGEST.get().1 {
            LONGEST.set((name, took));
        }
    }

    pub fn longest() -> (&'static str, u64) {
        LONGEST.get()
    }
}

/// Windows gives a key to the app without its marks after about a second.
const SLOW_KEY_MS: u32 = 200;
const WM_RENEW: u32 = WM_APP + 1;
/// A field turned out to hold no password.
const WM_SETTLE: u32 = WM_APP + 2;
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);

unsafe fn set_hooks() -> Option<[HHOOK; 2]> {
    let none = std::ptr::null_mut();
    let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_proc), none, 0);
    if keyboard.is_null() {
        return None;
    }
    Some([
        keyboard,
        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), none, 0),
    ])
}

/// Windows takes a hook away, and tells nobody, when a busy computer made it
/// answer late a few times. So it is set again each time another app comes to
/// the front.
pub fn renew_hooks() {
    tell_hook_thread(WM_RENEW);
}

fn tell_hook_thread(message: u32) {
    let thread = HOOK_THREAD.load(Ordering::SeqCst);
    if thread != 0 {
        unsafe { PostThreadMessageW(thread, message, 0, 0) };
    }
}

unsafe extern "system" fn low_level_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let swallow = if code == HC_ACTION as i32 {
        let event = &*(lparam as *const KBDLLHOOKSTRUCT);
        let down = wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN;
        let ptr = SHARED_RUNTIME.load(Ordering::SeqCst) as *const HookRuntime;
        if !ptr.is_null() {
            let start = now_ms();
            let swallow = guarded(|| {
                (*ptr).on_hook_event(
                    event.vkCode,
                    event.scanCode,
                    down,
                    event.dwExtraInfo,
                    event.flags,
                )
            });
            // `time` is the low half of the same clock. Never which key.
            let (before, inside) = ((start as u32).wrapping_sub(event.time), now_ms() - start);
            if event.time != 0 && before < u32::MAX / 2 && before > SLOW_KEY_MS
                || inside > u64::from(SLOW_KEY_MS)
            {
                let (part, took) = part::longest();
                tracing::warn!(before, inside, part, took, "a key waited, in ms");
            }
            swallow
        } else {
            false
        }
    } else {
        false
    };
    if swallow {
        1 as LRESULT
    } else {
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hook::HookDriver;
    use crate::settings::Settings;
    use std::sync::atomic::Ordering;

    /// Windows holds the pointer still while a mouse hook is not answered.
    #[test]
    fn windows_keeps_the_word_lists_in_memory() {
        assert!(keep_word_lists());
    }

    #[test]
    fn the_pointer_does_not_wait_for_the_thread_that_draws() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT,
        };
        let runtime = Arc::new(HookRuntime::new(HookDriver::new(&Settings::default())));
        assert!(install_for_shared(&runtime));
        // This thread, which installed the hooks, is busy from here on.
        let moves = std::thread::spawn(|| {
            let started = std::time::Instant::now();
            for step in 0..20 {
                let input = INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: if step % 2 == 0 { 1 } else { -1 },
                            dy: 0,
                            mouseData: 0,
                            dwFlags: MOUSEEVENTF_MOVE,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                };
                let size = std::mem::size_of::<INPUT>() as i32;
                assert_eq!(unsafe { SendInput(1, &input, size) }, 1);
            }
            started.elapsed()
        });
        std::thread::sleep(std::time::Duration::from_secs(2));
        let took = moves.join().unwrap();
        println!("20 moves took {took:?}");
        assert!(took < std::time::Duration::from_millis(500), "{took:?}");

        // Nor does a key wait long for its marks. `SendInput` returns after
        // the hooks have.
        runtime.enabled.store(true, Ordering::SeqCst);
        let mut times = Vec::new();
        for key in "TIEENGS VIEETJ RAATS NHANH ".repeat(20).bytes() {
            let question = password_question().unwrap();
            password_answer(
                question.generation,
                question.window,
                Answer::NotPassword,
                Kind::Text,
            );
            for flags in [0, KEYEVENTF_KEYUP] {
                let mut input = keybd_input(key.into(), 0, flags);
                input.Anonymous.ki.dwExtraInfo = 0;
                let size = std::mem::size_of::<INPUT>() as i32;
                let started = std::time::Instant::now();
                assert_eq!(unsafe { SendInput(1, &input, size) }, 1);
                if flags == 0 {
                    times.push(started.elapsed());
                }
            }
        }
        runtime.enabled.store(false, Ordering::SeqCst);
        times.sort();
        let (middle, slow) = (times[times.len() / 2], times[times.len() * 95 / 100]);
        println!(
            "a key took {middle:?}, 1 of 20 {slow:?} or more, at most {:?}",
            times.last()
        );
        assert!(middle < std::time::Duration::from_millis(5), "{middle:?}");
    }

    /// A hook that types, in a field that is known to hold no password. No
    /// hook is set, and nobody else sees this one.
    fn typing_runtime() -> HookRuntime {
        let runtime = HookRuntime::new(HookDriver::new(&Settings::default()));
        runtime.enabled.store(true, Ordering::SeqCst);
        let mut gate = runtime.password_gate.lock().unwrap();
        let generation = gate.invalidate(0);
        gate.resolve(generation, focused_control() as usize, Answer::NotPassword);
        drop(gate);
        runtime
    }

    #[test]
    fn the_hook_passes_keys_to_an_app_whose_tip_was_left_out() {
        let runtime = HookRuntime::new(HookDriver::new(&Settings::default()));
        let begin_word = || {
            let mut driver = runtime.driver.lock().unwrap();
            driver.feed(HookKey::Char('a'));
            assert!(!driver.text().is_empty());
        };
        // Nobody is left out: nobody looks who gets the keys.
        runtime.set_tip_active(Some(false), &[]);
        begin_word();
        assert!(runtime.types(|| panic!("a look for nothing")));
        assert!(!runtime.driver.lock().unwrap().text().is_empty());
        // 10 is left out and behind: the hook types.
        runtime.set_tip_active(Some(false), &[10]);
        begin_word();
        assert!(runtime.types(|| [20, 20]));
        assert!(!runtime.driver.lock().unwrap().text().is_empty());
        // It is in front before the shell knows, itself or inside another.
        assert!(!runtime.types(|| [10, 10]));
        assert!(runtime.driver.lock().unwrap().text().is_empty());
        assert!(!runtime.types(|| [10, 20]));
        assert!(!runtime.types(|| [20, 10]));
        // The list changes right now: the key does not wait.
        let changing = runtime.left_out.pids.lock().unwrap();
        assert!(!runtime.types(|| [20, 20]));
        drop(changing);
        // It counts again, and goes.
        runtime.set_tip_active(Some(true), &[]);
        assert!(!runtime.types(|| [20, 20]));
        runtime.set_tip_active(Some(false), &[]);
        assert!(runtime.types(|| panic!("a look for nothing")));
    }

    #[test]
    fn enter_is_not_judged_as_the_tab_before_it() {
        let runtime = typing_runtime();
        runtime.focus_may_move(true);
        let question = runtime.password_question().unwrap();
        assert!(question.tab && !question.in_doubt);
        runtime.password_gate.lock().unwrap().resolve(
            question.generation,
            question.window,
            Answer::NotPassword,
        );
        runtime.focus_in_doubt(now_ms(), false);
        let question = runtime.password_question().unwrap();
        assert!(question.in_doubt && !question.tab);
    }

    #[test]
    fn only_the_app_in_front_puts_its_field_in_doubt() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow};
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let none = std::ptr::null_mut();
        // SAFETY: a window of this thread, never shown, that goes at the end.
        let behind = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                none,
                none,
                none,
                std::ptr::null(),
            )
        };
        assert!(!behind.is_null());
        let doubts = |window| {
            let runtime = typing_runtime();
            runtime.focus_told(now_ms(), window);
            let gate = runtime.password_gate.lock().unwrap();
            gate.is_in_doubt()
        };
        assert!(!doubts(behind));
        unsafe { DestroyWindow(behind) };
        // Nothing may be in front on a server, or another app comes there.
        let front = unsafe { GetForegroundWindow() };
        let doubted = doubts(front);
        if !front.is_null() && front == unsafe { GetForegroundWindow() } {
            assert!(doubted);
        }
    }

    #[test]
    fn what_easykey_sends_does_not_overtake_a_key() {
        let key = KeyOnItsWay::default();
        assert!(!key.must_wait());
        key.let_go();
        assert!(key.must_wait());
        assert!(key.arrived(), "it goes on with the next event");
        assert!(!key.must_wait());
        key.let_go();
        assert!(!key.arrived(), "nothing waited");
    }

    #[test]
    fn latch_init_sets_enabled_correctly() {
        let inputs = SelectorInputs {
            tip_active: Some(false),
            legacy_running: false,
            secure_desktop: false,
        };
        let decision = inputs.decide();
        let runtime = HookRuntime::from_latch(HookDriver::new(&Settings::default()), inputs);
        assert_eq!(
            runtime.enabled.load(Ordering::SeqCst),
            decision.path == ActivePath::Hook
        );
        // TIP active -> idle
        let tip_inputs = SelectorInputs {
            tip_active: Some(true),
            legacy_running: false,
            secure_desktop: false,
        };
        let tip_runtime =
            HookRuntime::from_latch(HookDriver::new(&Settings::default()), tip_inputs);
        assert!(!tip_runtime.enabled.load(Ordering::SeqCst));
        // Legacy running -> inactive
        let legacy_inputs = SelectorInputs {
            tip_active: Some(false),
            legacy_running: true,
            secure_desktop: false,
        };
        let legacy_runtime =
            HookRuntime::from_latch(HookDriver::new(&Settings::default()), legacy_inputs);
        assert!(!legacy_runtime.enabled.load(Ordering::SeqCst));
    }

    #[test]
    fn the_hook_comes_on_after_legacy_whatever_order_the_news_came_in() {
        let runtime = HookRuntime::new(HookDriver::new(&Settings::default()));
        let on = || runtime.enabled.load(Ordering::SeqCst);
        // The text service types here.
        runtime.set_tip_active(Some(true), &[]);
        assert!(!on());
        // Legacy holds the hook off either way.
        runtime.set_legacy_hold(true);
        assert!(!on());
        // The text service loses the focus while Legacy still holds.
        // That news must not be lost under the hold: when Legacy goes,
        // the hook types again with no further news.
        runtime.set_tip_active(Some(false), &[]);
        assert!(!on(), "still held");
        runtime.set_legacy_hold(false);
        assert!(on(), "hook types again");
        // Held and released again, with no TIP news in between.
        runtime.set_legacy_hold(true);
        assert!(!on());
        runtime.set_legacy_hold(false);
        assert!(on());
        // A TIP owning the focus wins over both, held or not.
        runtime.set_tip_active(Some(true), &[]);
        assert!(!on());
        runtime.set_legacy_hold(true);
        runtime.set_legacy_hold(false);
        assert!(!on(), "TIP still owns it");
    }

    /// Legacy goes at the moment when a text service loses the focus.
    #[test]
    fn the_hook_comes_on_when_both_news_come_at_once() {
        let runtime = HookRuntime::new(HookDriver::new(&Settings::default()));
        let together = std::sync::Barrier::new(2);
        for round in 0..2000 {
            runtime.set_tip_active(Some(true), &[]);
            runtime.set_legacy_hold(true);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    together.wait();
                    runtime.set_tip_active(Some(false), &[]);
                });
                together.wait();
                runtime.set_legacy_hold(false);
            });
            assert!(runtime.enabled.load(Ordering::SeqCst), "round {round}");
        }
    }
}
