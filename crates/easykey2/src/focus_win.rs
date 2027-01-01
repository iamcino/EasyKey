//! Which app is in front (Windows edge of [`crate::apps`]).
//!
//! Windows calls back when the foreground window changes; nothing polls
//! (R-PERF-3). EasyKey's own windows, the taskbar and the task switcher
//! are not apps: reaching for the tray icon must not lose the app the
//! person is working in.

use crate::apps::FrontApp;
use std::cell::RefCell;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_TIMEOUT, HWND, LPARAM};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumThreadWindows, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo,
    GetWindowThreadProcessId, IsHungAppWindow, SendMessageTimeoutW, EVENT_SYSTEM_FOREGROUND,
    GUITHREADINFO, SMTO_NORMAL, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_NULL,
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

/// What Windows shows in place of a window that hangs. It belongs to another
/// process.
const GHOST: &str = "Ghost";

type Handler = Box<dyn Fn(FrontApp)>;
type MovedHandler = Box<dyn Fn(/* settled */ bool)>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
    static MOVED: RefCell<Option<MovedHandler>> = const { RefCell::new(None) };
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
        MOVED.with(|slot| slot.borrow_mut().take());
    }
}

/// Call `handler` on this thread, which must run a message loop, with the
/// app in front now and with every later one. `moved` hears of every window
/// that comes to the front, an app or not, before `handler` does: at once,
/// and once more with `true` when things have settled.
pub fn watch(moved: impl Fn(bool) + 'static, handler: impl Fn(FrontApp) + 'static) -> FocusWatch {
    HANDLER.with(|slot| *slot.borrow_mut() = Some(Box::new(handler)));
    MOVED.with(|slot| *slot.borrow_mut() = Some(Box::new(moved)));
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
        tell_moved(false);
        tell(unsafe { GetForegroundWindow() }, Look::First);
        LOOK_AGAIN.with(|timer| {
            timer.start(slint::TimerMode::SingleShot, SETTLE, || {
                tell_moved(true);
                tell(unsafe { GetForegroundWindow() }, Look::Again);
            });
        });
    });
}

/// Tell `moved` that things have settled, though no window came to the front.
/// From any thread.
pub fn look_again() {
    let _ = slint::invoke_from_event_loop(|| tell_moved(true));
}

fn tell_moved(settled: bool) {
    MOVED.with(|slot| {
        if let Ok(slot) = slot.try_borrow() {
            if let Some(moved) = slot.as_ref() {
                moved(settled);
            }
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    First,
    /// Tells only what is new.
    Again,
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
    if pid == 0 || pid == std::process::id() {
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

/// The processes that have a part in the window in front: a Store app is a
/// child of its frame, a web page one of the app that shows it. `None` where
/// that cannot be told. Asks Windows only, so an app that hangs holds up
/// nobody.
pub fn processes_in_front() -> Option<Vec<u32>> {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> i32 {
        let found = &mut *(found as *mut Vec<u32>);
        let pid = process_of(window);
        if !found.contains(&pid) {
            found.push(pid);
        }
        1
    }
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() || class_name(window) == GHOST {
        return None;
    }
    let mut found = vec![process_of(window)];
    unsafe { EnumChildWindows(window, Some(visit), &mut found as *mut Vec<u32> as LPARAM) };
    if let Some(focus) = focus_of(0) {
        found.push(process_of(focus));
    }
    Some(found)
}

/// The window of thread `tid` (0: the one in front) that has its focus.
fn focus_of(tid: u32) -> Option<HWND> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let known = unsafe { GetGUIThreadInfo(tid, &mut info) } != 0;
    let window = [info.hwndFocus, info.hwndActive]
        .into_iter()
        .find(|window| !window.is_null());
    window.filter(|_| known)
}

/// How long an app may take to answer.
const ANSWER_MS: u32 = 500;

/// Does thread `tid` of process `pid` leave its messages lying? Takes up to
/// [`ANSWER_MS`]. Where it cannot be asked, the answer is no.
pub fn is_hung(pid: u32, tid: u32) -> bool {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> i32 {
        *(found as *mut HWND) = window;
        0
    }
    // Threads may share their focus, and Windows gives the number of one that
    // ended to another.
    let asked = |window: &HWND| {
        let mut owner = 0;
        let thread = unsafe { GetWindowThreadProcessId(*window, &mut owner) };
        (owner, thread) == (pid, tid)
    };
    let any_window = || {
        let mut found: HWND = std::ptr::null_mut();
        unsafe { EnumThreadWindows(tid, Some(visit), &mut found as *mut HWND as LPARAM) };
        Some(found)
    };
    let focus = focus_of(tid).filter(asked);
    let Some(window) = focus.or_else(any_window).filter(asked) else {
        return false;
    };
    let mut answer = 0;
    unsafe {
        IsHungAppWindow(window) != 0
            || SendMessageTimeoutW(window, WM_NULL, 0, 0, SMTO_NORMAL, ANSWER_MS, &mut answer) == 0
                // Not where the window is gone or may not be asked.
                && GetLastError() == ERROR_TIMEOUT
    }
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

    /// With a hidden window of this test.
    #[test]
    fn a_thread_hangs_while_it_leaves_its_messages_lying() {
        use std::sync::mpsc::channel;
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let (ready, tid) = channel();
        let (wake, woken) = channel::<()>();
        let thread = std::thread::spawn(move || unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let none = std::ptr::null_mut();
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                none,
                none,
                none,
                std::ptr::null(),
            );
            assert!(!window.is_null());
            ready.send(GetCurrentThreadId()).unwrap();
            woken.recv().unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, none, 0, 0) > 0 {}
        });
        let (pid, tid) = (std::process::id(), tid.recv().unwrap());
        assert!(is_hung(pid, tid));
        assert!(!is_hung(pid + 1, tid), "a thread of another process");
        wake.send(()).unwrap();
        assert!(!is_hung(pid, tid));
        unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
        thread.join().unwrap();
        assert!(!is_hung(pid, tid), "it is gone");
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
