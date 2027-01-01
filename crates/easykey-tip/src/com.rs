//! COM server, TSF profile registration and composition.
//! Per-user registration (HKCU) so a test needs no elevation;
//! installer owns the per-machine path. Every FFI entry is wrapped
//! in `crate::guard`: a panic degrades to pass-through (R-PERF-2).

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use easykey_engine::Revision;
use windows::core::{
    implement, AsImpl, ComObject, IUnknownImpl, Interface, Ref, Result, BOOL, GUID, HRESULT,
};
use windows::Win32::Foundation::{
    CloseHandle, E_FAIL, E_NOINTERFACE, FILETIME, HANDLE, HINSTANCE, HMODULE, HWND, LPARAM,
    S_FALSE, S_OK, WPARAM,
};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, IClassFactory, IClassFactory_Impl, CLSCTX_INPROC_SERVER,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_DWORD,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetSystemTimes, OpenProcessToken};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardState, ToUnicode, HKL, VIRTUAL_KEY, VK_BACK,
    VK_CAPITAL, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MBUTTON, VK_MEDIA_PLAY_PAUSE, VK_MENU, VK_NUMLOCK, VK_RBUTTON, VK_RCONTROL, VK_RETURN,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT, VK_SPACE, VK_TAB, VK_VOLUME_MUTE,
};
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetWindowLongW, KillTimer, SetTimer, GWL_STYLE,
};

use crate::{
    guard, is_password_scope, is_told_after_tab, kill_switch_active, KeyPlan, Session,
    SessionAction, DISPLAY_NAME, LANGID_EN_US, LANGID_VI_VN,
};

pub const CLSID_TIP: GUID = GUID::from_u128(0xc79104b3_3d92_47d9_b892_b3e538ccf141);
pub const PROFILE_VI: GUID = GUID::from_u128(0xc05e734b_711d_4c23_acd3_ea4a3789f197);
/// Up to 2.0.2.
const OLD_PROFILE_VI: u128 = 0x957a37a2_9335_4772_9085_22becb33efeb;
const OLD_PROFILE_EN: u128 = 0xdea7702d_4fba_49c7_91df_ddfda257656b;
pub const PROFILE_EN: GUID = GUID::from_u128(0x77e45599_c4e1_4d16_8b6b_12dd2006551f);

/// How much later than the end of the last composition a page gets Enter.
const ENTER_AFTER_WORD: std::time::Duration = std::time::Duration::from_millis(120);
/// After a pause this long, in ms, a page gets the word as finished text.
const PAUSE: u32 = 150;

/// How often a host that fell behind is asked whether it has caught up, in
/// milliseconds, and when that ends: meanwhile the host types all keys.
const CATCH_UP: u32 = 30;
const LATE_AFTER_A_KEY: std::time::Duration = std::time::Duration::from_millis(1500);
const LATE_AT_MOST: std::time::Duration = std::time::Duration::from_secs(5);

thread_local! {
    /// The timer of a pause, and whose word it ends.
    static PAUSED: RefCell<Option<(usize, ComObject<Tip>, ITfContext)>> = const { RefCell::new(None) };
}

static DLL_REF: AtomicIsize = AtomicIsize::new(0);
static mut MODULE: HMODULE = HMODULE(std::ptr::null_mut());

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn guid_str(g: &GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7]
    )
}

fn module_path() -> String {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(Some(MODULE), &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// Kill switch read at activation: HKCU\Software\EasyKey2 PassThrough
/// DWORD, plus bad_versions list file in %LOCALAPPDATA%\EasyKey.
fn read_kill_switch() -> bool {
    let mut flag = false;
    unsafe {
        let mut value: u32 = 0;
        let mut size = 4u32;
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(wide(r"Software\EasyKey2").as_ptr()),
            windows::core::PCWSTR(wide("PassThrough").as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut c_void),
            Some(&mut size),
        );
        if r.is_ok() {
            flag = value != 0;
        }
    }
    let bad: Vec<String> = std::env::var_os("LOCALAPPDATA")
        .map(|d| {
            std::fs::read_to_string(
                std::path::Path::new(&d)
                    .join("EasyKey")
                    .join("bad_versions.txt"),
            )
            .unwrap_or_default()
        })
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    kill_switch_active(flag, &bad)
}

// ---------------------------------------------------------------- TIP object

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfCompositionSink,
    ITfThreadMgrEventSink,
    ITfThreadFocusSink,
    ITfInputProcessorProfileActivationSink
)]
struct Tip {
    client_id: Cell<u32>,
    session: RefCell<Session>,
    composition: RefCell<Option<ITfComposition>>,
    /// One that the host did not let end, and its text. The word goes on
    /// without it, but many hosts start no other one while it is open.
    left_open: RefCell<Option<(ITfContext, ITfComposition)>>,
    dead: Cell<bool>,
    kill_switch: Cell<bool>,
    /// Set from activation to deactivation, with the sinks to take back.
    thread_mgr: RefCell<Option<(ITfThreadMgr, [u32; 3])>>,
    /// This thread's window is the one the keys go to...
    has_focus: Cell<bool>,
    /// Between `Activate` and `Deactivate`.
    chosen: Cell<bool>,
    /// ...and what is focused there is a text TSF can write to.
    has_text: Cell<bool>,
    /// Static flags of the focused context, for the log.
    context_flags: Cell<Option<u32>>,
    /// The shell's hook sees the keys typed into this process.
    hook_reaches: Cell<bool>,
    /// For the key being applied: see [`ApplySession::ends_at_once`].
    ends_at_once: Cell<bool>,
    /// The word is typed into an address bar.
    in_address: Cell<bool>,
    /// The last Tab in a browser that has not told yet of another field.
    /// The key that the last probe left to the host.
    passed: Cell<Option<usize>>,
    /// The last word was not found before the caret, for the first time.
    lagged: Cell<bool>,
    /// When the host fell behind ([`Session::host_is_late`]), and its last
    /// key since.
    late: Cell<Option<(std::time::Instant, std::time::Instant)>>,
    tab: Cell<Option<Tab>>,
    /// When a composition ended last.
    ended: Cell<Option<std::time::Instant>>,
    /// The page shows the words before the caret, so that one can be taken
    /// over again. Google Docs, for one, hides them.
    keeps_text: Cell<bool>,
    /// What was written last: it stands before the next word where it is kept.
    written: RefCell<Option<String>>,
}

#[derive(Clone, Copy)]
struct Tab {
    at: std::time::Instant,
    /// [`processor_times`] then.
    times: (u64, u64),
    /// The browser had told of all moves before this one, so the next field
    /// that it names is the one this Tab went to.
    alone: bool,
}

impl Tab {
    fn is_over(self) -> bool {
        let now = processor_times();
        let idle = now.0.saturating_sub(self.times.0);
        let all = now.1.saturating_sub(self.times.1);
        is_told_after_tab(self.at.elapsed().as_millis() as u64, idle, all)
    }
}

/// The panic boundary for calls that must do their work even after a fault.
fn caught<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    guard(&mut false, Err(E_FAIL.into()), f)
}

/// Process-wide settings feed filled by the pipe client thread.
fn settings_feed() -> &'static crate::ipc::SettingsFeed {
    static FEED: std::sync::OnceLock<crate::ipc::SettingsFeed> = std::sync::OnceLock::new();
    FEED.get_or_init(crate::ipc::SettingsFeed::new)
}

impl Tip {
    fn new() -> Self {
        Tip {
            client_id: Cell::new(0),
            session: RefCell::new(Session::new(Default::default(), true)),
            composition: RefCell::new(None),
            left_open: RefCell::new(None),
            dead: Cell::new(false),
            kill_switch: Cell::new(true),
            thread_mgr: RefCell::new(None),
            has_focus: Cell::new(false),
            chosen: Cell::new(false),
            has_text: Cell::new(false),
            context_flags: Cell::new(None),
            hook_reaches: Cell::new(hook_reaches()),
            ends_at_once: Cell::new(false),
            in_address: Cell::new(false),
            tab: Cell::new(None),
            ended: Cell::new(None),
            keeps_text: Cell::new(false),
            written: RefCell::new(None),
            passed: Cell::new(None),
            lagged: Cell::new(false),
            late: Cell::new(None),
        }
    }

    /// Tell the shell who types here: this TIP or the keyboard hook.
    fn report_focus(&self) {
        crate::ipc::report_focus(
            self.has_focus.get() && self.has_text.get(),
            self.chosen.get(),
            self.context_flags.get(),
        );
    }

    fn look_at_document(&self, document: Option<&ITfDocumentMgr>) {
        self.hook_reaches.set(hook_reaches());
        let context = document.and_then(|document| unsafe { document.GetTop() }.ok());
        let status = context
            .as_ref()
            .map(|context| unsafe { context.GetStatus() });
        self.context_flags
            .set(status.and_then(|status| Some(status.ok()?.dwStaticFlags)));
        self.has_text
            .set(context.is_some_and(|context| !self.leaves_to_hook(&context)));
        self.report_focus();
    }

    /// Older text boxes have no text store. Windows stands in for one there,
    /// but lets Enter, Backspace and the arrows overtake the word and never
    /// shows the text before the caret. The hook types there (R-ARCH-2),
    /// unless Windows keeps this process's keys from it.
    fn leaves_to_hook(&self, context: &ITfContext) -> bool {
        self.hook_reaches.get()
            && unsafe { context.GetStatus() }.is_ok_and(|status| is_stand_in(status.dwStaticFlags))
    }

    /// The contexts of some document changed; look at the focused one again.
    fn look_again(&self) {
        let document = self
            .thread_mgr
            .borrow()
            .as_ref()
            .and_then(|(manager, _)| unsafe { manager.GetFocus() }.ok());
        self.look_at_document(document.as_ref());
    }

    fn take_back_sinks(&self) {
        let Some((manager, cookies)) = self.thread_mgr.borrow_mut().take() else {
            return;
        };
        unsafe {
            if let Ok(source) = manager.cast::<ITfSource>() {
                for cookie in cookies.into_iter().filter(|c| *c != TF_INVALID_COOKIE) {
                    let _ = source.UnadviseSink(cookie);
                }
            }
            if let Ok(keys) = manager.cast::<ITfKeystrokeMgr>() {
                let _ = keys.UnadviseKeyEventSink(self.client_id.get());
            }
        }
    }

    /// Pull the latest shell snapshot from the pipe feed into the
    /// Session. Called at activation and before every key so a live
    /// settings flip takes effect without a host restart. No snapshot
    /// yet (shell absent) leaves the default Context + kill switch.
    fn refresh_settings(&self) {
        if let Some(snap) = settings_feed().latest() {
            if self.hook_reaches.get() != hook_reaches() {
                self.look_again();
            }
            if let Ok(mut s) = self.session.try_borrow_mut() {
                s.apply_settings(&snap, self.kill_switch.get());
                s.set_words(settings_feed().words());
                s.set_shortcuts(settings_feed().shortcuts());
            }
        } else if let Ok(mut s) = self.session.try_borrow_mut() {
            s.pass_through = self.kill_switch.get() || settings_feed().refused();
        }
    }
}

/// The typing paused: see [`PAUSE`].
unsafe extern "system" fn after_a_pause(_: HWND, _: u32, _: usize, _: u32) {
    if let Some((tip, context)) = stop_waiting() {
        let mut dead = tip.dead.get();
        guard(&mut dead, (), || {
            if tip.session.try_borrow().is_ok_and(|s| s.is_late()) {
                tip.catch_up_later(&context);
            } else {
                tip.end_composition(&context);
            }
        });
        tip.dead.set(dead);
    }
}

/// The pause is over, or the word is.
fn stop_waiting() -> Option<(ComObject<Tip>, ITfContext)> {
    let (timer, tip, context) = PAUSED.try_with(RefCell::take).ok()??;
    // SAFETY: the timer is one of this thread.
    let _ = unsafe { KillTimer(None, timer) };
    Some((tip, context))
}

impl Tip_Impl {
    /// Pages look at finished text only: for what to suggest, and whether
    /// Enter sends it. So the composition ends as soon as the typing pauses,
    /// and the next key takes the word over again.
    fn wait_for_a_pause(&self, context: &ITfContext) {
        if !self.keeps_text.get() || self.composition.borrow().is_none() || !is_browser(context) {
            return;
        }
        self.wait(context, PAUSE);
    }

    fn wait(&self, context: &ITfContext, pause: u32) {
        // SAFETY: the callback lives as long as this module, which stays
        // until `Deactivate` has stopped the timer.
        let timer = unsafe { SetTimer(None, 0, pause, Some(after_a_pause)) };
        if timer != 0 {
            PAUSED.set(Some((timer, self.to_object(), context.clone())));
        }
    }

    /// The host fell behind. Is its text here now? Then it gets its marks.
    fn catch_up(&self, context: &ITfContext) -> bool {
        let Some((before, word)) = self.session.borrow().owed() else {
            return true;
        };
        self.ends_at_once.set(true);
        let done = self.apply(context, SessionAction::Reopen { before, word }, None);
        self.ends_at_once.set(false);
        if done == Applied::Yes {
            self.session.borrow_mut().caught_up();
        }
        done == Applied::Yes
    }

    /// Ask again and again, but not for ever: the caret may be elsewhere.
    fn catch_up_later(&self, context: &ITfContext) {
        if self.catch_up(context) {
            return;
        }
        if self.is_too_late() {
            self.session.borrow_mut().reset();
        } else {
            self.wait(context, CATCH_UP);
        }
    }

    /// A mark did not find its word before the caret. Is that because the app
    /// is busy and has not taken away what Backspace did?
    fn falls_behind(
        &self,
        context: &ITfContext,
        key: easykey_engine::Key,
        action: &SessionAction,
    ) -> bool {
        let (easykey_engine::Key::Char(c), SessionAction::Reopen { before, .. }) = (key, action)
        else {
            return false;
        };
        let late = !self.in_address.get()
            && self
                .text_before_caret(context)
                .is_some_and(|(seen, _)| self.session.borrow_mut().host_is_late(before, c, &seen));
        if late {
            let now = std::time::Instant::now();
            self.late.set(Some((now, now)));
            self.wait(context, CATCH_UP);
        }
        late
    }

    fn is_too_late(&self) -> bool {
        self.late.get().is_none_or(|(since, last)| {
            since.elapsed() > LATE_AT_MOST || last.elapsed() > LATE_AFTER_A_KEY
        })
    }

    /// A key while the host is behind. `None`: it has caught up, or the word
    /// is given up, and this is a key like any other.
    fn key_while_late(
        &self,
        context: &ITfContext,
        key: Option<easykey_engine::Key>,
        probe: bool,
    ) -> Option<bool> {
        use easykey_engine::Key;
        if self.catch_up(context) {
            return None;
        }
        let eats = self.session.borrow().plan(key) == KeyPlan::Eat;
        let key = key.filter(|key| *key == Key::Back || eats);
        let secret = self.in_password_field(context) == Some(true);
        let Some(key) = key.filter(|_| !secret && !self.is_too_late()) else {
            self.session.borrow_mut().reset();
            return None;
        };
        if !probe {
            let ours = self.session.borrow_mut().follow(key);
            if let Some(word) = self.session.borrow_mut().take_restored() {
                crate::ipc::report_restored(word);
            }
            let since = self.late.get().map(|(since, _)| since);
            let now = std::time::Instant::now();
            self.late.set(Some((since.unwrap_or(now), now)));
            if self.session.borrow().is_late() {
                self.wait(context, CATCH_UP);
            }
            return Some(ours);
        }
        self.wait(context, CATCH_UP);
        Some(true)
    }

    fn end_composition(&self, context: &ITfContext) {
        let Some(composition) = self.composition.borrow().clone() else {
            return;
        };
        if self.request_end(context, composition).0.is_ok() {
            self.composition.replace(None);
            self.ended.set(Some(std::time::Instant::now()));
            if let Ok(mut session) = self.session.try_borrow_mut() {
                session.let_go();
            }
        }
    }

    /// Whether it ended, and whether the host let it try.
    fn request_end(&self, context: &ITfContext, composition: ITfComposition) -> (Result<()>, bool) {
        let session: ITfEditSession = EndSession {
            composition,
            ran: Cell::new(false),
        }
        .into();
        let done = unsafe {
            context.RequestEditSession(self.client_id.get(), &session, TF_ES_SYNC | TF_ES_READWRITE)
        }
        .and_then(|hr| hr.ok());
        let end: &EndSession = unsafe { session.as_impl() };
        (done, end.ran.get())
    }

    /// Try again to end what the host kept open. Once it lets this try, or
    /// its text is gone, there is nothing left to end.
    fn end_left_open(&self) {
        let Some((context, composition)) = self.left_open.take() else {
            return;
        };
        let (done, ran) = self.request_end(&context, composition.clone());
        if done.is_err_and(|error| !ran && error.code() != TF_E_DISCONNECTED) {
            self.left_open.replace(Some((context, composition)));
        }
    }

    fn wait_for_the_page(&self) {
        let since = self.ended.get().map(|ended| ended.elapsed());
        if let Some(left) = since.and_then(|since| ENTER_AFTER_WORD.checked_sub(since)) {
            std::thread::sleep(left);
        }
    }

    /// At the start of a word: does the one before it stand there?
    fn see_what_is_kept(&self, context: &ITfContext) {
        let Some(written) = self.written.take() else {
            return;
        };
        let Some((before, _)) = self.text_before_caret(context) else {
            return;
        };
        // Pages end a line with a space that does not break.
        let plain = |text: &str| text.replace('\u{a0}', " ");
        if plain(&before).ends_with(&plain(&written)) {
            self.keeps_text.set(true);
        } else if before.trim().is_empty() {
            self.keeps_text.set(false);
        }
    }

    fn text_before_caret(&self, context: &ITfContext) -> Option<(String, bool)> {
        let session: ITfEditSession = BeforeSession {
            context: context.clone(),
            text: RefCell::new(None),
        }
        .into();
        unsafe {
            let _ =
                context.RequestEditSession(self.client_id.get(), &session, TF_ES_SYNC | TF_ES_READ);
            let before: &BeforeSession = session.as_impl();
            before.text.take()
        }
    }

    /// The caret may be in another text now.
    fn forget_loose_word(&self) {
        if let Ok(mut session) = self.session.try_borrow_mut() {
            if session.is_loose() {
                session.reset();
            }
        }
    }

    fn at_word_start(&self) -> bool {
        self.session
            .try_borrow()
            .is_ok_and(|s| s.visible().is_empty())
    }

    /// The engine takes the next word for the first of a sentence, or knows
    /// nothing of the text. A click may have put the caret into the middle of
    /// a sentence or to the end of a word, and no host tells of that.
    fn look_before_caret(&self, context: &ITfContext) {
        if !self.session.borrow().asks_what_is_before() {
            return;
        }
        if let Some((text, in_word)) = self.text_before_caret(context) {
            self.session.borrow_mut().caret_is_after(&text, in_word);
        }
    }

    /// Is the caret in a password field (spec section 3.10)? Asked at the
    /// start of a word only: a composition never spans two fields. A word
    /// that lost its composition is asked about again. `None`
    /// means the host refused to say.
    fn in_password_field(&self, context: &ITfContext) -> Option<bool> {
        let ask = self
            .session
            .try_borrow()
            .is_ok_and(|s| s.visible().is_empty() || s.is_loose());
        if !ask {
            return Some(false);
        }
        let guards = self.session.borrow().raw_password;
        self.in_address.set(false);
        if guards && view_is_password_edit(context) {
            return Some(true);
        }
        if let Some(tab) = self.tab.get().filter(|_| guards) {
            if !tab.is_over() {
                return None;
            }
            self.tab.set(None);
        }
        let session: ITfEditSession = ScopeSession {
            context: context.clone(),
            secret: Cell::new(None),
            address: Cell::new(false),
        }
        .into();
        unsafe {
            let _ =
                context.RequestEditSession(self.client_id.get(), &session, TF_ES_SYNC | TF_ES_READ);
            let scope: &ScopeSession = session.as_impl();
            self.in_address.set(scope.address.get());
            if !guards {
                return Some(false);
            }
            let secret = scope.secret.get();
            if secret.is_none() {
                crate::ipc::report_trouble("field kind not told", 0);
            }
            secret
        }
    }

    /// The host gets this Tab.
    fn after_tab(&self, context: &ITfContext) {
        if is_browser(context) {
            self.tab.set(Some(Tab {
                at: std::time::Instant::now(),
                times: processor_times(),
                alone: self.tab.get().is_none_or(Tab::is_over),
            }));
        }
    }

    fn advise(&self, ptim: &ITfThreadMgr, tid: u32) -> Result<()> {
        self.client_id.set(tid);
        // Fresh session + kill switch read at activation (R-UPD-4),
        // then the live shell settings over the pipe (spawned once
        // per host process; reconnects if the shell restarts).
        let kill = read_kill_switch();
        self.kill_switch.set(kill);
        *self.session.borrow_mut() = Session::new(Default::default(), kill);
        crate::ipc::spawn_pipe_client(settings_feed().clone());
        self.refresh_settings();
        self.dead.set(false);
        self.chosen.set(true);
        let km: ITfKeystrokeMgr = ptim.cast()?;
        let sink: ITfKeyEventSink = self.to_interface();
        unsafe { km.AdviseKeyEventSink(tid, &sink, true) }?;
        // A host that refuses these still gets its text composed.
        let source: ITfSource = ptim.cast()?;
        let documents: ITfThreadMgrEventSink = self.to_interface();
        let focus: ITfThreadFocusSink = self.to_interface();
        let profiles: ITfInputProcessorProfileActivationSink = self.to_interface();
        let cookies = unsafe {
            [
                source.AdviseSink(&ITfThreadMgrEventSink::IID, &documents),
                source.AdviseSink(&ITfThreadFocusSink::IID, &focus),
                source.AdviseSink(&ITfInputProcessorProfileActivationSink::IID, &profiles),
            ]
        }
        .map(|cookie| cookie.unwrap_or(TF_INVALID_COOKIE));
        *self.thread_mgr.borrow_mut() = Some((ptim.clone(), cookies));
        self.has_focus
            .set(unsafe { ptim.IsThreadFocus() }.is_ok_and(|focus| focus.as_bool()));
        self.look_again();
        Ok(())
    }
}

impl ITfTextInputProcessor_Impl for Tip_Impl {
    fn Activate(&self, ptim: Ref<ITfThreadMgr>, tid: u32) -> Result<()> {
        caught(|| self.advise(ptim.ok()?, tid))
    }
    fn Deactivate(&self) -> Result<()> {
        caught(|| {
            stop_waiting();
            self.take_back_sinks();
            self.has_focus.set(false);
            self.chosen.set(false);
            self.report_focus();
            *self.composition.borrow_mut() = None;
            self.left_open.replace(None);
            if let Ok(mut session) = self.session.try_borrow_mut() {
                session.reset();
            }
            Ok(())
        })
    }
}

impl ITfTextInputProcessorEx_Impl for Tip_Impl {
    fn ActivateEx(&self, ptim: Ref<ITfThreadMgr>, tid: u32, _flags: u32) -> Result<()> {
        caught(|| self.advise(ptim.ok()?, tid))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Applied {
    Yes,
    /// The word in progress does not stand before the caret.
    Elsewhere,
    No,
}

/// Edit session applying one SessionAction to the composition range.
#[implement(ITfEditSession)]
struct ApplySession {
    context: ITfContext,
    sink: ITfCompositionSink,
    action: SessionAction,
    /// Text before the caret that belongs to the word already.
    over: Option<String>,
    /// The word goes on, but the composition ends with this key.
    ends_at_once: bool,
    /// Something else than `over` stands before the caret.
    elsewhere: Cell<bool>,
    composition: RefCell<Option<ITfComposition>>,
}

impl ITfEditSession_Impl for ApplySession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        caught(|| unsafe {
            if let SessionAction::Replace(revision) = &self.action {
                let caret = selection(&self.context, ec)?;
                if !extend_back_over(ec, &caret, &revision.before)? {
                    return Err(E_FAIL.into());
                }
                let new: Vec<u16> = revision.after.encode_utf16().collect();
                caret.SetText(ec, 0, &new)?;
                caret_after(&self.context, ec, &caret)?;
                return Ok(());
            }
            let (text, commit) = match &self.action {
                // Nothing is left of the word. The next Backspace is for the
                // host, and Firefox drops it while a composition is open,
                // even an empty one.
                SessionAction::Update(t) => (t.clone(), t.is_empty() || self.ends_at_once),
                SessionAction::Commit(t) => (t.clone(), true),
                SessionAction::CommitAndRevise(t, _) => (t.clone(), true),
                SessionAction::Reopen { word, .. } => (word.clone(), self.ends_at_once),
                SessionAction::Replace(_) | SessionAction::PassThrough => return Ok(()),
            };
            let mut comp_slot = self.composition.borrow_mut();
            if comp_slot.is_none() {
                let range = selection(&self.context, ec)?;
                let before = match &self.action {
                    SessionAction::Reopen { before, .. } => Some(before),
                    _ => self.over.as_ref(),
                };
                if let Some(before) = before {
                    if !extend_back_over(ec, &range, before)? {
                        self.elsewhere.set(true);
                        return Err(E_FAIL.into());
                    }
                }
                let cc: ITfContextComposition = self.context.cast()?;
                *comp_slot = Some(cc.StartComposition(ec, &range, &self.sink)?);
            }
            let comp = comp_slot.as_ref().unwrap().clone();
            let range = comp.GetRange()?;
            let wide_text: Vec<u16> = text.encode_utf16().collect();
            range.SetText(ec, 0, &wide_text)?;
            caret_after(&self.context, ec, &range)?;
            if commit {
                let word = range.Clone();
                comp.EndComposition(ec)?;
                *comp_slot = None;
                if let (SessionAction::CommitAndRevise(_, revision), Ok(word)) =
                    (&self.action, word)
                {
                    // The word itself is in place; this part may fail.
                    let _ = revise_before(ec, &word, revision);
                }
            }
            Ok(())
        })
    }
}

/// Ends the composition and leaves its text.
#[implement(ITfEditSession)]
struct EndSession {
    composition: ITfComposition,
    ran: Cell<bool>,
}

impl ITfEditSession_Impl for EndSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        self.ran.set(true);
        caught(|| unsafe { self.composition.EndComposition(ec) })
    }
}

/// The selected range, or the caret.
unsafe fn selection(context: &ITfContext, ec: u32) -> Result<ITfRange> {
    let mut sel = [TF_SELECTION::default()];
    let mut fetched = 0u32;
    context.GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut fetched)?;
    // Take the range out so its reference is released once.
    std::mem::ManuallyDrop::take(&mut sel[0].range).ok_or(E_FAIL.into())
}

/// Put the caret after `range`. Nothing may stay selected: the next key
/// would replace it.
unsafe fn caret_after(context: &ITfContext, ec: u32, range: &ITfRange) -> Result<()> {
    let caret = range.Clone()?;
    caret.Collapse(ec, TF_ANCHOR_END)?;
    let mut sel = TF_SELECTION {
        range: std::mem::ManuallyDrop::new(Some(caret)),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_END,
            fInterimChar: BOOL(0),
        },
    };
    let _ = context.SetSelection(ec, std::slice::from_ref(&sel));
    std::mem::ManuallyDrop::drop(&mut sel.range);
    Ok(())
}

/// Changes the text just before `word`, only if it still reads as the
/// engine left it: the person or the host may have edited it since.
unsafe fn revise_before(ec: u32, word: &ITfRange, revision: &Revision) -> Result<()> {
    let new: Vec<u16> = revision.after.encode_utf16().collect();
    word.Collapse(ec, TF_ANCHOR_START)?;
    if extend_back_over(ec, word, &revision.before)? {
        word.SetText(ec, 0, &new)?;
    }
    Ok(())
}

/// Moves the start of an empty range back over `text`. False if anything
/// else stands there, or if text is selected: Backspace deletes that.
unsafe fn extend_back_over(ec: u32, range: &ITfRange, text: &str) -> Result<bool> {
    if !range.IsEmpty(ec)?.as_bool() {
        return Ok(false);
    }
    let want: Vec<u16> = text.encode_utf16().collect();
    let mut moved = 0;
    range.ShiftStart(ec, -(want.len() as i32), &mut moved, std::ptr::null())?;
    // Two spare units: a longer answer is a mismatch as well.
    let mut found = vec![0u16; want.len() + 2];
    let mut count = 0;
    range.GetText(ec, 0, &mut found, &mut count)?;
    Ok(moved == -(want.len() as i32) && found.get(..count as usize) == Some(&want))
}

/// Read-only edit session: the input scopes at the selection. Stays
/// `None` when the host never ran it (session refused).
#[implement(ITfEditSession)]
struct ScopeSession {
    context: ITfContext,
    secret: Cell<Option<bool>>,
    address: Cell<bool>,
}

impl ITfEditSession_Impl for ScopeSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        caught(|| {
            // A host that publishes no scope is an ordinary text field.
            let scopes = unsafe { input_scopes(&self.context, ec) }.unwrap_or_default();
            self.secret.set(Some(is_password_scope(&scopes)));
            self.address.set(crate::is_address_scope(&scopes));
            Ok(())
        })
    }
}

/// Is text selected, or only the caret there?
fn has_selection(client: u32, context: &ITfContext) -> bool {
    let session: ITfEditSession = SelectionSession {
        context: context.clone(),
        selected: Cell::new(false),
    }
    .into();
    unsafe {
        let _ = context.RequestEditSession(client, &session, TF_ES_SYNC | TF_ES_READ);
        let asked: &SelectionSession = session.as_impl();
        asked.selected.get()
    }
}

#[implement(ITfEditSession)]
struct SelectionSession {
    context: ITfContext,
    selected: Cell<bool>,
}

/// What the address bar offers after the word is selected there. It goes when
/// the word changes, and before that: Chromium mixes up a composition that
/// starts in front of selected text and takes it in.
#[implement(ITfEditSession)]
struct OfferSession {
    context: ITfContext,
    word: String,
}

impl ITfEditSession_Impl for OfferSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        caught(|| unsafe {
            let offer = selection(&self.context, ec)?;
            let word = offer.Clone()?;
            word.Collapse(ec, TF_ANCHOR_START)?;
            if !offer.IsEmpty(ec)?.as_bool() && extend_back_over(ec, &word, &self.word)? {
                offer.SetText(ec, 0, &[])?;
                caret_after(&self.context, ec, &offer)?;
            }
            Ok(())
        })
    }
}

impl ITfEditSession_Impl for SelectionSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        caught(|| {
            let empty = unsafe { selection(&self.context, ec)?.IsEmpty(ec)? };
            self.selected.set(!empty.as_bool());
            Ok(())
        })
    }
}

/// Read-only edit session: the text just before the caret, as much of it as
/// tells where a sentence starts, and whether a letter follows it. Stays `None` when the host never ran it.
#[implement(ITfEditSession)]
struct BeforeSession {
    context: ITfContext,
    text: RefCell<Option<(String, bool)>>,
}

impl ITfEditSession_Impl for BeforeSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        caught(|| {
            *self.text.borrow_mut() = Some(unsafe { text_at_caret(&self.context, ec) }?);
            Ok(())
        })
    }
}

unsafe fn text_at_caret(context: &ITfContext, ec: u32) -> Result<(String, bool)> {
    const ENOUGH: usize = 32;
    let range = selection(context, ec)?;
    let next = range.Clone()?;
    next.Collapse(ec, TF_ANCHOR_END)?;
    let (mut moved, mut letter, mut count) = (0, [0u16; 1], 0);
    // A host that says nothing here has nothing here.
    let _ = next.ShiftEnd(ec, 1, &mut moved, std::ptr::null());
    let _ = next.GetText(ec, 0, &mut letter, &mut count);
    let in_word = count == 1 && char::from_u32(letter[0].into()).is_some_and(char::is_alphanumeric);
    range.Collapse(ec, TF_ANCHOR_START)?;
    let mut moved = 0;
    range.ShiftStart(ec, -(ENOUGH as i32), &mut moved, std::ptr::null())?;
    let mut found = [0u16; ENOUGH];
    let mut count = 0;
    range.GetText(ec, 0, &mut found, &mut count)?;
    let before = String::from_utf16_lossy(&found[..ENOUGH.min(count as usize)]);
    Ok((before, in_word))
}

unsafe fn input_scopes(context: &ITfContext, ec: u32) -> Result<Vec<i32>> {
    let range = selection(context, ec)?;
    let property = context.GetAppProperty(&GUID_PROP_INPUTSCOPE)?;
    let value = property.GetValue(ec, &range)?;
    let scope: ITfInputScope = windows::core::IUnknown::try_from(&value)?.cast()?;
    let mut list: *mut InputScope = std::ptr::null_mut();
    let mut count = 0u32;
    scope.GetInputScopes(&mut list, &mut count)?;
    if list.is_null() {
        return Ok(Vec::new());
    }
    let scopes = std::slice::from_raw_parts(list, count as usize)
        .iter()
        .map(|s| s.0)
        .collect();
    CoTaskMemFree(Some(list as *const c_void));
    Ok(scopes)
}

/// Does Windows stand in for a text store here? Chromium calls its own store
/// transitory as well, but only a real one says that it hides no text.
fn is_stand_in(static_flags: u32) -> bool {
    static_flags & (TS_SS_TRANSITORY | TS_SS_NOHIDDENTEXT) == TS_SS_TRANSITORY
}

fn class_of_view(context: &ITfContext) -> String {
    let mut class = [0u16; 128];
    let len = unsafe {
        match context.GetActiveView().and_then(|view| view.GetWnd()) {
            Ok(hwnd) if !hwnd.is_invalid() => GetClassNameW(hwnd, &mut class),
            _ => 0,
        }
    };
    String::from_utf16_lossy(&class[..len as usize])
}

/// Chrome, Edge, Firefox and the apps made from them.
fn is_browser(context: &ITfContext) -> bool {
    let class = class_of_view(context);
    class.starts_with("Chrome_") || class.starts_with("Mozilla")
}

/// How long all processors together were idle since the start, and how long
/// they have been there.
fn processor_times() -> (u64, u64) {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    // SAFETY: writes to the three locals.
    let read = unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) };
    if read.is_err() {
        return (0, 0);
    }
    let ticks =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    // The time in the kernel counts the idle time too.
    (ticks(idle), ticks(kernel) + ticks(user))
}

/// The context sits on a native `Edit` with `ES_PASSWORD`.
fn view_is_password_edit(context: &ITfContext) -> bool {
    const ES_PASSWORD: u32 = 0x0020;
    unsafe {
        let Ok(hwnd) = context.GetActiveView().and_then(|view| view.GetWnd()) else {
            return false;
        };
        if hwnd.is_invalid() {
            return false;
        }
        let mut class = [0u16; 128];
        let len = GetClassNameW(hwnd, &mut class) as usize;
        String::from_utf16_lossy(&class[..len])
            .to_ascii_lowercase()
            .contains("edit")
            && GetWindowLongW(hwnd, GWL_STYLE) as u32 & ES_PASSWORD != 0
    }
}

/// Has the host switched keyboards off for this context, or marked it as
/// a place without text?
fn takes_no_text(context: &ITfContext) -> bool {
    let is_set = |key: &GUID| unsafe {
        let value = context
            .cast::<ITfCompartmentMgr>()?
            .GetCompartment(key)?
            .GetValue()?;
        i32::try_from(&value)
    };
    [
        &GUID_COMPARTMENT_KEYBOARD_DISABLED,
        &GUID_COMPARTMENT_EMPTYCONTEXT,
    ]
    .into_iter()
    .any(|key| is_set(key).is_ok_and(|value| value != 0))
}

/// Does the shell's hook see the keys typed into this process? Windows
/// keeps those of an administrator's program from a shell that is none.
fn hook_reaches() -> bool {
    !is_elevated() || settings_feed().latest().is_some_and(|snap| snap.elevated)
}

/// Does this process run as administrator?
fn is_elevated() -> bool {
    static ELEVATED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ELEVATED.get_or_init(|| unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        read.is_ok() && elevation.TokenIsElevated != 0
    })
}

/// Keys that only change what another key means. They end no word.
fn is_modifier_key(vk: usize) -> bool {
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
    .any(|key| key.0 as usize == vk)
}

/// Volume and playback, from "mute" to "play": the word goes on after them.
fn is_media_key(vk: usize) -> bool {
    (VK_VOLUME_MUTE.0 as usize..=VK_MEDIA_PLAY_PAUSE.0 as usize).contains(&vk)
}

/// Ctrl, Alt or Win held: a command, not text. Ctrl and Alt together are
/// AltGr, which types characters on many layouts.
fn is_chord() -> bool {
    let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) } < 0;
    down(VK_LWIN) || down(VK_RWIN) || down(VK_CONTROL) != down(VK_MENU)
}

/// `None` for a key that is not text.
fn vk_to_key(vk: usize) -> Option<easykey_engine::Key> {
    use easykey_engine::Key;
    if is_chord() {
        return None;
    }
    match vk as u16 {
        v if v == VK_BACK.0 => Some(Key::Back),
        v if v == VK_ESCAPE.0 => Some(Key::Esc),
        v if v == VK_RETURN.0 => Some(Key::Enter),
        v if v == VK_TAB.0 => Some(Key::Tab),
        v if v == VK_SPACE.0 => Some(Key::Char(' ')),
        _ => {
            // Translate through the active layout (letters, digits, punct).
            let mut state = [0u8; 256];
            let mut buf = [0u16; 8];
            let n = unsafe {
                if GetKeyboardState(&mut state).is_err() {
                    return None;
                }
                // 4: leave the layout's dead-key state alone, the host
                // translates the same key again.
                ToUnicode(vk as u32, 0, Some(&state), &mut buf, 4)
            };
            if n == 1 {
                char::from_u32(buf[0] as u32)
                    .filter(|c| !c.is_control())
                    .map(Key::Char)
            } else {
                None
            }
        }
    }
}

impl Tip_Impl {
    /// One key-down, probed or real. A key the host must handle itself is
    /// never eaten, so `OnKeyDown` may not follow the probe: a word in
    /// progress therefore ends in the probe already. Doing that twice is
    /// harmless, the second time there is no word.
    fn key_down(&self, pic: Ref<ITfContext>, vk: usize, probe: bool) -> bool {
        self.refresh_settings();
        if is_modifier_key(vk) || is_media_key(vk) {
            return false;
        }
        if pic
            .as_ref()
            .is_some_and(|context| self.leaves_to_hook(context))
        {
            return false;
        }
        stop_waiting();
        self.end_left_open();
        let key = vk_to_key(vk);
        if let Some(context) = pic.as_ref() {
            if self.session.try_borrow().is_ok_and(|s| s.is_late()) {
                if let Some(eaten) = self.key_while_late(context, key, probe) {
                    return eaten;
                }
            }
        }
        // TSF can re-enter while the session is borrowed.
        let Ok(plan) = self.session.try_borrow().map(|s| s.plan(key)) else {
            return false;
        };
        let Some(context) = pic.as_ref() else {
            return probe && plan == KeyPlan::Eat;
        };
        match plan {
            KeyPlan::Pass => {
                // Once per key: some hosts only probe, some never do, and
                // some do both.
                let known = self.passed.replace(probe.then_some(vk)) == Some(vk);
                if probe || !known {
                    if let Ok(mut session) = self.session.try_borrow_mut() {
                        session.pass(key);
                    }
                    self.written.replace(None);
                    // `chào ` and Enter at once.
                    if key == Some(easykey_engine::Key::Enter) && is_browser(context) {
                        self.wait_for_the_page();
                    }
                }
                false
            }
            KeyPlan::FinishThenPass => {
                let loose = self.session.borrow().is_loose();
                if loose && self.in_password_field(context) != Some(false) {
                    self.session.borrow_mut().pass(key);
                    return false;
                }
                let over = self.session.borrow_mut().take_loose();
                let action = self.session.borrow_mut().finish(key);
                // The word may stand there as it should, and in no composition.
                let done = matches!((&action, &over), (SessionAction::Commit(text), Some(over)) if text == over)
                    || self.apply(context, action, over) == Applied::Yes;
                self.written.replace(None);
                if !done {
                    self.session.borrow_mut().reset();
                } else if key == Some(easykey_engine::Key::Enter) && is_browser(context) {
                    // Many chats look at the end of a composition a moment
                    // late, and leave out an Enter that comes with it: the
                    // person had to press it twice. Waiting here keeps the
                    // keys in order.
                    self.wait_for_the_page();
                }
                false
            }
            // The web page, not a text field, has the focus: "j" and "k"
            // are its shortcuts.
            KeyPlan::Eat if self.at_word_start() && takes_no_text(context) => false,
            KeyPlan::Eat => {
                let secret = self.in_password_field(context);
                if probe {
                    // A refusal is not an answer at the probe stage; the
                    // real key asks again and stays raw if it is repeated.
                    return secret != Some(true);
                }
                let Some(key) = key.filter(|_| secret != Some(true)) else {
                    // Raw, and the engine never sees the key.
                    self.session.borrow_mut().reset();
                    return false;
                };
                if secret.is_none() {
                    self.session.borrow_mut().hold(key);
                    return false;
                }
                // Backspace takes only what the browser offers after the caret.
                if key == easykey_engine::Key::Back
                    && self.in_address.get()
                    && self.composition.borrow().is_none()
                    && has_selection(self.client_id.get(), context)
                {
                    return false;
                }
                if self.at_word_start() {
                    self.see_what_is_kept(context);
                }
                self.look_before_caret(context);
                let shown = self.session.borrow().shown();
                let untouched = self.session.borrow().is_let_go();
                let looked_up = self.session.borrow().is_looked_up();
                let over = self.session.borrow_mut().take_loose();
                let action = self.session.borrow_mut().feed(key);
                if let Some(word) = self.session.borrow_mut().take_restored() {
                    crate::ipc::report_restored(word);
                }
                if action == SessionAction::PassThrough {
                    return false;
                }
                // Chats look for the name after `@` in finished text only, and
                // address bars complete only that.
                let looked_up =
                    (self.in_address.get() || looked_up || self.session.borrow().is_looked_up())
                        && self.composition.borrow().is_none()
                        && is_browser(context);
                if looked_up {
                    let mut session = self.session.borrow_mut();
                    if session.leave_to_host(&shown, key, &action) {
                        return false;
                    }
                }
                self.ends_at_once.set(looked_up);
                let applied = self.apply(context, action.clone(), over);
                self.ends_at_once.set(false);
                match applied {
                    Applied::Yes => {
                        self.lagged.set(false);
                        if let SessionAction::Commit(text) = action {
                            self.written.replace(Some(text));
                        }
                        self.wait_for_a_pause(context);
                        if looked_up {
                            self.session.borrow_mut().let_go();
                        }
                        true
                    }
                    // The host typed the key before this one itself, and may
                    // not have told Windows yet. It types this one as well,
                    // and the next key puts the word right.
                    Applied::Elsewhere if untouched && looked_up && !self.lagged.replace(true) => {
                        self.session.borrow_mut().host_typed(shown, key, &action);
                        false
                    }
                    // The word stayed behind: a slow host ends it long after
                    // the click that moved the caret. This key starts anew.
                    Applied::Elsewhere if untouched => {
                        let mut session = self.session.borrow_mut();
                        session.reset();
                        let action = session.feed(key);
                        if action == SessionAction::PassThrough
                            || looked_up && session.leave_to_host("", key, &action)
                        {
                            return false;
                        }
                        drop(session);
                        let done = self.apply(context, action.clone(), None) == Applied::Yes;
                        if !done {
                            let mut session = self.session.borrow_mut();
                            session.host_typed(String::new(), key, &action);
                        }
                        done
                    }
                    Applied::Elsewhere if self.falls_behind(context, key, &action) => false,
                    _ => {
                        self.session.borrow_mut().host_typed(shown, key, &action);
                        false
                    }
                }
            }
        }
    }

    /// Write one action into the host's document. Synchronous: the
    /// composition must be exact before the next key (async
    /// refused in Edge).
    fn apply(&self, context: &ITfContext, action: SessionAction, over: Option<String>) -> Applied {
        let word = match &action {
            SessionAction::Reopen { before, .. } => Some(before),
            _ => over.as_ref(),
        };
        if let Some(word) = word.filter(|_| self.in_address.get()) {
            let session: ITfEditSession = OfferSession {
                context: context.clone(),
                word: word.clone(),
            }
            .into();
            // What stays of it is noticed below.
            let _ = unsafe {
                context.RequestEditSession(
                    self.client_id.get(),
                    &session,
                    TF_ES_SYNC | TF_ES_READWRITE,
                )
            };
        }
        let session: ITfEditSession = ApplySession {
            context: context.clone(),
            sink: self.to_interface(),
            action,
            over,
            ends_at_once: self.ends_at_once.get(),
            elsewhere: Cell::new(false),
            composition: RefCell::new(self.composition.borrow().clone()),
        }
        .into();
        let result = unsafe {
            context.RequestEditSession(self.client_id.get(), &session, TF_ES_SYNC | TF_ES_READWRITE)
        }
        .and_then(|hr| hr.ok());
        let apply: &ApplySession = unsafe { session.as_impl() };
        if result.is_ok() {
            // Adopt the composition the session created or ended.
            *self.composition.borrow_mut() = apply.composition.borrow().clone();
            if self.composition.borrow().is_none() {
                self.ended.set(Some(std::time::Instant::now()));
            }
        } else {
            self.composition.replace(None);
            if let Some(open) = apply.composition.take() {
                self.left_open.replace(Some((context.clone(), open)));
            }
        }
        match result {
            Ok(()) => Applied::Yes,
            Err(_) if apply.elsewhere.get() => {
                // A host that is behind is asked many times.
                if !self.session.try_borrow().is_ok_and(|s| s.is_late()) {
                    crate::ipc::report_trouble("the caret left the word", 0);
                }
                Applied::Elsewhere
            }
            Err(error) => {
                crate::ipc::report_trouble("text not written", error.code().0);
                Applied::No
            }
        }
    }

    fn guarded_key_down(&self, pic: Ref<ITfContext>, vk: usize, probe: bool) -> BOOL {
        crate::ipc::in_use();
        let mut dead = self.dead.get();
        let context = pic.as_ref().cloned();
        let eaten = guard(&mut dead, false, || {
            let eaten = self.key_down(pic, vk, probe);
            // Once per key, and after the word before it is finished.
            if let (true, false, true, Some(context)) =
                (probe, eaten, vk == VK_TAB.0 as usize, context)
            {
                self.after_tab(&context);
            }
            eaten
        });
        self.dead.set(dead);
        BOOL::from(eaten)
    }
}

impl ITfKeyEventSink_Impl for Tip_Impl {
    fn OnSetFocus(&self, _fg: BOOL) -> Result<()> {
        Ok(())
    }
    fn OnTestKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, _l: LPARAM) -> Result<BOOL> {
        Ok(self.guarded_key_down(pic, wparam.0, true))
    }
    fn OnTestKeyUp(&self, _pic: Ref<ITfContext>, _w: WPARAM, _l: LPARAM) -> Result<BOOL> {
        Ok(BOOL(0))
    }
    fn OnKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, _l: LPARAM) -> Result<BOOL> {
        Ok(self.guarded_key_down(pic, wparam.0, false))
    }
    fn OnKeyUp(&self, _pic: Ref<ITfContext>, _w: WPARAM, _l: LPARAM) -> Result<BOOL> {
        Ok(BOOL(0))
    }
    fn OnPreservedKey(&self, _pic: Ref<ITfContext>, _g: *const GUID) -> Result<BOOL> {
        Ok(BOOL(0))
    }
}

impl ITfInputProcessorProfileActivationSink_Impl for Tip_Impl {
    /// From EasyKey under VIE to EasyKey under ENG, Windows keeps this very
    /// text service and only says so here. The shell looks at the language.
    fn OnActivated(
        &self,
        _kind: u32,
        langid: u16,
        clsid: *const GUID,
        _category: *const GUID,
        _profile: *const GUID,
        _layout: HKL,
        flags: u32,
    ) -> Result<()> {
        caught(|| {
            // SAFETY: Windows passes a class that lives as long as the call.
            let ours = unsafe { clsid.as_ref() }.is_some_and(|class| *class == CLSID_TIP);
            if ours && flags & TF_IPSINK_FLAG_ACTIVE != 0 && self.chosen.get() {
                crate::ipc::report_language(self.has_focus.get() && self.has_text.get(), langid);
            }
            Ok(())
        })
    }
}

impl ITfThreadFocusSink_Impl for Tip_Impl {
    fn OnSetThreadFocus(&self) -> Result<()> {
        caught(|| {
            self.has_focus.set(true);
            self.look_again();
            Ok(())
        })
    }
    fn OnKillThreadFocus(&self) -> Result<()> {
        caught(|| {
            self.has_focus.set(false);
            self.forget_loose_word();
            self.report_focus();
            Ok(())
        })
    }
}

impl ITfThreadMgrEventSink_Impl for Tip_Impl {
    fn OnInitDocumentMgr(&self, _document: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _document: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(&self, now: Ref<ITfDocumentMgr>, before: Ref<ITfDocumentMgr>) -> Result<()> {
        caught(|| {
            // A browser has one document for each kind of field.
            let another_kind = now.as_ref().is_some() && now.as_ref() != before.as_ref();
            if another_kind && self.tab.get().is_some_and(|tab| tab.alone) {
                self.tab.set(None);
            }
            self.keeps_text.set(false);
            self.written.replace(None);
            self.forget_loose_word();
            self.look_at_document(now.as_ref());
            Ok(())
        })
    }
    fn OnPushContext(&self, _context: Ref<ITfContext>) -> Result<()> {
        caught(|| {
            self.look_again();
            Ok(())
        })
    }
    fn OnPopContext(&self, _context: Ref<ITfContext>) -> Result<()> {
        caught(|| {
            self.look_again();
            Ok(())
        })
    }
}

impl ITfCompositionSink_Impl for Tip_Impl {
    fn OnCompositionTerminated(&self, _ec: u32, ended: Ref<ITfComposition>) -> Result<()> {
        caught(|| {
            // After a click or a focus change the text is final, so the next key
            // must not rewrite it. A busy host also ends it for no such reason,
            // in the middle of a word: that one goes on with the next key, if
            // its text still stands before the caret.
            *self.composition.borrow_mut() = None;
            let _ = self
                .left_open
                .borrow_mut()
                .take_if(|(_, open)| ended.as_ref() == Some(open));
            let clicked = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
                .iter()
                .any(|button| unsafe { GetAsyncKeyState(button.0.into()) } < 0);
            if let Ok(mut session) = self.session.try_borrow_mut() {
                if clicked || !self.has_focus.get() {
                    session.reset();
                } else {
                    session.let_go();
                    crate::ipc::report_trouble("composition ended by the app", 0);
                }
            }
            Ok(())
        })
    }
}

// ------------------------------------------------------------ class factory

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<windows::core::IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        if punkouter.is_some() {
            return Err(windows::Win32::Foundation::CLASS_E_NOAGGREGATION.into());
        }
        caught(|| unsafe {
            let tip: ITfTextInputProcessorEx = Tip::new().into();
            let hr = (Interface::vtable(&tip).base__.base__.QueryInterface)(
                Interface::as_raw(&tip),
                riid,
                ppvobject,
            );
            if hr.is_ok() {
                DLL_REF.fetch_add(1, Ordering::SeqCst);
            }
            hr.ok()
        })
    }
    fn LockServer(&self, flock: BOOL) -> Result<()> {
        if flock.as_bool() {
            DLL_REF.fetch_add(1, Ordering::SeqCst);
        } else {
            DLL_REF.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ exports

#[no_mangle]
pub extern "system" fn DllMain(hinst: HINSTANCE, reason: u32, _r: *mut c_void) -> BOOL {
    if reason == 1 {
        unsafe { MODULE = HMODULE(hinst.0) };
    }
    BOOL(1)
}

#[no_mangle]
pub extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    let mut dead = false;
    guard(&mut dead, E_FAIL, || unsafe {
        if rclsid.is_null() || *rclsid != CLSID_TIP {
            return E_NOINTERFACE;
        }
        let factory: IClassFactory = Factory.into();
        (Interface::vtable(&factory).base__.QueryInterface)(Interface::as_raw(&factory), riid, ppv)
    })
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if DLL_REF.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

// -------------------------------------------------------------- registration

fn reg_set_sz(subkey: &str, name: Option<&str>, value: &str) -> Result<()> {
    reg_set_sz_root(HKEY_LOCAL_MACHINE, subkey, name, value)
        .or_else(|_| reg_set_sz_root(HKEY_CURRENT_USER, subkey, name, value))
}
fn reg_set_sz_root(root: HKEY, subkey: &str, name: Option<&str>, value: &str) -> Result<()> {
    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyExW(
            root,
            windows::core::PCWSTR(wide(subkey).as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let data: Vec<u8> = wide(value).iter().flat_map(|u| u.to_le_bytes()).collect();
        let name_w = name.map(wide);
        let r = RegSetValueExW(
            key,
            name_w
                .as_ref()
                .map(|n| windows::core::PCWSTR(n.as_ptr()))
                .unwrap_or(windows::core::PCWSTR::null()),
            None,
            REG_SZ,
            Some(&data),
        );
        let _ = RegCloseKey(key);
        r.ok()
    }
}

fn reg_set_dword(subkey: &str, name: &str, value: u32) -> Result<()> {
    let _ = reg_set_dword_root(HKEY_LOCAL_MACHINE, subkey, name, value);
    reg_set_dword_root(HKEY_CURRENT_USER, subkey, name, value)
}
fn reg_set_dword_root(root: HKEY, subkey: &str, name: &str, value: u32) -> Result<()> {
    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyExW(
            root,
            windows::core::PCWSTR(wide(subkey).as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let r = RegSetValueExW(
            key,
            windows::core::PCWSTR(wide(name).as_ptr()),
            None,
            REG_DWORD,
            Some(&value.to_le_bytes()),
        );
        let _ = RegCloseKey(key);
        r.ok()
    }
}

/// The keyboard as Windows lists it. Windows takes the lengths, and still reads
/// both texts up to a NUL: without one it shows whatever lies behind the name.
unsafe fn add_profile(
    profiles: &ITfInputProcessorProfiles,
    langid: u16,
    profile: &GUID,
) -> Result<()> {
    let (name, icon) = (wide(DISPLAY_NAME), wide(icon_of(langid)));
    let (name, icon) = (&name[..name.len() - 1], &icon[..icon.len() - 1]);
    profiles.AddLanguageProfile(&CLSID_TIP, langid, profile, name, icon, 0)
}

/// What the taskbar shows for the keyboard: V, or E under ENG. Each user has
/// their own, which the shell draws in their theme. Windows fills in the
/// folder of the user, and keeps the path until they sign out: it must stay
/// the same in every version.
fn icon_of(langid: u16) -> &'static str {
    if langid == LANGID_EN_US {
        r"%LOCALAPPDATA%\EasyKey\keyboard-e.ico"
    } else {
        r"%LOCALAPPDATA%\EasyKey\keyboard-v.ico"
    }
}

fn register_profile(profiles: &ITfInputProcessorProfiles, langid: u16, profile: &GUID) {
    unsafe {
        let _ = add_profile(profiles, langid, profile);
        let _ = profiles.EnableLanguageProfile(&CLSID_TIP, langid, profile, true);
    }
    // Per-user CTF mirror (tests without elevation).
    let clsid = guid_str(&CLSID_TIP);
    let prof_key = format!(
        r"Software\Microsoft\CTF\TIP\{clsid}\LanguageProfile\0x{langid:08X}\{}",
        guid_str(profile)
    );
    let _ = reg_set_dword(&prof_key, "Enable", 1);
    let _ = reg_set_sz(&prof_key, Some("Description"), DISPLAY_NAME);
    let _ = reg_set_sz(&prof_key, Some("IconFile"), icon_of(langid));
    let _ = reg_set_dword(&prof_key, "IconIndex", 0);
}

/// Registers for every user, or reports why not. Unlike the test path below
/// nothing is skipped: the installer must not call a keyboard that Windows
/// half accepted a finished install (R-PKG-6).
fn register_machine() -> Result<()> {
    let dll = module_path();
    let class = format!(r"Software\Classes\CLSID\{}", guid_str(&CLSID_TIP));
    let server = format!(r"{class}\InprocServer32");
    reg_set_sz_root(HKEY_LOCAL_MACHINE, &class, None, DISPLAY_NAME)?;
    reg_set_sz_root(HKEY_LOCAL_MACHINE, &server, None, &crate::entry_dll(&dll))?;
    reg_set_sz_root(
        HKEY_LOCAL_MACHINE,
        &server,
        Some("ThreadingModel"),
        "Apartment",
    )?;
    unsafe {
        let profiles: ITfInputProcessorProfiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        profiles.Register(&CLSID_TIP)?;
        // Each user picks the keyboard up through the installer or Windows
        // settings, so neither profile turns itself on for everyone.
        // Those of 2.0.2 and before would stand beside them, without a logo.
        for (langid, old) in [
            (LANGID_VI_VN, OLD_PROFILE_VI),
            (LANGID_EN_US, OLD_PROFILE_EN),
        ] {
            let old = GUID::from_u128(old);
            let _ = profiles.RemoveLanguageProfile(&CLSID_TIP, langid, &old);
        }
        for (langid, profile) in [(LANGID_VI_VN, &PROFILE_VI), (LANGID_EN_US, &PROFILE_EN)] {
            add_profile(&profiles, langid, profile)?;
            profiles.EnableLanguageProfileByDefault(&CLSID_TIP, langid, profile, false)?;
        }
        let categories: ITfCategoryMgr =
            CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        for category in [
            GUID_TFCAT_TIP_KEYBOARD,
            GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
            GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
        ] {
            categories.RegisterCategory(&CLSID_TIP, &category, &CLSID_TIP)?;
        }
    }
    Ok(())
}

/// Can this process write machine-wide classes?
fn is_machine_writer() -> bool {
    unsafe {
        let mut key = HKEY::default();
        let opened = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            windows::core::PCWSTR(wide(r"Software\Classes\CLSID").as_ptr()),
            None,
            KEY_WRITE,
            &mut key,
        );
        if opened.is_ok() {
            let _ = RegCloseKey(key);
        }
        opened.is_ok()
    }
}

/// Per-user registration for tests, which run without elevation.
fn register_for_tests() -> Result<()> {
    let dll = module_path();
    let clsid = guid_str(&CLSID_TIP);
    reg_set_sz(
        &format!(r"Software\Classes\CLSID\{clsid}"),
        None,
        DISPLAY_NAME,
    )?;
    reg_set_sz(
        &format!(r"Software\Classes\CLSID\{clsid}\InprocServer32"),
        None,
        &dll,
    )?;
    reg_set_sz(
        &format!(r"Software\Classes\CLSID\{clsid}\InprocServer32"),
        Some("ThreadingModel"),
        "Apartment",
    )?;
    let tip_key = format!(r"Software\Microsoft\CTF\TIP\{clsid}");
    for cat in [
        GUID_TFCAT_TIP_KEYBOARD,
        GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
        GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    ] {
        let c = guid_str(&cat);
        let _ = reg_set_sz(&format!(r"{tip_key}\Category\Category\{c}"), None, "");
        let _ = reg_set_sz(&format!(r"{tip_key}\Category\Item\{c}"), None, "");
    }
    unsafe {
        if let Ok(profiles) = CoCreateInstance::<_, ITfInputProcessorProfiles>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        ) {
            let _ = profiles.Register(&CLSID_TIP);
            register_profile(&profiles, LANGID_VI_VN, &PROFILE_VI);
            // en-US pairing for EV mode (architecture §3).
            register_profile(&profiles, LANGID_EN_US, &PROFILE_EN);
        }
        if let Ok(mgr) =
            CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
        {
            for cat in [
                GUID_TFCAT_TIP_KEYBOARD,
                GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
                GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
            ] {
                let _ = mgr.RegisterCategory(&CLSID_TIP, &cat, &CLSID_TIP);
            }
        }
    }
    Ok(())
}

fn unregister() {
    let clsid = guid_str(&CLSID_TIP);
    unsafe {
        if let Ok(profiles) = CoCreateInstance::<_, ITfInputProcessorProfiles>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        ) {
            let _ = profiles.EnableLanguageProfile(&CLSID_TIP, LANGID_VI_VN, &PROFILE_VI, false);
            let _ = profiles.EnableLanguageProfile(&CLSID_TIP, LANGID_EN_US, &PROFILE_EN, false);
            let _ = profiles.RemoveLanguageProfile(&CLSID_TIP, LANGID_VI_VN, &PROFILE_VI);
            let _ = profiles.RemoveLanguageProfile(&CLSID_TIP, LANGID_EN_US, &PROFILE_EN);
            let _ = profiles.Unregister(&CLSID_TIP);
        }
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            let _ = RegDeleteTreeW(
                root,
                windows::core::PCWSTR(wide(&format!(r"Software\Classes\CLSID\{clsid}")).as_ptr()),
            );
            let _ = RegDeleteTreeW(
                root,
                windows::core::PCWSTR(
                    wide(&format!(r"Software\Microsoft\CTF\TIP\{clsid}")).as_ptr(),
                ),
            );
        }
    }
}

#[no_mangle]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    let mut dead = false;
    guard(&mut dead, E_FAIL, || {
        let result = if is_machine_writer() {
            register_machine()
        } else {
            register_for_tests()
        };
        match result {
            Ok(()) => S_OK,
            Err(e) => e.code(),
        }
    })
}

#[no_mangle]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    let mut dead = false;
    guard(&mut dead, E_FAIL, || {
        unregister();
        S_OK
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A text that refuses every edit until `opens`.
    #[implement(ITfContext)]
    struct Busy {
        opens: Cell<bool>,
    }

    impl ITfContext_Impl for Busy_Impl {
        fn RequestEditSession(
            &self,
            _tid: u32,
            session: Ref<ITfEditSession>,
            _flags: TF_CONTEXT_EDIT_CONTEXT_FLAGS,
        ) -> Result<HRESULT> {
            if !self.opens.get() {
                return Ok(TF_E_SYNCHRONOUS);
            }
            Ok(unsafe { session.ok()?.DoEditSession(1) }.map_or_else(|e| e.code(), |()| S_OK))
        }
        fn InWriteSession(&self, _: u32) -> Result<BOOL> {
            Err(E_FAIL.into())
        }
        fn GetSelection(
            &self,
            _: u32,
            _: u32,
            _: u32,
            _: *mut TF_SELECTION,
            _: *mut u32,
        ) -> Result<()> {
            Err(E_FAIL.into())
        }
        fn SetSelection(&self, _: u32, _: u32, _: *const TF_SELECTION) -> Result<()> {
            Err(E_FAIL.into())
        }
        fn GetStart(&self, _: u32) -> Result<ITfRange> {
            Err(E_FAIL.into())
        }
        fn GetEnd(&self, _: u32) -> Result<ITfRange> {
            Err(E_FAIL.into())
        }
        fn GetActiveView(&self) -> Result<ITfContextView> {
            Err(E_FAIL.into())
        }
        fn EnumViews(&self) -> Result<IEnumTfContextViews> {
            Err(E_FAIL.into())
        }
        fn GetStatus(&self) -> Result<TS_STATUS> {
            Err(E_FAIL.into())
        }
        fn GetProperty(&self, _: *const GUID) -> Result<ITfProperty> {
            Err(E_FAIL.into())
        }
        fn GetAppProperty(&self, _: *const GUID) -> Result<ITfReadOnlyProperty> {
            Err(E_FAIL.into())
        }
        fn TrackProperties(
            &self,
            _: *const *const GUID,
            _: u32,
            _: *const *const GUID,
            _: u32,
        ) -> Result<ITfReadOnlyProperty> {
            Err(E_FAIL.into())
        }
        fn EnumProperties(&self) -> Result<IEnumTfProperties> {
            Err(E_FAIL.into())
        }
        fn GetDocumentMgr(&self) -> Result<ITfDocumentMgr> {
            Err(E_FAIL.into())
        }
        fn CreateRangeBackup(&self, _: u32, _: Ref<ITfRange>) -> Result<ITfRangeBackup> {
            Err(E_FAIL.into())
        }
    }

    #[implement(ITfComposition)]
    struct Word {
        ended: Cell<bool>,
    }

    impl ITfComposition_Impl for Word_Impl {
        fn GetRange(&self) -> Result<ITfRange> {
            Err(E_FAIL.into())
        }
        fn ShiftStart(&self, _: u32, _: Ref<ITfRange>) -> Result<()> {
            Err(E_FAIL.into())
        }
        fn ShiftEnd(&self, _: u32, _: Ref<ITfRange>) -> Result<()> {
            Err(E_FAIL.into())
        }
        fn EndComposition(&self, _: u32) -> Result<()> {
            self.ended.set(true);
            Ok(())
        }
    }

    #[test]
    fn a_composition_that_the_host_kept_open_ends_later() {
        let tip = ComObject::new(Tip::new());
        let host = ComObject::new(Busy {
            opens: Cell::new(false),
        });
        let context: ITfContext = host.to_interface();
        let word = ComObject::new(Word {
            ended: Cell::new(false),
        });
        tip.composition.replace(Some(word.to_interface()));

        let action = SessionAction::Commit("việt".into());
        assert!(tip.apply(&context, action, None) == Applied::No);
        // The next word must not go into it.
        assert!(tip.composition.borrow().is_none());
        tip.end_left_open();
        assert!(!word.ended.get(), "the host is still busy");
        host.opens.set(true);
        tip.end_left_open();
        assert!(word.ended.get());
        assert!(tip.left_open.borrow().is_none());

        // The host may end it by itself.
        let sink: ITfCompositionSink = tip.to_interface();
        let open: ITfComposition = word.to_interface();
        tip.left_open.replace(Some((context, open.clone())));
        unsafe { sink.OnCompositionTerminated(1, &open) }.unwrap();
        assert!(tip.left_open.borrow().is_none());
    }

    /// A panic that leaves one of these would end the app.
    #[test]
    fn a_fault_in_a_sink_stays_inside() {
        let tip = ComObject::new(Tip::new());
        let (focus, composing): (ITfThreadFocusSink, ITfCompositionSink) =
            (tip.to_interface(), tip.to_interface());
        let processor: ITfTextInputProcessorEx = tip.to_interface();
        unsafe {
            {
                // Each of them wants to change one of these.
                let _manager = tip.thread_mgr.borrow_mut();
                let _composition = tip.composition.borrow_mut();
                assert!(focus.OnSetThreadFocus().is_err());
                assert!(composing.OnCompositionTerminated(0, None).is_err());
                assert!(processor.Deactivate().is_err());
            }
            assert!(processor.Activate(None, 1).is_err());
            assert!(composing.OnCompositionTerminated(0, None).is_ok());
        }
    }

    #[test]
    fn key_probe_respects_session_and_tip_latches() {
        let sink: ITfKeyEventSink = Tip::new().into();
        let tip: &Tip = unsafe { sink.as_impl() };
        let probe = || unsafe {
            sink.OnTestKeyDown(None, WPARAM(VK_SPACE.0 as usize), LPARAM(0))
                .unwrap()
                .as_bool()
        };
        assert!(!probe(), "pass-through must leave spaces to the host");
        // As activation does with no kill switch set.
        tip.kill_switch.set(false);
        assert!(probe());
        {
            let busy = tip.session.borrow_mut();
            assert!(!probe(), "reentrant probes must pass through");
            assert!(busy.visible().is_empty());
        }
        assert!(probe());
        tip.session.borrow_mut().feed_panicking();
        assert!(!probe(), "engine panic must disable key interception");
        *tip.session.borrow_mut() = Session::new(Default::default(), false);
        assert!(probe());
        tip.dead.set(true);
        assert!(!probe());
    }
}
