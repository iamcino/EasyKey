//! One shell per session, and asking it to show itself or quit.

use super::{admin_start, Handle, Wide};
use crate::names::{SHELL_MUTEX, SHELL_QUIT_EVENT, SHELL_SHOW_EVENT};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_ALREADY_EXISTS, HLOCAL, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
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
    let access = Access::new();
    let access = access.as_ref().map(|access| &raw const access.0);
    unsafe {
        let mutex = match CreateMutexW(access, false, Wide::new(SHELL_MUTEX).ptr()) {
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
        let show = CreateEventW(access, false, false, Wide::new(SHELL_SHOW_EVENT).ptr());
        let quit = CreateEventW(access, false, false, Wide::new(SHELL_QUIT_EVENT).ptr());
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

/// Who may use the objects below: this user and Windows, also from a
/// process without administrator rights. Without this, a shell that runs as
/// administrator could not be found, shown or stopped by one that does not.
struct Access(SECURITY_ATTRIBUTES);

impl Access {
    fn new() -> Option<Self> {
        let user = admin_start::current_user().ok()?;
        let rules = format!("D:(A;;GA;;;{user})(A;;GA;;;SY)S:(ML;;NW;;;ME)");
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                Wide::new(rules).ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .ok()?;
        Some(Self(SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        }))
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        unsafe { LocalFree(Some(HLOCAL(self.0.lpSecurityDescriptor))) };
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
