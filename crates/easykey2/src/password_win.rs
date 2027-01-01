//! UI Automation worker behind [`crate::password::PasswordGate`].
//!
//! One thread, asleep until a focus event or a request from the hook
//! arrives. It reads only the focused element's `IsPassword`, control
//! type, class, framework and process id: never its name, value or text, and it logs
//! none of them.

#![cfg(windows)]

use crate::password::{is_computer_busy, judge, Asked, Kind, Reply};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Once;
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{GetCurrentThreadId, GetSystemTimes};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, SetWinEventHook,
    UIA_EditControlTypeId, UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_TreeControlTypeId,
    UIA_TreeItemControlTypeId, HWINEVENTHOOK, UIA_CONTROLTYPE_ID,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW, EVENT_OBJECT_FOCUS, MSG,
    PM_NOREMOVE, PM_REMOVE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP,
};

const WM_PROBE: u32 = WM_APP + 1;
/// Upper bound for one UI Automation call into another process.
const CALL_TIMEOUT_MS: u32 = 150;
/// The hook sees Tab and clicks before the app does; let focus move.
const FOCUS_SETTLE: Duration = Duration::from_millis(15);
const RETRY_DELAY: Duration = Duration::from_millis(60);
const SAME_FIELD_DELAY: Duration = Duration::from_millis(15);
/// The app did not answer within [`CALL_TIMEOUT_MS`].
const UIA_E_TIMEOUT: u32 = 0x8013_1505;

/// An answer that takes longer comes from a busy app, and one that was busy
/// stays so for a while.
const SLOW_CALL: Duration = Duration::from_millis(50);
/// So does one that tells of a move this long after the key.
const SLOW_MOVE_MS: u64 = 100;
/// The time to look at before the computer counts as busy.
const BUSY_SAMPLE: Duration = Duration::from_millis(100);
const SLOW_FOR: Duration = Duration::from_secs(5);

/// When an app last told of a focus move.
static MOVED_AT: AtomicU64 = AtomicU64::new(0);
static WORKER_THREAD: AtomicU32 = AtomicU32::new(0);
static STARTED: Once = Once::new();

pub fn start() {
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("easykey2-password".into())
            .spawn(run);
    });
}

/// Wake the worker. Safe inside the hook callback: it only posts.
pub fn request() {
    post_probe();
}

fn post_probe() {
    let thread = WORKER_THREAD.load(Ordering::SeqCst);
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_PROBE, WPARAM(0), LPARAM(0));
        }
    }
}

unsafe extern "system" fn on_focus_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    time: u32,
) {
    // `time` is the low half of the same clock.
    let now = crate::hook_win::now_ms();
    let age = (now as u32).wrapping_sub(time);
    let moved_at = now.saturating_sub(age.into());
    MOVED_AT.store(moved_at, Ordering::SeqCst);
    crate::hook_win::focus_told(moved_at, hwnd.0);
    post_probe();
}

fn run() {
    // SAFETY: plain Win32/COM calls on this thread, which owns every
    // interface it creates; the event hook lives as long as the thread.
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let automation: IUIAutomation =
            match CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) {
                Ok(automation) => automation,
                Err(error) => {
                    tracing::warn!(%error, "UI Automation unavailable; native password check only");
                    return;
                }
            };
        if let Ok(tuned) = automation.cast::<IUIAutomation2>() {
            let _ = tuned.SetConnectionTimeout(CALL_TIMEOUT_MS);
            let _ = tuned.SetTransactionTimeout(CALL_TIMEOUT_MS);
        }
        // Create the message queue before anyone can post to it.
        let mut message = MSG::default();
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        WORKER_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        let _hook = SetWinEventHook(
            EVENT_OBJECT_FOCUS,
            EVENT_OBJECT_FOCUS,
            None,
            Some(on_focus_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        let mut memory = Memory::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message != WM_PROBE {
                DispatchMessageW(&message);
                continue;
            }
            std::thread::sleep(FOCUS_SETTLE);
            // Several events for one focus move need one probe.
            while PeekMessageW(&mut message, None, WM_PROBE, WM_PROBE, PM_REMOVE).as_bool() {}
            probe(&automation, &mut memory);
        }
    }
}

/// What the worker remembers between two questions.
#[derive(Default)]
struct Memory {
    known_apps: HashSet<i32>,
    /// The field that had the focus, or `None` when the app did not say in
    /// time, or named the whole page: then any answer may be about that one.
    last: Option<IUIAutomationElement>,
    /// When an app last took long to answer, or the computer was busy.
    slow_at: Option<Instant>,
}

fn probe(automation: &IUIAutomation, memory: &mut Memory) {
    let Some(question) = crate::hook_win::password_question() else {
        return;
    };
    let started = crate::hook_win::now_ms();
    let since = question.waiting_since.unwrap_or(started);
    let (probing, times) = (Instant::now(), processor_times());
    // The field it names, since when, and the last move it told of by then.
    let mut steady: Option<(IUIAutomationElement, u64, u64)> = None;
    for attempt in 0.. {
        let call = Instant::now();
        // What it told by now. A later move may be one of after the answer.
        let told = MOVED_AT.load(Ordering::SeqCst);
        let found = focused_element(automation);
        let_events_in();
        if call.elapsed() > SLOW_CALL {
            memory.slow_at = Some(Instant::now());
        }
        let (reply, field) = match found {
            Ok(field) => {
                let same = |last| is_same(automation, last, &field.element);
                let reply = Reply::Field {
                    is_password: field.is_password,
                    is_edit: field.is_edit,
                    // After Enter the field from before is mostly the right
                    // one. If the focus moves later, the app tells of it.
                    maybe_old: if question.in_doubt {
                        MOVED_AT.load(Ordering::SeqCst) != told
                    } else {
                        told < since || memory.last.as_ref().is_none_or(same)
                    },
                    first_contact: !memory.known_apps.contains(&field.app),
                };
                (reply, Some(field))
            }
            Err(error) if error.code().0 as u32 == UIA_E_TIMEOUT => (Reply::Busy, None),
            Err(_) => (Reply::Failed, None),
        };
        // Moved again: the next message asks about that.
        if crate::hook_win::password_question().map(|q| q.generation) != Some(question.generation) {
            // What it said after telling of a move counts all the same.
            memory.last = field
                .filter(|field| field.is_edit && told >= since)
                .map(|field| field.element);
            return;
        }
        let (idle, all) = processor_times();
        // Every app takes all it can get for a moment.
        let measured = call.duration_since(probing) >= BUSY_SAMPLE;
        if measured && is_computer_busy(idle.saturating_sub(times.0), all.saturating_sub(times.1)) {
            memory.slow_at = Some(Instant::now());
        }
        let now = crate::hook_win::now_ms();
        steady = field.as_ref().map(|field| match steady.take() {
            Some(before) if before.2 == told && is_same(automation, &before.0, &field.element) => {
                before
            }
            _ => (field.element.clone(), now, told),
        });
        let asked = Asked {
            attempt,
            steady_ms: steady.as_ref().map_or(0, |field| now - field.1),
            for_ms: now.saturating_sub(since),
            waiting: question.waiting_since.is_some(),
            known: question.known,
            tab: question.tab,
            slow: memory.slow_at.is_some_and(|at| at.elapsed() < SLOW_FOR)
                || told.saturating_sub(since) > SLOW_MOVE_MS,
        };
        if let Some(answer) = judge(reply, asked) {
            // Which field it is stays out of this.
            if asked.waiting {
                tracing::info!(
                    ?answer,
                    ms = asked.for_ms,
                    asked = attempt + 1,
                    steady = asked.steady_ms,
                    tab = asked.tab,
                    slow = asked.slow,
                    known = asked.known,
                    ?reply,
                    "is it a password field"
                );
            }
            let kind = field.as_ref().map_or(Kind::Text, |field| field.kind);
            if let Some(field) = &field {
                memory.known_apps.insert(field.app);
            }
            memory.last = field
                .filter(|field| field.is_edit)
                .map(|field| field.element);
            crate::hook_win::password_answer(question.generation, question.window, answer, kind);
            return;
        }
        std::thread::sleep(match reply {
            Reply::Field {
                maybe_old: true, ..
            } => SAME_FIELD_DELAY,
            _ => RETRY_DELAY,
        });
        let_events_in();
    }
}

/// Windows hands over the focus events here; their questions stay in the
/// queue.
fn let_events_in() {
    // SAFETY: the message queue of this thread.
    unsafe {
        let mut message = MSG::default();
        let _ = PeekMessageW(&mut message, None, WM_PROBE, WM_PROBE, PM_NOREMOVE);
    }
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

struct Focused {
    element: IUIAutomationElement,
    is_password: bool,
    is_edit: bool,
    kind: Kind,
    app: i32,
}

unsafe fn kind_of(element: &IUIAutomationElement, control: UIA_CONTROLTYPE_ID) -> Kind {
    let is_list = [
        UIA_ListItemControlTypeId,
        UIA_ListControlTypeId,
        UIA_TreeItemControlTypeId,
        UIA_TreeControlTypeId,
    ]
    .contains(&control);
    // Web apps draw text fields out of anything, so only the lists of Windows.
    if is_list
        && element
            .CurrentFrameworkId()
            .is_ok_and(|by| by == "Win32" || by == "DirectUI")
    {
        return Kind::List;
    }
    match element.CurrentClassName() {
        // The address bar of Chrome, Edge and the browsers made from them.
        Ok(class) if class == "OmniboxViewViews" => Kind::Completes,
        _ => Kind::Text,
    }
}

fn focused_element(automation: &IUIAutomation) -> windows::core::Result<Focused> {
    // SAFETY: calls on interfaces owned by this thread.
    unsafe {
        let element = automation.GetFocusedElement()?;
        let control = element.CurrentControlType().unwrap_or_default();
        Ok(Focused {
            is_password: element.CurrentIsPassword()?.as_bool(),
            is_edit: control == UIA_EditControlTypeId,
            kind: kind_of(&element, control),
            app: element.CurrentProcessId().unwrap_or(0),
            element,
        })
    }
}

fn is_same(
    automation: &IUIAutomation,
    one: &IUIAutomationElement,
    other: &IUIAutomationElement,
) -> bool {
    // SAFETY: calls on interfaces owned by this thread.
    unsafe { automation.CompareElements(one, other) }.is_ok_and(|same| same.as_bool())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    struct Kill(Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Show a WPF window with one focused control, return what the probe
    /// says about it. WPF draws its controls without windows of their
    /// own, like browsers do, so the Win32 check cannot see them.
    fn probe_wpf(control: &str) -> Option<(bool, bool)> {
        let script = format!(
            "Add-Type -AssemblyName PresentationFramework;\
             $w = New-Object System.Windows.Window;\
             $w.WindowStartupLocation = 'Manual'; $w.Left = 0; $w.Top = 0;\
             $w.Topmost = $true; $w.Width = 300; $w.Height = 120;\
             $c = New-Object System.Windows.Controls.{control};\
             $w.Content = $c;\
             $w.Add_ContentRendered({{ $w.Activate(); $c.Focus() }});\
             $w.ShowDialog()"
        );
        let child = Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .spawn()
            .unwrap();
        let app = child.id() as i32;
        let _kill = Kill(child);
        let automation: IUIAutomation = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap()
        };
        let start = Instant::now();
        let mut in_front = 0;
        for look in 1.. {
            if start.elapsed() > Duration::from_secs(45) {
                break;
            }
            if let Ok(field) = focused_element(&automation) {
                if field.app == app && field.is_edit {
                    return Some((field.is_password, field.is_edit));
                }
                in_front = field.app;
            }
            // Windows may refuse to bring it to the front, or another window
            // comes after it. A click gets there, as it does for a person.
            if look % 15 == 0 {
                click_into(app);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        println!("process {in_front} kept the focus, not {app}");
        None
    }

    /// Click the middle of the test window, if it is there.
    fn click_into(app: i32) {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            mouse_event, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowThreadProcessId, SetCursorPos, WindowFromPoint,
        };
        // Below the title bar of a window of 300 x 120 in the corner.
        let point = POINT { x: 150, y: 75 };
        // SAFETY: plain calls with values and one local.
        unsafe {
            let mut owner = 0;
            GetWindowThreadProcessId(WindowFromPoint(point), &mut owner);
            if owner == app as u32 {
                SetCursorPos(point.x, point.y);
                mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
            }
        }
    }

    /// Needs an interactive desktop: CI runs it by name.
    #[test]
    #[ignore = "opens windows; run on an interactive Windows desktop"]
    fn live_probe_tells_a_password_box_from_a_text_box() {
        assert_eq!(probe_wpf("PasswordBox"), Some((true, true)));
        assert_eq!(probe_wpf("TextBox"), Some((false, true)));
    }
}
