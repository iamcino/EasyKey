//! One shell per session, and asking it to show itself or quit.

use super::machine::install_root;
use super::user::log_update;
use super::{admin_start, Handle, Wide};
use crate::names::{is_version_folder, SHELL_EXE, SHELL_MUTEX, SHELL_QUIT_EVENT, SHELL_SHOW_EVENT};
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::PWSTR;
use windows::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_ALREADY_EXISTS, HLOCAL, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, OpenProcess, QueryFullProcessImageNameW,
    SetEvent, TerminateProcess, WaitForMultipleObjects, EVENT_MODIFY_STATE, INFINITE,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    SYNCHRONIZATION_SYNCHRONIZE,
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

/// Asks the shell in this session to quit. One that has not ended after
/// `timeout` hangs, and is ended. True when no shell is left.
pub fn quit_shell(timeout: Duration) -> bool {
    signal(SHELL_QUIT_EVENT);
    if wait_until(timeout, || !shell_running()) {
        return true;
    }
    for shell in installed_shells().unwrap_or_default() {
        let ended = unsafe { TerminateProcess(shell.0, 1) };
        log_update("setup", format!("a shell that hangs was ended: {ended:?}"));
    }
    wait_until(timeout, || !shell_running())
}

/// Starts `command`, a shell, and waits until it is there.
pub fn start_shell(command: &mut Command, timeout: Duration) -> bool {
    match command.spawn() {
        Ok(_) => wait_until(timeout, shell_running),
        Err(error) => {
            log_update("setup", format!("the shell did not start: {error}"));
            false
        }
    }
}

fn wait_until(timeout: Duration, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + timeout;
    while !done() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// The shells of this session that run from a folder of ours. EasyKey Legacy
/// can have the same file name, and never the same place.
fn installed_shells() -> io::Result<Vec<Handle>> {
    let root = install_root()?;
    let session = |process| unsafe {
        let mut session = 0;
        ProcessIdToSessionId(process, &mut session).map(|()| session)
    };
    let own_session = session(std::process::id())?;
    let mut shells = Vec::new();
    unsafe {
        let list = Handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?);
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = Process32FirstW(list.0, &mut entry);
        while found.is_ok() {
            let id = entry.th32ProcessID;
            let rights = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;
            if session(id).is_ok_and(|session| session == own_session) {
                if let Ok(process) = OpenProcess(rights, false, id) {
                    let process = Handle(process);
                    if image(&process).is_some_and(|image| is_installed_shell(&image, &root)) {
                        shells.push(process);
                    }
                }
            }
            found = Process32NextW(list.0, &mut entry);
        }
    }
    Ok(shells)
}

fn image(process: &Handle) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    Some(OsString::from_wide(&path[..length as usize]).into())
}

/// `<root>\<version>\EasyKey.exe`.
fn is_installed_shell(image: &Path, root: &Path) -> bool {
    let named = |path: &Path, name: &str| {
        path.file_name()
            .is_some_and(|file| file.eq_ignore_ascii_case(name))
    };
    let Some(folder) = image.parent() else {
        return false;
    };
    named(image, SHELL_EXE)
        && folder
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(is_version_folder)
        && folder
            .parent()
            .is_some_and(|parent| parent.as_os_str().eq_ignore_ascii_case(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_shell_in_a_version_folder_may_be_ended() {
        let root = Path::new(r"C:\Program Files\EasyKey");
        for (image, ours) in [
            (r"C:\Program Files\EasyKey\2.1.2\EasyKey.exe", true),
            (r"c:\program files\easykey\2.1.2\easykey.exe", true),
            (r"C:\Program Files\EasyKey\EasyKey.exe", false),
            (r"C:\Program Files\EasyKey\2.1.2\EasyKey-Setup.exe", false),
            (r"D:\EasyKey\2.1.2\EasyKey.exe", false),
        ] {
            assert_eq!(is_installed_shell(Path::new(image), root), ours, "{image}");
        }
    }
}
