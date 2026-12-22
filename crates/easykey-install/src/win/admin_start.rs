//! "Run as administrator": a scheduled task that starts the shell with the
//! person's administrator rights, without a UAC prompt each time.
//!
//! The task has no trigger of its own. The shell starts the usual way, by
//! hand or with Windows, sees the setting, runs the task and ends; the
//! task's shell is the one that stays. A task that is missing or refuses
//! only means EasyKey runs without the rights.
//!
//! Only the elevated setup program creates or removes the task. It starts a
//! file under Program Files, which only administrators can change.

use crate::names::*;
use crate::task_xml;
use std::io;
use std::path::Path;
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::{LocalFree, HLOCAL, VARIANT_BOOL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{
    GetTokenInformation, TokenElevationType, TokenElevationTypeDefault, TokenUser,
    TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::TaskScheduler::{
    IExecAction, IRegisteredTask, ITaskFolder, ITaskService, TaskScheduler, TASK_CREATE_OR_UPDATE,
    TASK_LOGON_INTERACTIVE_TOKEN,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Variant::VARIANT;

/// The account of this process, `S-1-5-21-...`.
pub fn current_user() -> io::Result<String> {
    unsafe {
        let mut token = Default::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = super::Handle(token);
        let mut size = 0;
        let _ = GetTokenInformation(token.0, TokenUser, None, 0, &mut size);
        // TOKEN_USER holds a pointer, so the buffer has to be aligned.
        let mut buffer = vec![0usize; (size as usize).div_ceil(std::mem::size_of::<usize>())];
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size,
            &mut size,
        )?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = windows::core::PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let sid = String::from_utf16_lossy(text.as_wide());
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(sid)
    }
}

/// Is this an administrator's account? With UAC the rights are held back
/// until asked for, so the group list alone does not tell.
pub fn can_be_admin() -> bool {
    unsafe {
        let mut token = Default::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let token = super::Handle(token);
        let mut kind = TOKEN_ELEVATION_TYPE::default();
        let mut size = 0;
        GetTokenInformation(
            token.0,
            TokenElevationType,
            Some((&raw mut kind).cast()),
            std::mem::size_of::<TOKEN_ELEVATION_TYPE>() as u32,
            &mut size,
        )
        .is_ok()
            && (kind != TokenElevationTypeDefault || super::user::is_elevated())
    }
}

fn root() -> windows::core::Result<ITaskFolder> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let here = VARIANT::default();
        service.Connect(&here, &here, &here, &here)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

fn task_name(user: &str) -> BSTR {
    BSTR::from(format!("{ADMIN_TASK_PREFIX}{user}"))
}

/// Elevated. `user` is who asked; an administrator who typed a password for
/// someone else would get the task instead of them, so that is refused.
pub fn enable(user: &str, shell: &Path) -> io::Result<()> {
    if current_user()? != user {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    register(user, shell)
}

fn register(user: &str, shell: &Path) -> io::Result<()> {
    let shell = shell.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let empty = VARIANT::default();
    unsafe {
        root()?.RegisterTask(
            &task_name(user),
            &BSTR::from(task_xml(user, shell)),
            TASK_CREATE_OR_UPDATE.0,
            &empty,
            &empty,
            TASK_LOGON_INTERACTIVE_TOKEN,
            &empty,
        )?;
    }
    Ok(())
}

/// Elevated.
pub fn disable(user: &str) -> io::Result<()> {
    unsafe { root()?.DeleteTask(&task_name(user), 0) }.or_else(|error| {
        // ERROR_FILE_NOT_FOUND: it was not there.
        if error.code().0 as u32 == 0x8007_0002 {
            Ok(())
        } else {
            Err(error.into())
        }
    })
}

fn all() -> io::Result<Vec<(String, IRegisteredTask)>> {
    unsafe {
        let tasks = root()?.GetTasks(0)?;
        let mut ours = Vec::new();
        for index in 1..=tasks.Count()? {
            let task = tasks.get_Item(&VARIANT::from(index))?;
            let name = task.Name()?.to_string();
            if let Some(user) = name.strip_prefix(ADMIN_TASK_PREFIX) {
                ours.push((user.to_owned(), task));
            }
        }
        Ok(ours)
    }
}

/// Elevated, after an update: every user's task starts the new version.
pub(super) fn point_to(shell: &Path) {
    for (user, _) in all().unwrap_or_default() {
        let _ = register(&user, shell);
    }
}

/// Elevated, when EasyKey is removed.
pub(super) fn remove_all() {
    for (user, _) in all().unwrap_or_default() {
        let _ = disable(&user);
    }
}

/// Start `shell` through this user's task. False when there is no task, it
/// starts another file, or Windows refuses.
pub fn start(shell: &Path, argument: &str) -> bool {
    let run = || -> io::Result<bool> {
        unsafe {
            let task = root()?.GetTask(&task_name(&current_user()?))?;
            let action = task.Definition()?.Actions()?.get_Item(1)?;
            let mut path = BSTR::new();
            action.cast::<IExecAction>()?.Path(&mut path)?;
            let path = path.to_string();
            if !Path::new(path.trim_matches('"'))
                .as_os_str()
                .eq_ignore_ascii_case(shell)
                || task.Enabled()? != VARIANT_BOOL::from(true)
            {
                return Ok(false);
            }
            task.Run(&VARIANT::from(BSTR::from(argument)))?;
            Ok(true)
        }
    };
    run().unwrap_or(false)
}

/// Start `program` without this process's administrator rights: Explorer,
/// which has none, starts it.
pub fn start_without_rights(program: &Path) -> io::Result<()> {
    let explorer = super::known_folder(&windows::Win32::UI::Shell::FOLDERID_Windows)?;
    std::process::Command::new(explorer.join("explorer.exe"))
        .arg(program)
        .spawn()
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_for_this_user_comes_and_goes() {
        let user = current_user().unwrap();
        assert!(user.starts_with("S-1-"), "{user}");
        if !super::super::user::is_elevated() {
            return;
        }
        let shell = Path::new(r"C:\Windows\System32\whoami.exe");
        assert!(enable("S-1-0-0", shell).is_err(), "someone else's task");
        let had = all().unwrap().iter().any(|(owner, _)| *owner == user);
        if had {
            return;
        }
        enable(&user, shell).unwrap();
        assert!(all().unwrap().iter().any(|(owner, _)| *owner == user));
        assert!(!start(Path::new(r"C:\other.exe"), "--tray"));
        assert!(start(shell, "/user"));
        disable(&user).unwrap();
        disable(&user).unwrap();
        assert!(!start(shell, "/user"));
    }
}
