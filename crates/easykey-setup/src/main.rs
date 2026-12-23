//! EasyKey 2.0 installer.
//!
//! ```text
//! EasyKey-Setup-<version>.exe [--silent] [--no-start]
//! easykey2-setup.exe --uninstall [--silent] [--delete-user-data]
//! ```
//!
//! The process the person starts does the per-user steps. It starts itself
//! again behind one UAC prompt for the per-machine steps. Exit codes: 0
//! done, 1223 cancelled at the prompt, 2 wrong use, otherwise a
//! [`Failure`](easykey_install::win::machine::Failure).

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("the installer runs on Windows only");
}

#[cfg(windows)]
fn main() {
    std::process::exit(app::run() as i32);
}

#[cfg(windows)]
mod app {
    use easykey_install::names::{ADMIN_START_ARG, NORMAL_START_ARG};
    use easykey_install::win::instance::quit_shell;
    use easykey_install::win::machine::{self, Failure, Package};
    #[allow(unused_imports)] // Without a package there is nothing to unpack.
    use easykey_install::win::packed::Packed;
    use easykey_install::win::{admin_start, user};
    use easykey_setup::{Lang, SetupWindow, Step, Theme};
    use slint::ComponentHandle;
    use std::cell::Cell;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::rc::Rc;
    use std::time::Duration;
    use windows::Win32::System::LibraryLoader::{
        SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };

    include!(concat!(env!("OUT_DIR"), "/package.rs"));

    const WRONG_USE: u32 = 2;
    const CANCELLED: u32 = 1223;
    const MACHINE_INSTALL: &str = "--machine-install";
    const MACHINE_UNINSTALL: &str = "--machine-uninstall";

    #[derive(Clone, Copy, Default)]
    struct Options {
        silent: bool,
        uninstall: bool,
        update: bool,
        no_start: bool,
        delete_user_data: bool,
        stop_legacy: bool,
        english: bool,
    }

    pub fn run() -> u32 {
        // Before anything else loads: this may run from Downloads.
        let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
        let mut arguments = std::env::args_os().skip(1);
        let mut options = Options::default();
        while let Some(argument) = arguments.next() {
            match argument.to_str() {
                Some(MACHINE_INSTALL) => return code(machine_install()),
                Some(MACHINE_UNINSTALL) => return code(machine::uninstall()),
                Some(switch @ (ADMIN_START_ARG | NORMAL_START_ARG)) => {
                    let who = arguments.next().and_then(|who| who.into_string().ok());
                    let (Some(who), Some(shell)) = (who, machine::installed_shell()) else {
                        return WRONG_USE;
                    };
                    let result = if switch == ADMIN_START_ARG {
                        admin_start::enable(&who, &shell)
                    } else {
                        admin_start::disable(&who)
                    };
                    return result.is_err().into();
                }
                Some("--verify-registration") => {
                    let Some(tip) = arguments.next() else {
                        return WRONG_USE;
                    };
                    return machine::verify_registration(Path::new(&tip))
                        .is_err()
                        .into();
                }
                Some("--silent") => options.silent = true,
                Some("--uninstall") => options.uninstall = true,
                Some("--update") => options.update = true,
                Some("--no-start") => options.no_start = true,
                Some("--delete-user-data") => options.delete_user_data = true,
                Some("--english") => options.english = true,
                _ => return WRONG_USE,
            }
        }
        if !options.uninstall && PACKAGE.is_none() {
            return WRONG_USE;
        }
        if options.silent {
            return code_of(perform(options));
        }
        show(options).unwrap_or_else(|_| code_of(perform(options)))
    }

    fn code(result: Result<(), Failure>) -> u32 {
        result.map_or_else(|failure| failure as u32, |()| 0)
    }

    fn code_of(result: Result<(), u32>) -> u32 {
        result.err().unwrap_or(0)
    }

    fn setup_path() -> Result<PathBuf, u32> {
        std::env::current_exe().map_err(|_| Failure::Files as u32)
    }

    fn machine_install() -> Result<(), Failure> {
        let package = PACKAGE.ok_or(Failure::Files)?;
        let setup = std::env::current_exe().map_err(|_| Failure::Files)?;
        machine::install(&package, &setup)
    }

    /// One UAC prompt, or none when already elevated.
    fn elevated(argument: &str) -> Result<(), u32> {
        if user::is_elevated() {
            let result = if argument == MACHINE_INSTALL {
                machine_install()
            } else {
                machine::uninstall()
            };
            return result.map_err(|failure| failure as u32);
        }
        match user::run_elevated(&setup_path()?, argument) {
            Ok(0) => Ok(()),
            Ok(code) => Err(code),
            Err(error) if error.raw_os_error() == Some(CANCELLED as i32) => Err(CANCELLED),
            Err(_) => Err(Failure::Files as u32),
        }
    }

    fn perform(options: Options) -> Result<(), u32> {
        if options.uninstall {
            remove(options)
        } else {
            install(options)
        }
    }

    fn install(options: Options) -> Result<(), u32> {
        if machine::is_wrong_processor() {
            return Err(Failure::WrongProcessor as u32);
        }
        elevated(MACHINE_INSTALL)?;
        // From here EasyKey is installed. A per-user step that fails does
        // not undo that: the shell repeats them when it starts.
        let _ = user::set_keyboard(true);
        if options.stop_legacy {
            let _ = user::stop_legacy_autostart();
        }
        quit_shell(Duration::from_secs(5));
        let shell = machine::installed_shell().ok_or(Failure::UninstallEntry as u32)?;
        if !options.update {
            // An update keeps the person's choice; the shell moves the
            // entry to the new folder.
            let _ = user::set_autostart(Some(&shell));
        }
        if !options.no_start {
            let mut command = Command::new(shell);
            if options.silent || options.update {
                command.arg(easykey_install::names::SHELL_TRAY_ARG);
            }
            let _ = command.spawn();
        }
        Ok(())
    }

    fn remove(options: Options) -> Result<(), u32> {
        // The profile has to exist for Windows to drop it from the user's
        // list, so this goes first and comes back if the person says no.
        let _ = user::set_keyboard(false);
        if let Err(code) = elevated(MACHINE_UNINSTALL) {
            if machine::registered_tip().is_some() {
                let _ = user::set_keyboard(true);
            }
            return Err(code);
        }
        quit_shell(Duration::from_secs(5));
        let _ = user::set_autostart(None);
        if options.delete_user_data {
            user::delete_user_data().map_err(|_| Failure::Files as u32)?;
        }
        Ok(())
    }

    fn explain(code: u32, english: bool, removal: bool) -> &'static str {
        let (vi, en) = match (code, Failure::from_code(code)) {
            (CANCELLED, _) if removal => (
                "Bạn chưa cho phép ở hộp thoại của Windows, nên chưa có gì bị gỡ.",
                "Permission was not given in the Windows prompt, so nothing was removed.",
            ),
            (CANCELLED, _) => (
                "Bạn chưa cho phép ở hộp thoại của Windows, nên chưa có gì được cài.",
                "Permission was not given in the Windows prompt, so nothing was installed.",
            ),
            (_, Some(Failure::Registration)) => (
                "Windows không nhận bộ gõ mới. EasyKey đã gỡ các tệp vừa chép và máy trở lại như cũ.",
                "Windows did not accept the new keyboard. The copied files were removed and the PC is as it was.",
            ),
            (_, Some(Failure::UninstallEntry)) => (
                "Bộ gõ đã cài, nhưng chưa thêm được vào danh sách ứng dụng của Windows. Hãy thử lại.",
                "The keyboard is installed, but Windows did not add it to the list of apps. Try again.",
            ),
            (_, Some(Failure::Unregistration)) => (
                "Windows vẫn giữ một phần đăng ký của bộ gõ. Hãy khởi động lại máy rồi thử lại.",
                "Windows still holds part of the keyboard's registration. Restart the PC and try again.",
            ),
            (_, Some(Failure::WrongProcessor)) => (
                "Máy này dùng chip ARM. Hãy tải bản EasyKey có chữ arm64 trong tên tệp.",
                "This PC has an ARM processor. Download the EasyKey file with arm64 in its name.",
            ),
            _ if removal => (
                "Có tệp chưa xoá được. Hãy đóng các ứng dụng đang mở rồi thử lại.",
                "Some files could not be deleted. Close open apps and try again.",
            ),
            _ => (
                "Chưa ghi được tệp vào thư mục cài đặt. Hãy kiểm tra ổ đĩa còn trống hoặc phần mềm diệt virus rồi thử lại.",
                "Files could not be written to the install folder. Check free disk space or antivirus software, then try again.",
            ),
        };
        if english {
            en
        } else {
            vi
        }
    }

    fn show(options: Options) -> Result<u32, slint::PlatformError> {
        cino_ui::windows::select_backend();
        let ui = SetupWindow::new()?;
        ui.global::<Lang>().set_english(options.english);
        let theme = ui.global::<Theme>();
        theme.set_dark(cino_ui::windows::windows_prefers_dark());
        theme.set_text_scale(cino_ui::windows::text_scale_factor());
        ui.set_version(PACKAGE.map_or("", |package| package.version).into());
        ui.set_removal(options.uninstall);
        ui.set_legacy_autostart(user::legacy_starts_with_windows());
        ui.set_step(if options.uninstall {
            Step::ConfirmRemoval
        } else {
            Step::Ready
        });
        let _frame = bind_frame(&ui);

        // What the process reports when the window closes: closing without
        // doing anything is a cancel.
        let result = Rc::new(Cell::new(CANCELLED));
        let start: Rc<dyn Fn()> = Rc::new({
            let ui = ui.as_weak();
            move || {
                let Some(window) = ui.upgrade() else { return };
                let options = Options {
                    stop_legacy: window.get_legacy_autostart() && window.get_stop_legacy(),
                    delete_user_data: window.get_delete_data(),
                    ..options
                };
                window.set_step(if options.uninstall {
                    Step::Removing
                } else {
                    Step::Installing
                });
                let ui = ui.clone();
                std::thread::spawn(move || {
                    let outcome = perform(options);
                    let _ = ui.upgrade_in_event_loop(move |ui| finish(&ui, options, outcome));
                });
            }
        });
        ui.on_install({
            let start = start.clone();
            move || start()
        });
        ui.on_remove({
            let start = start.clone();
            move || start()
        });
        ui.on_finished({
            let result = result.clone();
            move |code| result.set(code as u32)
        });
        ui.on_drag_window({
            let ui = ui.as_weak();
            move || {
                if let Some(ui) = ui.upgrade() {
                    cino_ui::window::drag(ui.window());
                }
            }
        });
        ui.on_close_window(|| {
            let _ = slint::quit_event_loop();
        });
        ui.show()?;
        if options.update {
            // The person already pressed Update in EasyKey.
            start();
        }
        slint::run_event_loop()?;
        Ok(result.get())
    }

    fn finish(ui: &SetupWindow, options: Options, outcome: Result<(), u32>) {
        ui.invoke_finished(code_of(outcome) as i32);
        match outcome {
            Ok(()) if options.update => {
                let _ = slint::quit_event_loop();
            }
            Ok(()) if options.uninstall => ui.set_step(Step::Removed),
            Ok(()) => ui.set_step(Step::Installed),
            Err(code) => {
                ui.set_failure(explain(code, options.english, options.uninstall).into());
                ui.set_step(Step::Failed);
            }
        }
    }

    fn bind_frame(ui: &SetupWindow) -> slint::Timer {
        let config = cino_ui::windows::FrameConfig {
            radius: ui.global::<Theme>().get_r_window() as i32,
            corners: cino_ui::windows::CornerMode::Auto,
            minimize: false,
            maximize: false,
            resizable: false,
            ..Default::default()
        };
        cino_ui::windows::bind_frame(ui, config, |ui, config, state| {
            ui.set_frame(easykey_setup::WindowFrame {
                native: state.native,
                active: state.active,
                maximized: state.maximized,
                resizable: config.resizable,
                minimize: config.minimize,
                maximize: config.maximize,
                radius: config.radius as f32,
                caption_height: config.caption_height as f32,
                button_width: config.button_width as f32,
                button_height: config.button_height as f32,
                hover_hit: state.hover_hit,
                pressed_hit: state.pressed_hit,
                smooth: state.smooth,
            });
        })
    }
}
