//! COM server, TSF profile registration and composition.
//! Per-user registration (HKCU) so a test needs no elevation;
//! installer owns the per-machine path. Every FFI entry is wrapped
//! in `crate::guard`: a panic degrades to pass-through (R-PERF-2).

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use easykey_engine::Revision;
use windows::core::{implement, AsImpl, IUnknownImpl, Interface, Ref, Result, BOOL, GUID, HRESULT};
use windows::Win32::Foundation::{
    E_FAIL, E_NOINTERFACE, HINSTANCE, HMODULE, LPARAM, S_FALSE, S_OK, WPARAM,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, IClassFactory, IClassFactory_Impl, CLSCTX_INPROC_SERVER,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_DWORD,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardState, ToUnicode, VK_BACK, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowLongW, GWL_STYLE};

use crate::{
    guard, is_password_scope, kill_switch_active, Session, SessionAction, DISPLAY_NAME,
    LANGID_EN_US, LANGID_VI_VN,
};

pub const CLSID_TIP: GUID = GUID::from_u128(0xc79104b3_3d92_47d9_b892_b3e538ccf141);
pub const PROFILE_VI: GUID = GUID::from_u128(0x957a37a2_9335_4772_9085_22becb33efeb);
pub const PROFILE_EN: GUID = GUID::from_u128(0xdea7702d_4fba_49c7_91df_ddfda257656b);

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
/// DWORD, plus bad_versions list file in %LOCALAPPDATA%\EasyKey2.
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
                    .join("EasyKey2")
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

#[implement(ITfTextInputProcessorEx, ITfKeyEventSink, ITfCompositionSink)]
struct Tip {
    client_id: Cell<u32>,
    session: RefCell<Session>,
    composition: RefCell<Option<ITfComposition>>,
    dead: Cell<bool>,
    kill_switch: Cell<bool>,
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
            dead: Cell::new(false),
            kill_switch: Cell::new(true),
        }
    }

    /// Pull the latest shell snapshot from the pipe feed into the
    /// Session. Called at activation and before every key so a live
    /// settings flip takes effect without a host restart. No snapshot
    /// yet (shell absent) leaves the default Context + kill switch.
    fn refresh_settings(&self) {
        if let Some(snap) = settings_feed().latest() {
            if let Ok(mut s) = self.session.try_borrow_mut() {
                s.apply_settings(&snap, self.kill_switch.get());
            }
        }
    }
}

impl Tip_Impl {
    /// Is the caret in a password field (spec section 3.10)? Asked at the
    /// start of a word only: a composition never spans two fields. `None`
    /// means the host refused to say.
    fn in_password_field(&self, context: &ITfContext) -> Option<bool> {
        let ask = self
            .session
            .try_borrow()
            .is_ok_and(|s| s.raw_password && s.visible().is_empty());
        if !ask {
            return Some(false);
        }
        if view_is_password_edit(context) {
            return Some(true);
        }
        let session: ITfEditSession = ScopeSession {
            context: context.clone(),
            secret: Cell::new(None),
        }
        .into();
        unsafe {
            let _ =
                context.RequestEditSession(self.client_id.get(), &session, TF_ES_SYNC | TF_ES_READ);
            let scope: &ScopeSession = session.as_impl();
            scope.secret.get()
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
        let km: ITfKeystrokeMgr = ptim.cast()?;
        let sink: ITfKeyEventSink = self.to_interface();
        unsafe { km.AdviseKeyEventSink(tid, &sink, true) }?;
        Ok(())
    }
}

impl ITfTextInputProcessor_Impl for Tip_Impl {
    fn Activate(&self, ptim: Ref<ITfThreadMgr>, tid: u32) -> Result<()> {
        match ptim.as_ref() {
            Some(tm) => self.advise(tm, tid),
            None => Err(E_FAIL.into()),
        }
    }
    fn Deactivate(&self) -> Result<()> {
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for Tip_Impl {
    fn ActivateEx(&self, ptim: Ref<ITfThreadMgr>, tid: u32, _flags: u32) -> Result<()> {
        match ptim.as_ref() {
            Some(tm) => self.advise(tm, tid),
            None => Err(E_FAIL.into()),
        }
    }
}

/// Edit session applying one SessionAction to the composition range.
#[implement(ITfEditSession)]
struct ApplySession {
    context: ITfContext,
    sink: ITfCompositionSink,
    action: SessionAction,
    composition: RefCell<Option<ITfComposition>>,
}

impl ITfEditSession_Impl for ApplySession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe {
            let (text, commit) = match &self.action {
                SessionAction::Update(t) => (t.clone(), false),
                SessionAction::Commit(t) => (t.clone(), true),
                SessionAction::CommitAndRevise(t, _) => (t.clone(), true),
                SessionAction::PassThrough => return Ok(()),
            };
            let mut comp_slot = self.composition.borrow_mut();
            if comp_slot.is_none() {
                let mut sel = [TF_SELECTION::default()];
                let mut fetched: u32 = 0;
                self.context
                    .GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut fetched)?;
                if fetched == 0 {
                    return Err(E_FAIL.into());
                }
                let range: ITfRange = match &*sel[0].range {
                    Some(r) => r.clone(),
                    None => return Err(E_FAIL.into()),
                };
                let cc: ITfContextComposition = self.context.cast()?;
                *comp_slot = Some(cc.StartComposition(ec, &range, &self.sink)?);
            }
            let comp = comp_slot.as_ref().unwrap().clone();
            let range = comp.GetRange()?;
            let wide_text: Vec<u16> = text.encode_utf16().collect();
            range.SetText(ec, 0, &wide_text)?;
            // Collapse selection to the end of the composition.
            let mut sel = TF_SELECTION {
                range: std::mem::ManuallyDrop::new(Some(range.clone())),
                style: TF_SELECTIONSTYLE {
                    ase: TF_AE_END,
                    fInterimChar: BOOL(0),
                },
            };
            let _ = self.context.SetSelection(ec, std::slice::from_ref(&sel));
            std::mem::ManuallyDrop::drop(&mut sel.range);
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
        }
    }
}

/// Changes the text just before `word`, only if it still reads as the
/// engine left it: the person or the host may have edited it since.
unsafe fn revise_before(ec: u32, word: &ITfRange, revision: &Revision) -> Result<()> {
    let old: Vec<u16> = revision.before.encode_utf16().collect();
    let new: Vec<u16> = revision.after.encode_utf16().collect();
    word.Collapse(ec, TF_ANCHOR_START)?;
    let mut moved = 0;
    word.ShiftStart(ec, -(old.len() as i32), &mut moved, std::ptr::null())?;
    // Two spare units: a longer answer is a mismatch as well.
    let mut found = vec![0u16; old.len() + 2];
    let mut count = 0;
    word.GetText(ec, 0, &mut found, &mut count)?;
    if moved == -(old.len() as i32) && found[..count as usize] == old[..] {
        word.SetText(ec, 0, &new)?;
    }
    Ok(())
}

/// Read-only edit session: the input scopes at the selection. Stays
/// `None` when the host never ran it (session refused).
#[implement(ITfEditSession)]
struct ScopeSession {
    context: ITfContext,
    secret: Cell<Option<bool>>,
}

impl ITfEditSession_Impl for ScopeSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        // A host that publishes no scope is an ordinary text field.
        let scopes = unsafe { input_scopes(&self.context, ec) }.unwrap_or_default();
        self.secret.set(Some(is_password_scope(&scopes)));
        Ok(())
    }
}

unsafe fn input_scopes(context: &ITfContext, ec: u32) -> Result<Vec<i32>> {
    let mut sel = [TF_SELECTION::default()];
    let mut fetched = 0u32;
    context.GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut fetched)?;
    // Take the range out so its reference is released on return.
    let range = std::mem::ManuallyDrop::take(&mut sel[0].range).ok_or(E_FAIL)?;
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

fn vk_to_key(vk: usize) -> Option<easykey_engine::Key> {
    use easykey_engine::Key;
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
                ToUnicode(vk as u32, 0, Some(&state), &mut buf, 0)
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

impl ITfKeyEventSink_Impl for Tip_Impl {
    fn OnSetFocus(&self, _fg: BOOL) -> Result<()> {
        Ok(())
    }
    fn OnTestKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, _l: LPARAM) -> Result<BOOL> {
        // Eat only keys the engine consumes. Refreshing settings is
        // idempotent and must happen here too: a live flip to
        // pass-through has to stop eating keys at the test stage.
        // TSF can re-enter while a session is borrowed. Never panic in a probe.
        self.refresh_settings();
        let enabled = !self.dead.get()
            && self
                .session
                .try_borrow()
                .is_ok_and(|s| !s.pass_through && !s.dead);
        if !enabled || vk_to_key(wparam.0).is_none() {
            return Ok(BOOL(0));
        }
        // A refusal is not an answer at the probe stage; OnKeyDown asks
        // again and stays raw if the host still refuses.
        let mut dead = false;
        let secret = guard(&mut dead, true, || {
            pic.as_ref()
                .is_some_and(|context| self.in_password_field(context) == Some(true))
        });
        Ok(BOOL::from(!secret))
    }
    fn OnTestKeyUp(&self, _pic: Ref<ITfContext>, _w: WPARAM, _l: LPARAM) -> Result<BOOL> {
        Ok(BOOL(0))
    }
    fn OnKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, _l: LPARAM) -> Result<BOOL> {
        let mut dead = self.dead.get();
        let eaten = guard(&mut dead, false, || {
            self.refresh_settings();
            let key = match vk_to_key(wparam.0) {
                Some(k) => k,
                None => return false,
            };
            let context = match pic.as_ref() {
                Some(c) => c.clone(),
                None => return false,
            };
            if self.in_password_field(&context) != Some(false) {
                // Raw, and the engine never sees the key.
                self.session.borrow_mut().reset();
                return false;
            }
            let action = self.session.borrow_mut().feed(key);
            if action == SessionAction::PassThrough {
                return false;
            }
            let session: ITfEditSession = ApplySession {
                context: context.clone(),
                sink: self.to_interface(),
                action,
                composition: RefCell::new(self.composition.borrow().clone()),
            }
            .into();
            // Synchronous read/write: composition state must be exact
            // before the next key (async refused in Edge,
            // sync is the production choice; refusal -> pass-through).
            match unsafe {
                context.RequestEditSession(
                    self.client_id.get(),
                    &session,
                    TF_ES_SYNC | TF_ES_READWRITE,
                )
            } {
                Ok(hr) if hr.is_ok() => {
                    // Adopt composition handle the session created/ended.
                    let apply: &ApplySession = unsafe { session.as_impl() };
                    *self.composition.borrow_mut() = apply.composition.borrow().clone();
                    true
                }
                _ => false,
            }
        });
        self.dead.set(dead);
        Ok(BOOL(if eaten { 1 } else { 0 }))
    }
    fn OnKeyUp(&self, _pic: Ref<ITfContext>, _w: WPARAM, _l: LPARAM) -> Result<BOOL> {
        Ok(BOOL(0))
    }
    fn OnPreservedKey(&self, _pic: Ref<ITfContext>, _g: *const GUID) -> Result<BOOL> {
        Ok(BOOL(0))
    }
}

impl ITfCompositionSink_Impl for Tip_Impl {
    fn OnCompositionTerminated(&self, _ec: u32, _c: Ref<ITfComposition>) -> Result<()> {
        // The host ended the composition (click, focus change): its text
        // is final, so the next key must not rewrite it.
        *self.composition.borrow_mut() = None;
        if let Ok(mut session) = self.session.try_borrow_mut() {
            session.reset();
        }
        Ok(())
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
        let tip: ITfTextInputProcessorEx = Tip::new().into();
        unsafe {
            let hr = (Interface::vtable(&tip).base__.base__.QueryInterface)(
                Interface::as_raw(&tip),
                riid,
                ppvobject,
            );
            if hr.is_ok() {
                DLL_REF.fetch_add(1, Ordering::SeqCst);
            }
            hr.ok()
        }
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

fn register_profile(profiles: &ITfInputProcessorProfiles, langid: u16, profile: &GUID, dll: &str) {
    unsafe {
        let _ = profiles.AddLanguageProfile(
            &CLSID_TIP,
            langid,
            profile,
            &wide(DISPLAY_NAME),
            &wide(dll),
            0,
        );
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
    let _ = reg_set_sz(&prof_key, Some("IconFile"), dll);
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
    reg_set_sz_root(HKEY_LOCAL_MACHINE, &server, None, &dll)?;
    reg_set_sz_root(
        HKEY_LOCAL_MACHINE,
        &server,
        Some("ThreadingModel"),
        "Apartment",
    )?;
    let name: Vec<u16> = DISPLAY_NAME.encode_utf16().collect();
    let icon: Vec<u16> = dll.encode_utf16().collect();
    unsafe {
        let profiles: ITfInputProcessorProfiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        profiles.Register(&CLSID_TIP)?;
        // Each user picks the keyboard up through the installer or Windows
        // settings, so neither profile turns itself on for everyone.
        for (langid, profile) in [(LANGID_VI_VN, &PROFILE_VI), (LANGID_EN_US, &PROFILE_EN)] {
            profiles.AddLanguageProfile(&CLSID_TIP, langid, profile, &name, &icon, 0)?;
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
            register_profile(&profiles, LANGID_VI_VN, &PROFILE_VI, &dll);
            // en-US pairing for EV mode (architecture §3).
            register_profile(&profiles, LANGID_EN_US, &PROFILE_EN, &dll);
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
        tip.session.borrow_mut().pass_through = false;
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
