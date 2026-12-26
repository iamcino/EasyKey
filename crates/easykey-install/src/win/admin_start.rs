//! "Run as administrator": a scheduled task that starts the shell with the
//! person's administrator rights, without a UAC prompt each time.
//!
//! The task has no trigger of its own. The shell starts the usual way, by
//! hand or with Windows, sees the setting, runs the task and ends; the
//! task's shell is the one that stays. A task that is missing or refuses
//! only means EasyKey runs without the rights.
//!
//! Installing updates by itself works the same way: a second task starts the
//! installed setup program, which gets the update on its own and takes
//! nothing from who started it.
//!
//! Only the elevated setup program creates or removes a task. Each starts a
//! file under Program Files, which only administrators can change.

use super::machine::{installed_shell, Failure};
use super::user::log_update;
use crate::names::*;
use crate::task_xml;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    /// The shell, as administrator.
    Shell,
    /// The setup program, to install the newest version.
    Update,
}

impl Task {
    fn name(self, user: &str) -> BSTR {
        BSTR::from(format!("{}{user}", self.prefix()))
    }

    fn prefix(self) -> &'static str {
        match self {
            Task::Shell => ADMIN_TASK_PREFIX,
            Task::Update => UPDATE_TASK_PREFIX,
        }
    }

    /// What it starts in the folder of `shell`, and the arguments.
    fn action(self, shell: &Path) -> (PathBuf, String) {
        match self {
            Task::Shell => (shell.to_owned(), format!("{SHELL_BY_TASK_ARG} $(Arg0)")),
            Task::Update => (
                shell.with_file_name(SETUP_EXE),
                UPDATE_BY_TASK_ARG.to_owned(),
            ),
        }
    }
}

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

/// Elevated. `user` is who asked; an administrator who typed a password for
/// someone else would get the task instead of them, so that is refused.
pub fn enable(task: Task, user: &str, shell: &Path) -> io::Result<()> {
    if current_user()? != user {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    register(task, user, shell)
}

fn register(task: Task, user: &str, shell: &Path) -> io::Result<()> {
    let (program, arguments) = task.action(shell);
    let program = program.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let empty = VARIANT::default();
    unsafe {
        root()?.RegisterTask(
            &task.name(user),
            &BSTR::from(task_xml(user, program, &arguments)),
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
pub fn disable(task: Task, user: &str) -> io::Result<()> {
    unsafe { root()?.DeleteTask(&task.name(user), 0) }.or_else(|error| {
        // ERROR_FILE_NOT_FOUND: it was not there.
        if error.code().0 as u32 == 0x8007_0002 {
            Ok(())
        } else {
            Err(error.into())
        }
    })
}

fn all() -> io::Result<Vec<(Task, String)>> {
    unsafe {
        let tasks = root()?.GetTasks(0)?;
        let mut ours = Vec::new();
        for index in 1..=tasks.Count()? {
            let name = tasks.get_Item(&VARIANT::from(index))?.Name()?.to_string();
            for task in [Task::Shell, Task::Update] {
                if let Some(user) = name.strip_prefix(task.prefix()) {
                    ours.push((task, user.to_owned()));
                }
            }
        }
        Ok(ours)
    }
}

/// Elevated, after an update: every user's task starts the new version.
pub(super) fn point_to(shell: &Path) {
    for (task, user) in all().unwrap_or_default() {
        let _ = register(task, &user, shell);
    }
}

/// Elevated, when EasyKey is removed.
pub(super) fn remove_all() {
    for (task, user) in all().unwrap_or_default() {
        let _ = disable(task, &user);
    }
}

/// This user's task, if it is there and starts what belongs to `shell`.
fn ready(task: Task, shell: &Path) -> io::Result<IRegisteredTask> {
    unsafe {
        let found = root()?.GetTask(&task.name(&current_user()?))?;
        let action = found.Definition()?.Actions()?.get_Item(1)?;
        let mut path = BSTR::new();
        action.cast::<IExecAction>()?.Path(&mut path)?;
        let path = path.to_string();
        let right = Path::new(path.trim_matches('"'))
            .as_os_str()
            .eq_ignore_ascii_case(task.action(shell).0);
        if right && found.Enabled()? == VARIANT_BOOL::from(true) {
            Ok(found)
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    }
}

pub fn is_ready(task: Task, shell: &Path) -> bool {
    ready(task, shell).is_ok()
}

/// Start `shell` through this user's task. False when there is no task, it
/// starts another file, or Windows refuses.
pub fn start(shell: &Path, argument: &str) -> bool {
    let run = || -> io::Result<()> {
        let task = ready(Task::Shell, shell)?;
        unsafe { task.Run(&VARIANT::from(BSTR::from(argument)))? };
        Ok(())
    };
    run().is_ok()
}

/// Runs the update task and waits for it. It is done when `shell` is no longer
/// the installed one: that is the last thing an installation writes. That it
/// registers this task again on the way does not end the run.
pub fn update(shell: &Path, limit: Duration) -> Result<(), Failure> {
    let failed = |error: io::Error| {
        log_update("setup", format!("the update task did not run: {error}"));
        Failure::Files
    };
    let task = ready(Task::Update, shell).map_err(failed)?;
    let running = unsafe { task.Run(&VARIANT::default()) }.map_err(|error| failed(error.into()))?;
    let end = Instant::now() + limit;
    // The task has ended when Windows no longer knows this run of it.
    while Instant::now() < end && unsafe { running.Refresh() }.is_ok() {
        std::thread::sleep(Duration::from_millis(500));
    }
    if installed_shell().is_some_and(|now| now != shell) {
        return Ok(());
    }
    let code = unsafe { task.LastTaskResult() }.unwrap_or_default() as u32;
    log_update("setup", format!("the update task ended with {code:#x}"));
    Err(Failure::from_code(code).unwrap_or(Failure::Files))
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
        assert!(
            enable(Task::Shell, "S-1-0-0", shell).is_err(),
            "someone else's task"
        );
        let had = all().unwrap().contains(&(Task::Shell, user.clone()));
        if had {
            return;
        }
        enable(Task::Shell, &user, shell).unwrap();
        assert!(all().unwrap().contains(&(Task::Shell, user.clone())));
        assert!(!start(Path::new(r"C:\other.exe"), "--tray"));
        assert!(start(shell, "/user"));
        disable(Task::Shell, &user).unwrap();
        disable(Task::Shell, &user).unwrap();
        assert!(!start(shell, "/user"));

        assert!(!is_ready(Task::Update, shell));
        enable(Task::Update, &user, shell).unwrap();
        assert!(is_ready(Task::Update, shell));
        assert!(!is_ready(Task::Shell, shell), "each has its own");
        disable(Task::Update, &user).unwrap();
        assert!(!is_ready(Task::Update, shell));
    }
}
