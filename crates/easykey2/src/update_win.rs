//! Updates and removal in the shell (R-UPD-1 to R-UPD-5).
//!
//! The network and the disk are used on a worker thread, one check at a
//! time. Nothing is installed without a click on "Update", unless the person
//! lets EasyKey install updates by itself: then it waits until nobody uses the
//! PC, and the update task does the rest (`admin_start::update`).

use crate::settings::registry::RegistrySettingsStore;
use crate::settings::Settings;
use crate::update_reason as reason;
use crate::{NewVersion, SettingsWindow, ShellState};
use easykey_install::manifest::{pinned_thumbprints, Manifest};
use easykey_install::names::{QUIET_UPDATE_ARG, UPDATE_DIR};
use easykey_install::package::{check, verify, Check, CheckError, PackageError, Update};
use easykey_install::win::fetch::WinHttp;
use easykey_install::win::signature::Authenticode;
use easykey_install::win::{machine, user};
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::rc::{Rc, Weak};
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Leaves the first seconds after sign-in to other programs.
const AFTER_START: Duration = Duration::from_secs(20);
/// How long nobody has touched the PC before an update installs itself, and
/// how often it looks.
const AWAY: Duration = Duration::from_secs(2 * 60);
const LOOK_AGAIN: Duration = Duration::from_secs(20);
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

pub struct Updater {
    ui: slint::Weak<SettingsWindow>,
    shell: Rc<ShellState<RegistrySettingsStore>>,
    /// Startup and 6-hour checks.
    timers: [Timer; 2],
    /// The check after one that failed, and how many failed in a row.
    again: Timer,
    failures: Cell<usize>,
    busy: Cell<bool>,
    /// "Later" holds until the shell restarts or the person asks.
    postponed: RefCell<Option<String>>,
    /// The package that waits for a click.
    offered: RefCell<Option<(Manifest, PathBuf)>>,
    /// The package that waits until nobody uses the PC.
    waiting: RefCell<Option<(Manifest, PathBuf)>>,
    away: Timer,
    /// This version did not install by itself: from here it is offered.
    refused: RefCell<Option<String>>,
}

thread_local! {
    /// Worker threads post back through this: `Rc` cannot cross threads.
    static UPDATER: RefCell<Weak<Updater>> = const { RefCell::new(Weak::new()) };
}

impl Updater {
    pub fn start(ui: &SettingsWindow, shell: Rc<ShellState<RegistrySettingsStore>>) -> Rc<Self> {
        let updater = Rc::new(Updater {
            ui: ui.as_weak(),
            shell,
            timers: Default::default(),
            again: Timer::default(),
            failures: Cell::new(0),
            busy: Cell::new(false),
            postponed: RefCell::default(),
            offered: RefCell::default(),
            waiting: RefCell::default(),
            away: Timer::default(),
            refused: RefCell::default(),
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
        ui.on_update_now({
            let updater = Rc::downgrade(&updater);
            move || {
                if let Some(updater) = updater.upgrade() {
                    updater.accepted();
                }
            }
        });
        ui.on_update_later({
            let updater = Rc::downgrade(&updater);
            move || {
                if let Some(updater) = updater.upgrade() {
                    updater.offered.take();
                    // Also one that could not be installed.
                    let shown = updater.ui.upgrade().map(|ui| ui.get_new_version().version);
                    updater.postponed.replace(shown.map(Into::into));
                    updater.show(NewVersion::default());
                }
            }
        });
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

    /// Not at once, and not for ever: the 6-hour check goes on anyway.
    fn failed(&self) {
        self.failures.set(self.failures.get() + 1);
        let Some(wait) = reason::again_after(self.failures.get()) else {
            return;
        };
        self.again.start(TimerMode::SingleShot, wait, || {
            on_updater(|updater| {
                if updater.shell.settings.borrow().auto_update {
                    updater.check(false);
                }
            });
        });
    }

    fn english(&self) -> bool {
        self.shell.settings.borrow().in_english()
    }

    fn status(&self, vi: &str, en: &str) {
        if let Some(ui) = self.ui.upgrade() {
            ui.set_update_status(if self.english() { en } else { vi }.into());
            ui.set_update_busy(self.busy.get());
            ui.invoke_update_changed();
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
            on_updater(move |updater| updater.checked(result, asked));
        });
    }

    fn checked(&self, result: Result<Check, CheckError>, asked: bool) {
        self.busy.set(false);
        let time = local_time();
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                log(format!("check failed: {error:?}"));
                let why = reason::of_check(&error, self.english());
                self.status(
                    &format!("Chưa kiểm tra được lúc {time}. {why}"),
                    &format!("Could not check at {time}. {why}"),
                );
                self.failed();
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
        if !matches!(result.update, Update::Failed(..)) {
            self.failures.set(0);
            self.again.stop();
        }
        match result.update {
            Update::None => {
                self.offered.take();
                self.show(NewVersion::default());
                self.status(
                    &format!("Đang dùng bản mới nhất · kiểm tra lúc {time}"),
                    &format!("Up to date · checked at {time}"),
                );
            }
            Update::Ready(manifest, path) => {
                let version = manifest.version.to_string();
                log(format!("{version} is downloaded and verified"));
                if !asked && self.installs_itself(&version) {
                    self.status(
                        &format!("Có bản {version} · sẽ tự cài khi bạn không dùng máy"),
                        &format!("Version {version} installs when you are not using the PC"),
                    );
                    self.wait(manifest, path);
                    return;
                }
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
                log(format!("{version} was not downloaded: {error:?}"));
                let why = reason::of_package(&error, self.english());
                self.status(
                    &format!("Chưa tải được bản {version} lúc {time}. {why}"),
                    &format!("Version {version} was not downloaded at {time}. {why}"),
                );
                let put_off = self.postponed.borrow().as_ref() == Some(&version);
                if reason::needs_the_person(&error) && !put_off {
                    self.report(&version, why);
                }
                self.failed();
            }
        }
    }

    fn installs_itself(&self, version: &str) -> bool {
        self.shell.settings.borrow().install_updates
            && is_installed()
            && self.postponed.borrow().as_deref() != Some(version)
            && self.refused.borrow().as_deref() != Some(version)
    }

    fn wait(&self, manifest: Manifest, path: PathBuf) {
        self.offered.take();
        self.show(NewVersion::default());
        self.waiting.replace(Some((manifest, path)));
        self.away.start(TimerMode::Repeated, LOOK_AGAIN, || {
            on_updater(Updater::look_whether_away)
        });
    }

    fn look_whether_away(&self) {
        // Settings may be open on the screen of someone who only reads.
        let open = crate::system_win::remote_window_open()
            || self.ui.upgrade().is_some_and(|ui| ui.window().is_visible());
        if self.busy.get() || open || untouched_for() < AWAY || crate::notice_win::full_screen() {
            return;
        }
        self.away.stop();
        let Some((manifest, path)) = self.waiting.take() else {
            return;
        };
        // Switched off, or clicked, in the meantime.
        if !self.installs_itself(&manifest.version.to_string()) {
            return self.offer(manifest, path);
        }
        let Some(setup) = crate::system_win::setup_program() else {
            return self.offer(manifest, path);
        };
        self.busy.set(true);
        std::thread::spawn(move || {
            // It ends this shell and starts the new one.
            let result = Command::new(setup).arg(QUIET_UPDATE_ARG).status();
            log(format!(
                "{} did not install by itself: {result:?}",
                manifest.version
            ));
            let code = result.ok().and_then(|status| status.code());
            on_updater(move |updater| {
                updater.busy.set(false);
                let version = manifest.version.to_string();
                let why = reason::of_installer(code, updater.english());
                updater.status(
                    &format!("Chưa tự cài được bản {version}. {why}"),
                    &format!("Version {version} did not install by itself. {why}"),
                );
                updater.refused.replace(Some(version));
                updater.offer(manifest, path);
            });
        });
    }

    fn resume_typing(&self) {
        match user::resume_typing() {
            Ok(()) => crate::hook_win::set_pass_through_shared(false),
            Err(error) => tracing::error!(%error, "kill switch was not cleared"),
        }
    }

    /// What waits for the person, in the window, the panel and the tray icon.
    fn show(&self, news: NewVersion) {
        if let Some(ui) = self.ui.upgrade() {
            ui.set_new_version(news);
            ui.invoke_update_changed();
        }
    }

    fn offer(&self, manifest: Manifest, path: PathBuf) {
        self.away.stop();
        self.waiting.take();
        let english = self.english();
        let notes = if english {
            &manifest.notes.en
        } else {
            &manifest.notes.vi
        };
        self.show(NewVersion {
            version: manifest.version.to_string().into(),
            size: size_text(manifest.size, english).into(),
            notes: crate::shared_string_model(
                notes
                    .iter()
                    .take(3)
                    .map(|note| note.chars().take(90).collect()),
            ),
            problem: Default::default(),
        });
        self.offered.replace(Some((manifest, path)));
    }

    /// The click on "Update", or on "Try again" after a failure.
    fn accepted(&self) {
        let offered = self.offered.take();
        self.show(NewVersion::default());
        match offered {
            Some((manifest, path)) => self.install(manifest, path),
            None => self.check(true),
        }
    }

    fn report(&self, version: &str, problem: &str) {
        self.offered.take();
        self.show(NewVersion {
            version: version.into(),
            problem: problem.into(),
            ..Default::default()
        });
    }

    /// The installer asks for permission, replaces this shell and starts
    /// the new one.
    fn install(&self, manifest: Manifest, path: PathBuf) {
        // Held until the installer ends: nobody can swap the file between
        // this last verification and its start.
        let guard = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path);
        let version = manifest.version.to_string();
        let genuine = match &guard {
            Ok(_) => verify(&Authenticode, &manifest, &path),
            Err(error) => Err(PackageError::Blocked(error.kind().into())),
        };
        if let Err(error) = genuine {
            log(format!("{version} was not started: {error:?}"));
            drop(guard);
            let _ = std::fs::remove_file(&path);
            self.report(&version, reason::of_package(&error, self.english()));
            return;
        }
        let mut command = Command::new(&path);
        command.arg("--update");
        command.arg(if self.english() {
            "--english"
        } else {
            "--vietnamese"
        });
        match command.spawn() {
            Ok(mut installer) => {
                std::thread::spawn(move || {
                    let ended = installer.wait();
                    log(format!(
                        "the installer of {} ended: {ended:?}",
                        manifest.version
                    ));
                    drop(guard);
                    // Still here, so it was not installed: say no when
                    // Windows asks, for one.
                    on_updater(move |updater| updater.offer(manifest, path));
                });
            }
            Err(error) => {
                log(format!("the installer of {version} did not start: {error}"));
                let error = PackageError::Blocked(error);
                self.report(&version, reason::of_package(&error, self.english()));
            }
        }
    }
}

fn log(line: String) {
    user::log_update("shell", line);
}

fn on_updater(act: impl FnOnce(&Updater) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(updater) = UPDATER.with(|slot| slot.borrow().upgrade()) {
            act(&updater);
        }
    });
}

fn package_dir() -> std::io::Result<PathBuf> {
    Ok(user::user_data_dir()?.join(UPDATE_DIR))
}

/// Since the last key or movement of the mouse.
pub(crate) fn untouched_for() -> Duration {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: Windows fills the structure, whose size it is told.
    unsafe {
        if GetLastInputInfo(&mut last) == 0 {
            return Duration::ZERO;
        }
        Duration::from_millis(GetTickCount().wrapping_sub(last.dwTime).into())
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
