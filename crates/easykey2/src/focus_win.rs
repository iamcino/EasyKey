//! Which app is in front (Windows edge of [`crate::apps`]).
//!
//! Windows calls back when the foreground window changes; nothing polls
//! (R-PERF-3). EasyKey's own windows, the taskbar and the task switcher
//! are not apps: reaching for the tray icon must not lose the app the
//! person is working in.

use crate::apps::FrontApp;
use std::cell::RefCell;
use std::time::Duration;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
    EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

/// The window that hosts a Store app; the app is a child of another process.
const STORE_FRAME: &str = "ApplicationFrameWindow";

/// Parts of the Windows shell that come to the front for a moment.
const NOT_APPS: [&str; 9] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
    "ForegroundStaging",
    "#32768",
];

/// The windows of Explorer that a person works in: folders and dialogs such
/// as Run. Its others are the desktop, the taskbar and what they open.
const EXPLORER_APPS: [&str; 3] = ["CabinetWClass", "ExploreWClass", "#32770"];

type Handler = Box<dyn Fn(FrontApp)>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
    /// The app the handler heard of last: process and path.
    static TOLD: RefCell<Option<(u32, String)>> = const { RefCell::new(None) };
    static LOOK_AGAIN: slint::Timer = slint::Timer::default();
}

/// How long windows may take to change places.
const SETTLE: Duration = Duration::from_millis(300);

/// Stops the callbacks when dropped.
pub struct FocusWatch(HWINEVENTHOOK);

impl Drop for FocusWatch {
    fn drop(&mut self) {
        unsafe { UnhookWinEvent(self.0) };
        HANDLER.with(|slot| slot.borrow_mut().take());
    }
}

/// Call `handler` on this thread, which must run a message loop, with the
/// app in front now and with every later one.
pub fn watch(handler: impl Fn(FrontApp) + 'static) -> FocusWatch {
    HANDLER.with(|slot| *slot.borrow_mut() = Some(Box::new(handler)));
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if hook.is_null() {
        tracing::warn!("the app in front cannot be followed");
    }
    tell(unsafe { GetForegroundWindow() }, Look::First);
    FocusWatch(hook)
}

unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let _ = std::panic::catch_unwind(|| {
        // The event may come late, for a window that is no longer in front,
        // or early, and no other one follows. So ask what is in front, now
        // and once more when things have settled.
        tell(unsafe { GetForegroundWindow() }, Look::First);
        LOOK_AGAIN.with(|timer| {
            timer.start(slint::TimerMode::SingleShot, SETTLE, || {
                tell(unsafe { GetForegroundWindow() }, Look::Again);
            });
        });
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    First,
    /// Tells only what is new.
    Again,
}

static WINDOW_PROCESS: AtomicU32 = AtomicU32::new(0);
/// The Settings child is an EasyKey window, not the person's active app.
pub fn set_window_process(pid: u32) {
    WINDOW_PROCESS.store(pid, Ordering::Relaxed);
}

fn tell(window: HWND, look: Look) {
    let class = class_name(window);
    if class.is_empty() || NOT_APPS.contains(&class.as_str()) {
        return;
    }
    let mut pid = process_of(window);
    if class == STORE_FRAME {
        match store_app(window, pid) {
            Some(app) => pid = app,
            // A Store app that is starting joins its frame a moment later.
            None if look == Look::First => {
                slint::Timer::single_shot(SETTLE, || {
                    let front = unsafe { GetForegroundWindow() };
                    if class_name(front) == STORE_FRAME {
                        tell(front, Look::Again);
                    }
                });
                return;
            }
            None => {}
        }
    }
    if pid == 0 || pid == std::process::id() || pid == WINDOW_PROCESS.load(Ordering::Relaxed) {
        return;
    }
    // A process that keeps its path to itself is still told apart from the
    // others by its window class.
    let path = image_path(pid).unwrap_or_else(|| class.clone());
    if is_desktop(&path, &class) {
        return;
    }
    let news = Some((pid, path.clone()));
    if TOLD.with(|told| told.replace(news.clone()) == news) && look == Look::Again {
        return;
    }
    let title = description(&path).unwrap_or_else(|| stem(&path));
    let app = FrontApp {
        path,
        title,
        pid,
        out_of_reach: out_of_reach(pid),
    };
    HANDLER.with(|slot| {
        if let Ok(slot) = slot.try_borrow() {
            if let Some(handler) = slot.as_ref() {
                handler(app);
            }
        }
    });
}

/// Has `app` the window that the keys go to?
pub fn is_in_front(app: &FrontApp) -> bool {
    let window = unsafe { GetForegroundWindow() };
    let pid = process_of(window);
    let inside = || store_app(window, pid) == Some(app.pid);
    pid == app.pid || class_name(window) == STORE_FRAME && inside()
}

/// Is this window the desktop, the taskbar, the Start menu, its search or a
/// panel of theirs?
fn is_desktop(path: &str, class: &str) -> bool {
    match stem(&path.to_ascii_lowercase()).as_str() {
        "explorer" => !EXPLORER_APPS.contains(&class),
        "startmenuexperiencehost" | "searchhost" | "shellexperiencehost" => true,
        _ => false,
    }
}

fn class_name(window: HWND) -> String {
    if window.is_null() {
        return String::new();
    }
    let mut class = [0u16; 128];
    let len = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..len.max(0) as usize])
}

fn process_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

/// The process of the app inside a Store frame owned by `frame_pid`.
fn store_app(frame: HWND, frame_pid: u32) -> Option<u32> {
    struct Search {
        frame_pid: u32,
        found: u32,
    }
    unsafe extern "system" fn visit(window: HWND, search: LPARAM) -> i32 {
        let search = &mut *(search as *mut Search);
        let pid = process_of(window);
        if pid != 0 && pid != search.frame_pid {
            search.found = pid;
            return 0;
        }
        1
    }
    let mut search = Search {
        frame_pid,
        found: 0,
    };
    unsafe { EnumChildWindows(frame, Some(visit), &mut search as *mut Search as LPARAM) };
    (search.found != 0).then_some(search.found)
}

fn out_of_reach(pid: u32) -> bool {
    use easykey_install::win::user::{is_elevated, process_is_elevated};
    !is_elevated() && process_is_elevated(pid)
}

fn image_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| String::from_utf16_lossy(&path[..len as usize]))
    }
}

fn stem(path: &str) -> String {
    let name = path.rsplit('\\').next().unwrap_or(path);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    name.to_owned()
}

/// "Google Chrome" for chrome.exe, from the file's version information.
fn description(path: &str) -> Option<String> {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let path = wide(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut block = vec![0u8; size as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, block.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let query = |name: &str| {
            let name = wide(name);
            let mut value = std::ptr::null_mut();
            let mut len = 0u32;
            let ok = VerQueryValueW(block.as_ptr().cast(), name.as_ptr(), &mut value, &mut len);
            (ok != 0 && !value.is_null() && len > 0).then_some((value as *const u16, len as usize))
        };
        // The first language the file lists; `len` is in bytes here.
        let (language, len) = query(r"\VarFileInfo\Translation")?;
        if len < 4 {
            return None;
        }
        let (language, codepage) = (language.read_unaligned(), language.add(1).read_unaligned());
        let (text, len) = query(&format!(
            r"\StringFileInfo\{language:04x}{codepage:04x}\FileDescription"
        ))?;
        let text: Vec<u16> = (0..len)
            .map(|i| text.add(i).read_unaligned())
            .take_while(|unit| *unit != 0)
            .collect();
        let text = String::from_utf16_lossy(&text).trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_is_not_an_app_but_folders_are() {
        let explorer = r"C:\Windows\explorer.exe";
        for class in ["Progman", "WorkerW", "Xaml_WindowedPopupClass"] {
            assert!(is_desktop(explorer, class), "{class}");
            assert!(!is_desktop(r"C:\Windows\notepad.exe", class), "{class}");
        }
        assert!(!is_desktop(r"C:\WINDOWS\Explorer.EXE", "CabinetWClass"));
        assert!(!is_desktop(explorer, "#32770"));
        // EasyKey opened from the search of the Start menu.
        let search = r"C:\Windows\SystemApps\Search_1a2b\SearchHost.exe";
        assert!(is_desktop(search, "Windows.UI.Core.CoreWindow"));
    }

    #[test]
    fn windows_programs_have_a_name_to_show() {
        let path = image_path(std::process::id()).expect("own path");
        assert!(path.ends_with(".exe"), "{path}");
        let notepad = r"C:\Windows\System32\notepad.exe";
        assert_eq!(stem(notepad), "notepad");
        assert!(description(notepad).is_some_and(|name| name.contains("otepad")));
        assert_eq!(description(r"C:\no\such.exe"), None);
    }
}
