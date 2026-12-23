//! UI Automation worker behind [`crate::password::PasswordGate`].
//!
//! One thread, asleep until a focus event or a request from the hook
//! arrives. It reads only the focused element's `IsPassword`, control
//! type and process id: never its name, value or text, and it logs
//! none of them.

#![cfg(windows)]

use crate::password::{judge, Reply};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Once;
use std::time::Duration;
use windows::core::Interface;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, SetWinEventHook,
    UIA_EditControlTypeId, HWINEVENTHOOK,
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
    _hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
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
        let mut known_apps = HashSet::new();
        let mut last = None;
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message != WM_PROBE {
                DispatchMessageW(&message);
                continue;
            }
            std::thread::sleep(FOCUS_SETTLE);
            // Several events for one focus move need one probe.
            while PeekMessageW(&mut message, None, WM_PROBE, WM_PROBE, PM_REMOVE).as_bool() {}
            probe(&automation, &mut known_apps, &mut last);
        }
    }
}

/// `last` is the field that had the focus, or `None` when the app did not
/// say in time: then any answer may be about that one.
fn probe(
    automation: &IUIAutomation,
    known_apps: &mut HashSet<i32>,
    last: &mut Option<IUIAutomationElement>,
) {
    let Some(question) = crate::hook_win::password_question() else {
        return;
    };
    let started = crate::hook_win::now_ms();
    for attempt in 0.. {
        let (reply, field) = match focused_element(automation) {
            Ok(field) => {
                let reply = Reply::Field {
                    is_password: field.is_password,
                    is_edit: field.is_edit,
                    same_as_before: last
                        .as_ref()
                        .is_none_or(|last| is_same(automation, last, &field.element)),
                    first_contact: !known_apps.contains(&field.app),
                };
                (reply, Some(field))
            }
            Err(error) if error.code().0 as u32 == UIA_E_TIMEOUT => (Reply::Busy, None),
            Err(_) => (Reply::Failed, None),
        };
        // Moved again: the next message asks about that.
        if crate::hook_win::password_question().map(|q| q.generation) != Some(question.generation) {
            *last = None;
            return;
        }
        let since = question.waiting_since.unwrap_or(started);
        let asked_for = crate::hook_win::now_ms().saturating_sub(since);
        let waiting = question.waiting_since.is_some();
        if let Some(answer) = judge(reply, attempt, waiting, asked_for, question.known) {
            if let Some(field) = &field {
                known_apps.insert(field.app);
            }
            *last = field.map(|field| field.element);
            crate::hook_win::password_answer(question.generation, question.window, answer);
            return;
        }
        std::thread::sleep(match reply {
            Reply::Field {
                same_as_before: true,
                ..
            } => SAME_FIELD_DELAY,
            _ => RETRY_DELAY,
        });
    }
}

struct Focused {
    element: IUIAutomationElement,
    is_password: bool,
    is_edit: bool,
    app: i32,
}

fn focused_element(automation: &IUIAutomation) -> windows::core::Result<Focused> {
    // SAFETY: calls on interfaces owned by this thread.
    unsafe {
        let element = automation.GetFocusedElement()?;
        Ok(Focused {
            is_password: element.CurrentIsPassword()?.as_bool(),
            is_edit: element
                .CurrentControlType()
                .is_ok_and(|kind| kind == UIA_EditControlTypeId),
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
    use std::time::Instant;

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
        while start.elapsed() < Duration::from_secs(45) {
            if let Ok(field) = focused_element(&automation) {
                if field.app == app && field.is_edit {
                    return Some((field.is_password, field.is_edit));
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        None
    }

    /// Needs an interactive desktop: CI runs it by name.
    #[test]
    #[ignore = "opens windows; run on an interactive Windows desktop"]
    fn live_probe_tells_a_password_box_from_a_text_box() {
        assert_eq!(probe_wpf("PasswordBox"), Some((true, true)));
        assert_eq!(probe_wpf("TextBox"), Some((false, true)));
    }
}
