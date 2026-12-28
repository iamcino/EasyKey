//! The switches that ask Windows first: "Run as administrator" and "Install
//! updates automatically".

use crate::settings::registry::RegistrySettingsStore;
use crate::settings::UiLanguage;
use crate::update_win::{is_installed, untouched_for};
use crate::{apply_settings_to_window, SettingsWindow, ShellState};
use easykey_install::names::{
    ADMIN_START_ARG, NORMAL_START_ARG, SETUP_EXE, SHELL_BY_TASK_ARG, SHELL_TRAY_ARG, UPDATES_ON_ARG,
};
use easykey_install::win::admin_start::{self, Task};
use easykey_install::win::user;
use slint::winit_030::winit::event_loop::{ActiveEventLoop, ControlFlow, DeviceEvents};
use slint::winit_030::{CustomApplicationHandler, EventResult};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

type Shell = ShellState<RegistrySettingsStore>;

/// What to start when this shell has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    WithRights,
    WithoutRights,
    /// To give back the memory of the graphics card.
    InTheTray,
    /// The graphics card did not start.
    OnTheProcessor,
}

static NEXT: Mutex<Option<Next>> = Mutex::new(None);

fn start_afterwards(what: Next) {
    if let Ok(mut next) = NEXT.lock() {
        next.get_or_insert(what);
    }
}

/// At startup, before this process becomes the shell: true when a shell
/// with administrator rights starts instead, so this one has to end.
pub fn handed_over(run_as_admin: bool) -> bool {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    // From the task already. If Windows gave no rights, asking again would
    // go round in circles.
    if !run_as_admin
        || arguments.iter().any(|arg| arg == SHELL_BY_TASK_ARG)
        || user::is_elevated()
        || !is_installed()
    {
        return false;
    }
    std::env::current_exe().is_ok_and(|shell| admin_start::start(&shell, &arguments.join(" ")))
}

/// At the very end, once this process is no longer the shell.
pub fn start_next() {
    let next = NEXT.lock().ok().and_then(|mut next| next.take());
    let (Some(next), Ok(shell)) = (next, std::env::current_exe()) else {
        return;
    };
    let started = match next {
        Next::WithRights => admin_start::start(&shell, ""),
        Next::WithoutRights => admin_start::start_without_rights(&shell).is_ok(),
        Next::InTheTray => Command::new(&shell).arg(SHELL_TRAY_ARG).spawn().is_ok(),
        Next::OnTheProcessor => Command::new(&shell)
            .arg("--settings")
            .env("SLINT_BACKEND", "winit-software")
            .spawn()
            .is_ok(),
    };
    if !started {
        let _ = Command::new(shell).spawn();
    }
}

pub fn setup_program() -> Option<PathBuf> {
    let setup = std::env::current_exe().ok()?.with_file_name(SETUP_EXE);
    setup.exists().then_some(setup)
}

/// The "Run as administrator" switch. It asks Windows first; the setting
/// changes only when that worked, and EasyKey then starts again.
pub fn wire_admin_switch(ui: &SettingsWindow, shell: Rc<Shell>, tell: impl Fn(&str) + 'static) {
    {
        let weak = ui.as_weak();
        let shell = shell.clone();
        ui.on_admin_start_changed(move |wanted| {
            let Some(ui) = weak.upgrade() else { return };
            let english = matches!(shell.settings.borrow().ui_language, UiLanguage::English);
            if let Some((vi, en)) = refusal(wanted) {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                tell(if english { en } else { vi });
                return;
            }
            // The UAC prompt waits for the person; the window must not.
            let weak = weak.clone();
            std::thread::spawn(move || {
                let done = ask_windows(if wanted {
                    ADMIN_START_ARG
                } else {
                    NORMAL_START_ARG
                });
                if let Err(error) = &done {
                    tracing::warn!(%error, "administrator start was not changed");
                }
                let done = done.is_ok();
                let _ =
                    weak.upgrade_in_event_loop(move |ui| ui.invoke_admin_start_done(wanted, done));
            });
        });
    }
    let weak = ui.as_weak();
    ui.on_admin_start_done(move |wanted, done| {
        if done {
            shell.settings.borrow_mut().run_as_admin = wanted;
            shell.save_and_publish();
        }
        if let Some(ui) = weak.upgrade() {
            apply_settings_to_window(&ui, &shell.settings.borrow());
        }
        if done && user::is_elevated() != wanted {
            start_afterwards(if wanted {
                Next::WithRights
            } else {
                Next::WithoutRights
            });
            let _ = slint::quit_event_loop();
        }
    });
}

/// "Install updates automatically", when switched on. Windows asks this once;
/// the task it allows stays, so that switching off and on asks nothing. The
/// task can only bring the newest EasyKey.
pub fn wire_update_switch(ui: &SettingsWindow, shell: Rc<Shell>, tell: impl Fn(&str) + 'static) {
    let weak = ui.as_weak();
    {
        let shell = shell.clone();
        ui.on_install_updates_wanted(move || {
            let Some(ui) = weak.upgrade() else { return };
            if let Some((vi, en)) = refusal(true) {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                tell(if shell.settings.borrow().in_english() {
                    en
                } else {
                    vi
                });
                return;
            }
            let weak = weak.clone();
            std::thread::spawn(move || {
                let ready = std::env::current_exe()
                    .is_ok_and(|shell| admin_start::is_ready(Task::Update, &shell));
                let allowed = ready
                    || ask_windows(UPDATES_ON_ARG)
                        .inspect_err(|error| tracing::warn!(%error, "updates stay by hand"))
                        .is_ok();
                let _ = weak
                    .upgrade_in_event_loop(move |ui| ui.invoke_install_updates_allowed(allowed));
            });
        });
    }
    let weak = ui.as_weak();
    ui.on_install_updates_allowed(move |allowed| {
        if allowed {
            shell.settings.borrow_mut().install_updates = true;
            shell.save_and_publish();
        }
        if let Some(ui) = weak.upgrade() {
            apply_settings_to_window(&ui, &shell.settings.borrow());
        }
    });
}

/// Why the setup program cannot be asked for administrator rights.
fn refusal(wanted: bool) -> Option<(&'static str, &'static str)> {
    if !is_installed() || setup_program().is_none() {
        Some(("Cần cài EasyKey trước", "Install EasyKey first"))
    } else if wanted && !admin_start::can_be_admin() {
        Some((
            "Tài khoản này không có quyền Admin",
            "This account has no administrator rights",
        ))
    } else {
        None
    }
}

fn ask_windows(switch: &str) -> std::io::Result<()> {
    let setup = setup_program().ok_or(std::io::ErrorKind::NotFound)?;
    let arguments = format!("{switch} {}", admin_start::current_user()?);
    match user::run_elevated(&setup, &arguments)? {
        0 => Ok(()),
        code => Err(std::io::Error::other(format!("exit code {code}"))),
    }
}

/// The graphics card draws the windows, through Direct3D 12, and starts with
/// the first of them. The processor draws where there is no card, or one whose
/// driver draws wrong.
///
/// `in_tray` when no window opens by itself: see [`make_windows`].
pub fn select_backend(in_tray: bool) {
    use slint::winit_030::winit::platform::windows::{
        CornerPreference, WindowAttributesExtWindows,
    };

    MAKE_WINDOWS.store(!in_tray, Ordering::Relaxed);
    let backend = slint::BackendSelector::new()
        .with_winit_custom_application_handler(OnlyTheTray)
        .with_winit_window_attributes_hook(|window| {
            // Windows gives round corners a shadow, around the whole window.
            window.with_corner_preference(if OWN_SHADOW.get() {
                CornerPreference::DoNotRound
            } else {
                CornerPreference::Round
            })
        });
    // Whoever names a renderer gets it.
    let selected = if std::env::var_os("SLINT_BACKEND").is_some() {
        backend.select()
    } else if std::env::var_os(DRAW_THROUGH).is_some() || finds_card() {
        if std::env::var_os(DRAW_THROUGH).is_none() {
            std::env::set_var(DRAW_THROUGH, "dx12");
        }
        CARD.store(true, Ordering::Relaxed);
        by_card(|| backend.select())
    } else {
        backend.renderer_name("software".into()).select()
    };
    if let Err(error) = selected {
        // Slint picks its own then, without the handler.
        tracing::warn!(%error, "backend");
    }
}

/// The graphics card draws. False on the processor.
static CARD: AtomicBool = AtomicBool::new(false);

pub fn has_card() -> bool {
    CARD.load(Ordering::Relaxed)
}

/// Slint reads both for each window. Set, the second one keeps it from
/// starting every driver only to see whether there is a card.
const DRAW_THROUGH: &str = "WGPU_BACKEND";
const DO_NOT_LOOK: &str = "SLINT_WGPU_CPU";

/// Is there a graphics card that draws right? This does not start its driver.
fn finds_card() -> bool {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
    };
    // SAFETY: COM objects that count their owners, used on this thread only.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return false;
        };
        // Slint takes the first one too: the card of the main screen.
        let first = (0..)
            .map_while(|index| factory.EnumAdapters1(index).ok())
            .filter_map(|adapter| Some((adapter.GetDesc1().ok()?, adapter)))
            .find(|(card, _)| card.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0);
        let Some((card, adapter)) = first else {
            return false;
        };
        let driver = adapter.CheckInterfaceSupport(&IDXGIDevice::IID).ok();
        let right = draws_right(card.VendorId, driver);
        let name = String::from_utf16_lossy(&card.Description);
        let version = driver.map(|driver| {
            [48, 32, 16, 0]
                .map(|shift| (driver >> shift & 0xffff).to_string())
                .join(".")
        });
        tracing::info!(
            card = name.trim_end_matches('\0'),
            driver = version,
            right,
            "graphics"
        );
        right
    }
}

/// Intel's drivers for its older graphics, up to the tenth generation of its
/// processors, stop at 31.0.101.2xxx. With one of them, a window 440 pixels
/// wide was seen drawn as if it were 512 wide: squeezed, with an empty strip
/// at its right side. No error says so.
fn draws_right(vendor: u32, driver: Option<i64>) -> bool {
    const INTEL: u32 = 0x8086;
    const FIRST_GOOD: i64 = 31 << 48 | 101 << 16 | 3000;
    vendor != INTEL || driver.is_some_and(|driver| driver >= FIRST_GOOD)
}

/// Make a window that the graphics card draws, where there is one.
pub fn by_card<T>(make: impl FnOnce() -> T) -> T {
    if !has_card() {
        return make();
    }
    // Not for longer: a program that EasyKey starts would get it as well.
    std::env::set_var(DO_NOT_LOOK, "1");
    let made = make();
    std::env::remove_var(DO_NOT_LOOK);
    made
}

/// Make a small window that has to be there at once. The processor draws it:
/// for each window the card needs up to a second to start.
pub fn by_processor<C: ComponentHandle>(
    make: impl FnOnce() -> Result<C, slint::PlatformError>,
) -> Result<C, slint::PlatformError> {
    if !has_card() {
        return make();
    }
    let through = std::env::var_os(DRAW_THROUGH).unwrap_or_default();
    // No such way: Slint finds no card, and takes the processor.
    std::env::set_var(DRAW_THROUGH, "none");
    let made = make();
    if let Ok(component) = &made {
        // Slint chooses here at the latest.
        component.window();
    }
    std::env::set_var(DRAW_THROUGH, through);
    made
}

/// The event loop has ended with an error. If the card did not start, EasyKey
/// opens again on the processor.
pub fn after_error() {
    if has_card() {
        start_afterwards(Next::OnTheProcessor);
    }
}

/// The very end. A driver that is given back while the program ends can take
/// it down, so then Windows cleans up.
pub fn leave(failed: bool) {
    if has_card() {
        std::process::exit(failed.into());
    }
}

/// How long nobody has touched the computer before EasyKey starts anew.
const LEFT_ALONE: Duration = Duration::from_secs(120);

thread_local! {
    static REST: slint::Timer = slint::Timer::default();
    static MAY_REST: RefCell<Option<Box<dyn Fn() -> bool>>> = const { RefCell::new(None) };
}

/// After a window was open, the driver of the card keeps up to 250 MB until
/// the program ends. So EasyKey starts anew, in the tray, once its windows are
/// closed, nobody is at the computer and `may` allows it.
pub fn rest_when_left_alone(may: impl Fn() -> bool + 'static) {
    MAY_REST.set(Some(Box::new(may)));
    if MAKE_WINDOWS.load(Ordering::Relaxed) {
        wait_to_rest();
    }
}

fn wait_to_rest() {
    if !has_card() {
        return;
    }
    REST.with(|timer| {
        timer.start(slint::TimerMode::Repeated, LEFT_ALONE / 4, || {
            let may = MAY_REST.with_borrow(|may| may.as_ref().is_some_and(|may| may()));
            if may && untouched_for() >= LEFT_ALONE && !is_a_window_open() {
                tracing::info!("starts anew to give memory back");
                start_afterwards(Next::InTheTray);
                let _ = slint::quit_event_loop();
            }
        });
    });
}

/// Also a dialog of Windows that EasyKey has opened, and a window that is
/// minimised. The window with which winit wakes itself counts as visible, but
/// nobody sees it.
fn is_a_window_open() -> bool {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GetClassNameW, IsWindowVisible,
    };
    unsafe extern "system" fn look(window: HWND, open: LPARAM) -> i32 {
        let mut name = [0; 64];
        let length = GetClassNameW(window, name.as_mut_ptr(), name.len() as i32);
        let name = String::from_utf16_lossy(&name[..length.max(0) as usize]);
        let seen = IsWindowVisible(window) != 0 && name != "Winit Thread Event Target";
        if seen {
            *(open as *mut bool) = true;
        }
        (!seen).into()
    }
    let mut open = false;
    // SAFETY: `look` gets the pointer to `open` only during this call.
    unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(look), &raw mut open as LPARAM) };
    open
}

thread_local! {
    static OWN_SHADOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Make a window that draws its own corners and shadow, inside a clear edge.
/// With the shadow of Windows as well, that edge would show as a pale frame.
pub fn with_own_shadow<C: ComponentHandle>(
    make: impl FnOnce() -> Result<C, slint::PlatformError>,
) -> Result<C, slint::PlatformError> {
    OWN_SHADOW.set(true);
    let made = make();
    if let Ok(component) = &made {
        // Slint asks for the attributes of the window here at the latest.
        component.window();
    }
    OWN_SHADOW.set(false);
    made
}

static MAKE_WINDOWS: AtomicBool = AtomicBool::new(true);

/// A window is about to open. Slint makes the main window, hidden, as soon as
/// the program runs, and with it loads the driver of the graphics card: many
/// megabytes, all day, for a window that most days nobody opens. So after a
/// start in the tray it has to wait for this.
pub fn make_windows() {
    if !MAKE_WINDOWS.swap(true, Ordering::Relaxed) {
        wait_to_rest();
    }
}

struct OnlyTheTray;

impl CustomApplicationHandler for OnlyTheTray {
    fn resumed(&mut self, events: &ActiveEventLoop) -> EventResult {
        // winit asks Windows for raw input, and in the windows of a program
        // that has asked, Windows does not call that program's own keyboard
        // hook: nothing typed there would become Vietnamese.
        events.listen_device_events(DeviceEvents::Never);
        if MAKE_WINDOWS.load(Ordering::Relaxed) {
            EventResult::Propagate
        } else {
            EventResult::PreventDefault
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) -> EventResult {
        if MAKE_WINDOWS.load(Ordering::Relaxed) {
            return EventResult::Propagate;
        }
        // Slint makes the windows here, and sets the time of the next timer.
        // Without windows only the second is left to do.
        if let Some(next) = slint::platform::duration_until_next_timer_update() {
            events.set_control_flow(ControlFlow::wait_duration(next));
        }
        EventResult::PreventDefault
    }
}

/// Runs `changed` on a thread of its own each time Windows or its taskbar turns
/// light or dark.
pub fn watch_light_and_dark(changed: impl Fn() + Send + 'static) {
    use windows_sys::Win32::System::Registry::{
        RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY_CURRENT_USER, KEY_NOTIFY,
        REG_NOTIFY_CHANGE_LAST_SET,
    };
    const COLOURS: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    /// Windows writes several values, one after the other.
    const SETTLE: std::time::Duration = std::time::Duration::from_millis(150);

    let path: Vec<u16> = COLOURS.encode_utf16().chain([0]).collect();
    let watch = move || {
        let mut key = std::ptr::null_mut();
        // SAFETY: a NUL-terminated path, and a key that stays open as long as
        // the thread uses it.
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_NOTIFY, &mut key) != 0 {
                return;
            }
            let events = REG_NOTIFY_CHANGE_LAST_SET;
            while RegNotifyChangeKeyValue(key, 0, events, std::ptr::null_mut(), 0) == 0 {
                std::thread::sleep(SETTLE);
                changed();
            }
        }
    };
    let _ = std::thread::Builder::new()
        .name("easykey2-colours".into())
        .spawn(watch);
}

#[cfg(test)]
mod tests {
    use super::draws_right;

    fn version([a, b, c, d]: [i64; 4]) -> Option<i64> {
        Some(a << 48 | b << 32 | c << 16 | d)
    }

    #[test]
    fn old_drivers_of_intel_leave_the_drawing_to_the_processor() {
        const INTEL: u32 = 0x8086;
        for old in [[20, 19, 15, 5171], [27, 20, 100, 9664], [31, 0, 101, 2141]] {
            assert!(!draws_right(INTEL, version(old)), "{old:?}");
        }
        for new in [[31, 0, 101, 4953], [32, 0, 101, 6987]] {
            assert!(draws_right(INTEL, version(new)), "{new:?}");
        }
        assert!(!draws_right(INTEL, None));
        assert!(draws_right(0x1002, version([31, 0, 101, 2141])));
        assert!(draws_right(0x10de, None));
    }
}
