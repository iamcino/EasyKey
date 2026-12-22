//! The "Run as administrator" switch.

use crate::settings::registry::RegistrySettingsStore;
use crate::settings::UiLanguage;
use crate::update_win::is_installed;
use crate::{apply_settings_to_window, SettingsWindow, ShellState};
use easykey_install::names::{ADMIN_START_ARG, NORMAL_START_ARG, SETUP_EXE, SHELL_BY_TASK_ARG};
use easykey_install::win::{admin_start, user};
use slint::ComponentHandle;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Mutex;

type Shell = ShellState<RegistrySettingsStore>;

/// What to start when this shell has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    WithRights,
    WithoutRights,
}

static NEXT: Mutex<Option<Next>> = Mutex::new(None);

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
    };
    if !started {
        let _ = std::process::Command::new(shell).spawn();
    }
}

fn setup_program() -> Option<PathBuf> {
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
            let refusal = if !is_installed() || setup_program().is_none() {
                Some(("Cần cài EasyKey trước", "Install EasyKey first"))
            } else if wanted && !admin_start::can_be_admin() {
                Some((
                    "Tài khoản này không có quyền Admin",
                    "This account has no administrator rights",
                ))
            } else {
                None
            };
            if let Some((vi, en)) = refusal {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                tell(if english { en } else { vi });
                return;
            }
            // The UAC prompt waits for the person; the window must not.
            let weak = weak.clone();
            std::thread::spawn(move || {
                let done = ask_windows(wanted);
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
            if let Ok(mut next) = NEXT.lock() {
                *next = Some(if wanted {
                    Next::WithRights
                } else {
                    Next::WithoutRights
                });
            }
            let _ = slint::quit_event_loop();
        }
    });
}

fn ask_windows(wanted: bool) -> std::io::Result<()> {
    let setup = setup_program().ok_or(std::io::ErrorKind::NotFound)?;
    let switch = if wanted {
        ADMIN_START_ARG
    } else {
        NORMAL_START_ARG
    };
    let arguments = format!("{switch} {}", admin_start::current_user()?);
    match user::run_elevated(&setup, &arguments)? {
        0 => Ok(()),
        code => Err(std::io::Error::other(format!("exit code {code}"))),
    }
}
