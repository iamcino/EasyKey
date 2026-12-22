//! One shell per session, and asking it to show itself or quit.

use super::{Handle, Wide};
use crate::names::{SHELL_MUTEX, SHELL_QUIT_EVENT, SHELL_SHOW_EVENT};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, SetEvent, WaitForMultipleObjects,
    EVENT_MODIFY_STATE, INFINITE, SYNCHRONIZATION_SYNCHRONIZE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Show,
    Quit,
}

pub struct Instance {
    _mutex: Handle,
}

/// `None` when a shell already runs here; that one is asked to show itself.
/// Without the kernel objects the shell still starts, as a keyboard that
/// does not start is worse than two tray icons.
pub fn claim(on_signal: impl Fn(Signal) + Send + 'static) -> Option<Instance> {
    unsafe {
        let mutex = match CreateMutexW(None, false, Wide::new(SHELL_MUTEX).ptr()) {
            Ok(mutex) => {
                let taken = GetLastError() == ERROR_ALREADY_EXISTS;
                let mutex = Handle(mutex);
                if taken {
                    signal(SHELL_SHOW_EVENT);
                    return None;
                }
                mutex
            }
            Err(_) => {
                return Some(Instance {
                    _mutex: Handle(Default::default()),
                })
            }
        };
        let show = CreateEventW(None, false, false, Wide::new(SHELL_SHOW_EVENT).ptr());
        let quit = CreateEventW(None, false, false, Wide::new(SHELL_QUIT_EVENT).ptr());
        if let (Ok(show), Ok(quit)) = (show, quit) {
            let events = [Handle(show), Handle(quit)];
            std::thread::spawn(move || {
                let events = events;
                let raw = [events[0].0, events[1].0];
                loop {
                    let fired = WaitForMultipleObjects(&raw, false, INFINITE);
                    match fired.0.wrapping_sub(WAIT_OBJECT_0.0) {
                        0 => on_signal(Signal::Show),
                        1 => on_signal(Signal::Quit),
                        _ => return,
                    }
                }
            });
        }
        Some(Instance { _mutex: mutex })
    }
}

fn signal(event: &str) {
    unsafe {
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, Wide::new(event).ptr()) {
            let event = Handle(event);
            let _ = SetEvent(event.0);
        }
    }
}

pub fn shell_running() -> bool {
    unsafe {
        OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE,
            false,
            Wide::new(SHELL_MUTEX).ptr(),
        )
    }
    .map(|mutex| drop(Handle(mutex)))
    .is_ok()
}

/// Asks the shell in this session to quit and waits for it. True when no
/// shell is left.
pub fn quit_shell(timeout: Duration) -> bool {
    signal(SHELL_QUIT_EVENT);
    let end = Instant::now() + timeout;
    while shell_running() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}
