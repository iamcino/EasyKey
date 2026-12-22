//! Updates and removal in the shell (R-UPD-1 to R-UPD-5).
//!
//! The network and the disk are used on a worker thread, one check at a
//! time. Nothing is installed without a click on "Update".

use crate::settings::registry::RegistrySettingsStore;
use crate::settings::{Settings, UiLanguage};
use crate::{
    apply_theme_to_component, apply_windows_motion_preference, bind_frame_for, SettingsWindow,
    ShellState, UpdateErrorWindow, UpdateNoticeWindow,
};
use easykey_install::manifest::{pinned_thumbprints, Manifest, RELEASES_PAGE};
use easykey_install::names::SETUP_EXE;
use easykey_install::package::{check, is_genuine, Check, CheckError, PackageError, Update};
use easykey_install::win::fetch::WinHttp;
use easykey_install::win::signature::Authenticode;
use easykey_install::win::{machine, user};
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::{Rc, Weak};
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Leaves the first seconds after sign-in to other programs.
const AFTER_START: Duration = Duration::from_secs(20);
const FILE_SHARE_READ: u32 = 1;

const RUNNING: &str = env!("CARGO_PKG_VERSION");

/// Is this the copy the installer put in place, and not a build folder?
pub fn is_installed() -> bool {
    let (Some(installed), Ok(running)) = (machine::installed_shell(), std::env::current_exe())
    else {
        return false;
    };
    installed
        .as_os_str()
        .eq_ignore_ascii_case(running.as_os_str())
}

/// Every version has its own folder, so this also moves the entry after an
/// update.
pub fn sync_autostart(settings: &Settings) {
    let shell = std::env::current_exe().ok();
    let wanted = shell.as_deref().filter(|_| settings.start_with_windows);
    if let Err(error) = user::set_autostart(wanted) {
        tracing::warn!(%error, "start with Windows was not changed");
    }
}

struct Held<W> {
    window: W,
    _frame: Timer,
}

pub struct Updater {
    ui: slint::Weak<SettingsWindow>,
    shell: Rc<ShellState<RegistrySettingsStore>>,
    this: Weak<Updater>,
    /// Startup and 6-hour checks.
    timers: [Timer; 2],
    busy: Cell<bool>,
    /// "Later" holds until the shell restarts or the person asks.
    postponed: RefCell<Option<String>>,
    notice: RefCell<Option<Held<UpdateNoticeWindow>>>,
    error: RefCell<Option<Held<UpdateErrorWindow>>>,
}

thread_local! {
    /// Worker threads post back through this: `Rc` cannot cross threads.
    static UPDATER: RefCell<Weak<Updater>> = const { RefCell::new(Weak::new()) };
}

impl Updater {
    pub fn start(ui: &SettingsWindow, shell: Rc<ShellState<RegistrySettingsStore>>) -> Rc<Self> {
        let updater = Rc::new_cyclic(|this| Updater {
            ui: ui.as_weak(),
            shell,
            this: this.clone(),
            timers: Default::default(),
            busy: Cell::new(false),
            postponed: RefCell::default(),
            notice: RefCell::default(),
            error: RefCell::default(),
        });
        UPDATER.with(|slot| *slot.borrow_mut() = Rc::downgrade(&updater));

        // Typing stopped for this version stays stopped until a manifest
        // says otherwise. Stopped for another version, it resumes.
        match user::typing_stopped_for() {
            Some(version) if version == RUNNING => crate::hook_win::set_pass_through_shared(true),
            Some(_) => updater.resume_typing(),
            None => {}
        }

        ui.on_check_updates({
            let updater = Rc::downgrade(&updater);
            move || {
                if let Some(updater) = updater.upgrade() {
                    updater.check(true);
                }
            }
        });
        ui.on_remove_app(remove_app);
        for (timer, mode, delay) in [
            (&updater.timers[0], TimerMode::SingleShot, AFTER_START),
            (&updater.timers[1], TimerMode::Repeated, EVERY),
        ] {
            let updater = Rc::downgrade(&updater);
            timer.start(mode, delay, move || {
                if let Some(updater) = updater.upgrade() {
                    if updater.shell.settings.borrow().auto_update {
                        updater.check(false);
                    }
                }
            });
        }
        updater
    }

    fn english(&self) -> bool {
        self.shell.settings.borrow().ui_language == UiLanguage::English
    }

    fn status(&self, vi: &str, en: &str) {
        if let Some(ui) = self.ui.upgrade() {
            ui.set_update_status(if self.english() { en } else { vi }.into());
            ui.set_update_busy(self.busy.get());
        }
    }

    fn check(&self, asked: bool) {
        if self.busy.replace(true) {
            return;
        }
        if asked {
            self.postponed.take();
        }
        self.status("Đang kiểm tra…", "Checking…");
        let running = RUNNING.parse().expect("the crate version is semver");
        std::thread::spawn(move || {
            let result = package_dir().map_err(CheckError::Network).and_then(|dir| {
                check(
                    &WinHttp,
                    &Authenticode,
                    &pinned_thumbprints(),
                    &running,
                    &dir,
                )
            });
            on_updater(move |updater| updater.checked(result));
        });
    }

    fn checked(&self, result: Result<Check, CheckError>) {
        self.busy.set(false);
        let time = local_time();
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                tracing::warn!(?error, "update check failed");
                self.status(
                    &format!("Chưa kiểm tra được lúc {time}. Hãy thử lại sau."),
                    &format!("Could not check at {time}. Try again later."),
                );
                return;
            }
        };
        if result.running_is_bad {
            if let Err(error) = user::stop_typing(RUNNING) {
                tracing::error!(%error, "kill switch was not stored");
            }
            crate::hook_win::set_pass_through_shared(true);
        } else if user::typing_stopped_for().is_some() {
            self.resume_typing();
        }
        match result.update {
            Update::None => self.status(
                &format!("Đang dùng bản mới nhất · kiểm tra lúc {time}"),
                &format!("Up to date · checked at {time}"),
            ),
            Update::Ready(manifest, path) => {
                let version = manifest.version.to_string();
                self.status(
                    &format!("Có bản {version} · kiểm tra lúc {time}"),
                    &format!("Version {version} is available · checked at {time}"),
                );
                if self.postponed.borrow().as_ref() != Some(&version) {
                    self.offer(manifest, path);
                }
            }
            Update::Failed(manifest, error) => {
                let version = manifest.version.to_string();
                tracing::warn!(?error, version, "update package was not accepted");
                self.status(
                    &format!("Chưa tải được bản {version} lúc {time}"),
                    &format!("Version {version} was not downloaded at {time}"),
                );
                // The dialog is about a file that is not genuine (R-UPD-3).
                // A lost connection only needs the status line.
                if matches!(error, PackageError::NotGenuine) {
                    self.report(&version);
                }
            }
        }
    }

    fn resume_typing(&self) {
        match user::resume_typing() {
            Ok(()) => crate::hook_win::set_pass_through_shared(false),
            Err(error) => tracing::error!(%error, "kill switch was not cleared"),
        }
    }

    fn offer(&self, manifest: Manifest, path: PathBuf) {
        if let Some(held) = self.notice.borrow().as_ref() {
            cino_ui::window::bring_to_front(held.window.window());
            return;
        }
        let Ok(window) = UpdateNoticeWindow::new() else {
            return;
        };
        let english = self.english();
        apply_theme_to_component(&window, &self.shell.settings.borrow());
        apply_windows_motion_preference(&window);
        let version = manifest.version.to_string();
        let notes = if english {
            &manifest.notes.en
        } else {
            &manifest.notes.vi
        };
        window.set_new_version(version.as_str().into());
        window.set_current_version(RUNNING.into());
        window.set_size_text(size_text(manifest.size, english).into());
        window.set_notes(crate::shared_string_model(
            notes
                .iter()
                .take(3)
                .map(|note| note.chars().take(90).collect()),
        ));

        window.on_drag_window({
            let window = window.as_weak();
            move || {
                if let Some(window) = window.upgrade() {
                    cino_ui::window::drag(window.window());
                }
            }
        });
        window.on_release_notes(open_releases);
        let this = self.this.clone();
        window.on_later(move || {
            if let Some(updater) = this.upgrade() {
                updater.postponed.replace(Some(version.clone()));
            }
        });
        let this = self.this.clone();
        window.on_close_window(move || close_later(&this));
        let this = self.this.clone();
        window.on_update_now(move || {
            if let Some(updater) = this.upgrade() {
                updater.install(&manifest, &path);
                close_later(&this);
            }
        });
        if window.show().is_ok() {
            let frame = bind_frame_for(&window, false, false, |window, frame| {
                window.set_frame(frame);
            });
            self.notice.replace(Some(Held {
                window,
                _frame: frame,
            }));
        }
    }

    fn report(&self, version: &str) {
        if self.error.borrow().is_some() {
            return;
        }
        let Ok(window) = UpdateErrorWindow::new() else {
            return;
        };
        apply_theme_to_component(&window, &self.shell.settings.borrow());
        apply_windows_motion_preference(&window);
        window.set_new_version(version.into());
        window.set_current_version(RUNNING.into());
        window.on_drag_window({
            let window = window.as_weak();
            move || {
                if let Some(window) = window.upgrade() {
                    cino_ui::window::drag(window.window());
                }
            }
        });
        window.on_open_releases(open_releases);
        let this = self.this.clone();
        window.on_close_window(move || close_later(&this));
        let this = self.this.clone();
        window.on_retry_download(move || {
            if let Some(updater) = this.upgrade() {
                updater.check(true);
                close_later(&this);
            }
        });
        if window.show().is_ok() {
            let frame = bind_frame_for(&window, false, false, |window, frame| {
                window.set_frame(frame);
            });
            self.error.replace(Some(Held {
                window,
                _frame: frame,
            }));
        }
    }

    /// The installer asks for permission, replaces this shell and starts
    /// the new one.
    fn install(&self, manifest: &Manifest, path: &Path) {
        // Held until the installer ends: nobody can swap the file between
        // this last verification and its start.
        let guard = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path);
        let version = manifest.version.to_string();
        if guard.is_err() || !is_genuine(&Authenticode, manifest, path) {
            drop(guard);
            let _ = std::fs::remove_file(path);
            self.report(&version);
            return;
        }
        let mut command = Command::new(path);
        command.arg("--update");
        if self.english() {
            command.arg("--english");
        }
        match command.spawn() {
            Ok(mut installer) => {
                std::thread::spawn(move || {
                    let _ = installer.wait();
                    drop(guard);
                });
            }
            Err(error) => {
                tracing::error!(%error, "installer did not start");
                self.report(&version);
            }
        }
    }
}

fn on_updater(act: impl FnOnce(&Updater) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(updater) = UPDATER.with(|slot| slot.borrow().upgrade()) {
            act(&updater);
        }
    });
}

/// Hides both dialogs now and frees them after the callback that asked.
fn close_later(updater: &Weak<Updater>) {
    let Some(updater) = updater.upgrade() else {
        return;
    };
    let notice = updater.notice.take();
    let error = updater.error.take();
    if let Some(held) = &notice {
        let _ = held.window.hide();
    }
    if let Some(held) = &error {
        let _ = held.window.hide();
    }
    Timer::single_shot(Duration::from_millis(1), move || drop((notice, error)));
}

fn package_dir() -> std::io::Result<PathBuf> {
    Ok(user::user_data_dir()?.join("update"))
}

fn open_releases() {
    let _ = Command::new("explorer.exe").arg(RELEASES_PAGE).spawn();
}

/// The uninstaller asks once more, with the choice to delete data.
fn remove_app() {
    let setup = std::env::current_exe()
        .ok()
        .and_then(|shell| Some(shell.parent()?.join(SETUP_EXE)))
        .filter(|setup| setup.exists());
    let Some(setup) = setup else {
        tracing::warn!("remove requested, but this copy was not installed");
        return;
    };
    if let Err(error) = Command::new(setup).arg("--uninstall").spawn() {
        tracing::error!(%error, "uninstaller did not start");
    }
}

fn local_time() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut now = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut now) };
    format!("{:02}:{:02}", now.wHour, now.wMinute)
}

fn size_text(bytes: u64, english: bool) -> String {
    let text = format!("{:.1} MB", bytes as f64 / 1_000_000.0);
    if english {
        text
    } else {
        text.replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_follows_the_language() {
        assert_eq!(size_text(8_400_000, false), "8,4 MB");
        assert_eq!(size_text(8_400_000, true), "8.4 MB");
    }

    #[test]
    fn the_running_version_is_semver() {
        assert!(RUNNING.parse::<semver::Version>().is_ok());
    }

    #[test]
    fn a_build_folder_copy_is_not_the_installed_one() {
        assert!(!is_installed());
    }
}
