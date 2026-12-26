//! EasyKey 2.0 installer.
//!
//! ```text
//! EasyKey-Setup-<version>.exe [--silent] [--no-start]
//! EasyKey-Setup.exe --uninstall [--silent] [--delete-user-data]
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
    use easykey_install::names::{
        ADMIN_START_ARG, MACHINE_INSTALL_ARG as MACHINE_INSTALL, MATERIALS, NORMAL_START_ARG,
        QUIET_UPDATE_ARG, SEASONS, THEMES, UPDATES_ON_ARG, UPDATE_BY_TASK_ARG,
    };
    #[allow(unused_imports)] // Without a package there is nothing to unpack.
    use easykey_install::packed::{Code, Packed};
    use easykey_install::win::admin_start::{self, Task};
    use easykey_install::win::instance::{self, quit_shell};
    use easykey_install::win::machine::{self, Failure, Package};
    use easykey_install::win::user;
    use easykey_setup::{Lang, Material, SetupState, SetupWindow, Theme};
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
    /// For the old shell to end, and for the new one to be there.
    const QUIT: Duration = Duration::from_secs(5);
    const START: Duration = Duration::from_secs(30);
    const MACHINE_UNINSTALL: &str = "--machine-uninstall";

    #[derive(Clone, Copy, Default)]
    struct Options {
        silent: bool,
        uninstall: bool,
        update: bool,
        no_start: bool,
        delete_user_data: bool,
        stop_legacy: bool,
        /// Its place in the window, if the person chose one: see [`material_name`].
        material: Option<usize>,
        start_with_windows: Option<bool>,
        /// Said by EasyKey on an update; the language of Windows otherwise.
        english: Option<bool>,
    }

    fn material_name(at: usize) -> &'static str {
        THEMES.get(at).copied().unwrap_or(THEMES[0])
    }

    /// The seasons that EasyKey offers now, Christmas before Tết.
    fn seasons_now() -> Vec<&'static str> {
        use cino_ui::{material::Kind, season::on};
        let (year, month, day) = easykey_install::today::today();
        let is_tet = |year, month, day| on(year, month, day) == Some(Kind::Tet);
        let christmas = on(year, month, day) == Some(Kind::Christmas);
        let tet = easykey_install::today::tet_ahead((year, month, day), is_tet);
        [(christmas, SEASONS[0]), (tet, SEASONS[1])]
            .into_iter()
            .filter_map(|(offered, name)| offered.then_some(name))
            .collect()
    }

    pub fn run() -> u32 {
        // Before anything else loads: this may run from Downloads.
        let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
        let mut arguments = std::env::args_os().skip(1);
        let mut options = Options::default();
        while let Some(argument) = arguments.next() {
            match argument.to_str() {
                Some(MACHINE_INSTALL) => {
                    let icon = arguments
                        .next()
                        .and_then(|icon| icon.to_str()?.parse().ok());
                    return code(machine_install(icon));
                }
                Some(MACHINE_UNINSTALL) => return code(machine::uninstall()),
                Some(QUIET_UPDATE_ARG) => {
                    let outcome = quiet_update();
                    log_outcome("update without a window", &outcome);
                    return code_of(outcome);
                }
                Some(UPDATE_BY_TASK_ARG) => {
                    let running = PACKAGE.map_or("", |package| package.version);
                    return code(machine::update(running));
                }
                Some(switch @ (ADMIN_START_ARG | NORMAL_START_ARG | UPDATES_ON_ARG)) => {
                    let who = arguments.next().and_then(|who| who.into_string().ok());
                    let (Some(who), Some(shell)) = (who, machine::installed_shell()) else {
                        return WRONG_USE;
                    };
                    let result = match switch {
                        ADMIN_START_ARG => admin_start::enable(Task::Shell, &who, &shell),
                        UPDATES_ON_ARG => admin_start::enable(Task::Update, &who, &shell),
                        _ => admin_start::disable(Task::Shell, &who),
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
                Some("--english") => options.english = Some(true),
                Some("--vietnamese") => options.english = Some(false),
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

    /// The Start menu shows the icon of the chosen material, by its number.
    fn machine_install(icon: Option<usize>) -> Result<(), Failure> {
        let package = PACKAGE.ok_or(Failure::Files)?;
        let setup = std::env::current_exe().map_err(|_| Failure::Files)?;

        machine::install(&package, &setup, icon.map(|icon| icon as u32))
    }

    /// One UAC prompt, or none when already elevated.
    fn elevated(argument: &str, icon: Option<usize>) -> Result<(), u32> {
        if user::is_elevated() {
            let result = if argument == MACHINE_INSTALL {
                machine_install(icon)
            } else {
                machine::uninstall()
            };
            return result.map_err(|failure| failure as u32);
        }
        let argument = match icon {
            Some(icon) => format!("{argument} {icon}"),
            None => argument.to_owned(),
        };
        match user::run_elevated(&setup_path()?, &argument) {
            Ok(0) => Ok(()),
            Ok(code) => Err(code),
            Err(error) if error.raw_os_error() == Some(CANCELLED as i32) => Err(CANCELLED),
            Err(_) => Err(Failure::Files as u32),
        }
    }

    fn perform(options: Options) -> Result<(), u32> {
        if options.uninstall {
            return remove(options);
        }
        let outcome = install(options);
        log_outcome("installation", &outcome);
        outcome
    }

    fn log_outcome(what: &str, outcome: &Result<(), u32>) {
        user::log_update(
            "setup",
            match outcome {
                Ok(()) => format!("{what} finished"),
                Err(code) => format!("{what} failed: {code} {:?}", Failure::from_code(*code)),
            },
        );
    }

    fn install(options: Options) -> Result<(), u32> {
        if machine::is_wrong_processor() {
            return Err(Failure::WrongProcessor as u32);
        }
        let icon = options.material.map(material_name);
        let icon = icon.and_then(|name| MATERIALS.iter().position(|own| *own == name));
        elevated(MACHINE_INSTALL, icon)?;
        // From here EasyKey is installed. A per-user step that fails does
        // not undo that: the shell repeats them when it starts.
        let _ = user::replace_old_keyboards();
        let _ = user::set_keyboard(true);
        if options.stop_legacy {
            let _ = user::stop_legacy_autostart();
        }
        let ended = quit_shell(QUIT);
        let shell = machine::installed_shell().ok_or(Failure::UninstallEntry as u32)?;
        // The shell puts itself in the autostart list, or not, when it starts.
        let _ = user::leave_choices(&user::Choices {
            material: options.material.map(|at| material_name(at).to_owned()),
            start_with_windows: options.start_with_windows,
        });
        if !options.update && options.start_with_windows != Some(false) {
            // An update keeps the person's choice; the shell moves the
            // entry to the new folder.
            let _ = user::set_autostart(Some(&shell));
        }
        if !ended {
            return Err(Failure::StillRunning as u32);
        }
        if (options.silent || options.update) && !start_shell(options, true, START) {
            return Err(Failure::NotStarted as u32);
        }
        Ok(())
    }

    /// The installed setup program, started by the shell when the person lets
    /// EasyKey update itself. The new shell does the per-user steps.
    fn quiet_update() -> Result<(), u32> {
        let shell = machine::installed_shell().ok_or(Failure::UninstallEntry as u32)?;
        admin_start::update(&shell, Duration::from_secs(20 * 60))
            .map_err(|failure| failure as u32)?;
        if !quit_shell(QUIT) {
            return Err(Failure::StillRunning as u32);
        }
        if !start_shell(Options::default(), true, START) {
            return Err(Failure::NotStarted as u32);
        }
        Ok(())
    }

    /// In the window the last click decides: "Open EasyKey" shows it, closing
    /// the window leaves it in the tray.
    ///
    /// False when it is not there after `wait`.
    fn start_shell(options: Options, in_tray: bool, wait: Duration) -> bool {
        if options.no_start {
            return true;
        }
        let Some(shell) = machine::installed_shell() else {
            return false;
        };
        let mut command = Command::new(shell);
        if in_tray {
            command.arg(easykey_install::names::SHELL_TRAY_ARG);
        }
        instance::start_shell(&mut command, wait)
    }

    fn remove(options: Options) -> Result<(), u32> {
        // The profile has to exist for Windows to drop it from the user's
        // list, so this goes first and comes back if the person says no.
        let _ = user::set_keyboard(false);
        if let Err(code) = elevated(MACHINE_UNINSTALL, None) {
            if machine::registered_tip().is_some() {
                let _ = user::set_keyboard(true);
            }
            return Err(code);
        }
        quit_shell(QUIT);
        let _ = user::set_autostart(None);
        user::delete_keyboard_icons();
        let _ = user::set_on_desktop(None);
        if options.delete_user_data {
            user::delete_user_data().map_err(|_| Failure::Files as u32)?;
        }
        Ok(())
    }

    fn explain(code: u32, english: bool, removal: bool) -> &'static str {
        let (vi, en) = match (code, Failure::from_code(code)) {
            (CANCELLED, _) if removal => (
                "Bạn chưa cho phép nên chưa gỡ gì.",
                "Nothing was removed: Windows was not allowed to.",
            ),
            (CANCELLED, _) => (
                "Bạn chưa cho phép nên chưa cài gì.",
                "Nothing was installed: Windows was not allowed to.",
            ),
            (_, Some(Failure::Registration)) => (
                "Windows không nhận bộ gõ mới. Máy đã trở lại như cũ.",
                "Windows did not accept the new keyboard. The PC is as it was.",
            ),
            (_, Some(Failure::UninstallEntry)) => (
                "Chưa cài xong. Hãy thử lại.",
                "The installation is not complete. Try again.",
            ),
            (_, Some(Failure::Unregistration)) => (
                "Hãy khởi động lại máy rồi thử lại.",
                "Restart the PC and try again.",
            ),
            (_, Some(Failure::WrongProcessor)) => (
                "Máy này cần bản EasyKey arm64.",
                "This PC needs the arm64 version of EasyKey.",
            ),
            (_, Some(Failure::StillRunning)) => (
                "Bản mới đã cài, nhưng bản cũ chưa đóng được. Hãy khởi động lại máy.",
                "The new version is installed, but the old one did not close. Restart the PC.",
            ),
            (_, Some(Failure::NotStarted)) => (
                "Bản mới đã cài nhưng chưa mở được. Hãy mở EasyKey từ menu Start.",
                "The new version is installed but did not open. Open EasyKey from the Start menu.",
            ),
            (_, Some(Failure::Damaged)) => (
                "File cài bị hỏng. Hãy tải lại rồi thử lại.",
                "This installer is damaged. Download it again.",
            ),
            _ if removal => (
                "Hãy đóng các ứng dụng đang mở rồi thử lại.",
                "Close open apps and try again.",
            ),
            _ => (
                "Chưa ghi được tệp. Hãy kiểm tra dung lượng ổ đĩa và phần mềm diệt virus.",
                "Files could not be written. Check disk space and antivirus software.",
            ),
        };
        if english {
            en
        } else {
            vi
        }
    }

    /// The graphics card draws, through Direct3D 12, or the processor where no
    /// card starts. OpenGL never does: a driver was seen to draw nothing with
    /// it and to report no error, and then there is no way to install.
    fn select_backend() {
        use slint::winit_030::winit::platform::windows::{
            CornerPreference, WindowAttributesExtWindows,
        };
        let backend = || {
            slint::BackendSelector::new().with_winit_window_attributes_hook(|window| {
                window.with_corner_preference(CornerPreference::Round)
            })
        };
        let named = std::env::var_os("SLINT_BACKEND").is_some();
        let by_card = !named
            && cino_ui::windows::graphics()
                .is_some_and(|card| backend().require_wgpu_30(card).select().is_ok());
        if !by_card {
            let _ = backend().renderer_name("software".into()).select();
        }
    }

    fn show(options: Options) -> Result<u32, slint::PlatformError> {
        select_backend();
        let ui = SetupWindow::new()?;
        let english = options
            .english
            .unwrap_or_else(|| !cino_ui::windows::windows_is_vietnamese());
        ui.global::<Lang>().set_english(english);
        let theme = ui.global::<Theme>();
        theme.set_dark(cino_ui::windows::windows_prefers_dark());
        theme.set_text_scale(cino_ui::windows::text_scale_factor());
        let upgrade = machine::installed_shell().is_some();
        let seasons = seasons_now();
        let in_use = user::material_in_use(&seasons);
        let place = |name: &str| THEMES.iter().position(|theme| *theme == name);
        let material = in_use.as_deref().and_then(place).unwrap_or(0);
        // The window has room for one season: the one in use, or the next.
        let season = seasons
            .iter()
            .find(|season| in_use.as_deref() == Some(**season))
            .or(seasons.first())
            .and_then(|season| place(season))
            .filter(|_| !options.uninstall);
        // In the season an update is a present. What the person chooses after
        // it is the theme they get.
        let shown = season.filter(|_| options.update).unwrap_or(material);
        ui.set_season(season.is_some());
        if let Some(season) = season {
            ui.global::<Material>().set_season(season as i32);
        }
        ui.set_material(shown as i32);
        ui.global::<Material>().set_kind(shown as i32);
        ui.set_upgrade(upgrade);
        ui.set_version(PACKAGE.map_or("", |package| package.version).into());
        let legacy = user::legacy_starts_with_windows();
        ui.set_legacy_autostart(legacy);
        // To change EasyKey Legacy on an update takes a tick of its own.
        ui.set_start_with_windows(!upgrade);
        ui.set_state(if options.uninstall {
            SetupState::Remove
        } else if upgrade {
            SetupState::Upgrade
        } else {
            SetupState::Start
        });
        let _stage = easykey_setup::dress(&ui);
        let _frame = bind_frame(&ui);

        // What the process reports when the window closes: closing without
        // doing anything is a cancel.
        let result = Rc::new(Cell::new(CANCELLED));
        let start: Rc<dyn Fn()> = Rc::new({
            let ui = ui.as_weak();
            move || {
                let Some(window) = ui.upgrade() else { return };
                let options = Options {
                    stop_legacy: legacy && window.get_start_with_windows(),
                    material: Some(window.get_material())
                        .map(|at| at as usize)
                        .filter(|at| !options.update && (!upgrade || *at != material)),
                    start_with_windows: (!upgrade).then(|| window.get_start_with_windows()),
                    delete_user_data: window.get_delete_data(),
                    ..options
                };
                window.set_state(if options.uninstall {
                    SetupState::Removing
                } else {
                    SetupState::Working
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
        // After an update EasyKey runs already, with the theme it had.
        let done = Rc::new({
            let ui = ui.as_weak();
            move |in_tray: bool| {
                let Some(ui) = ui.upgrade() else { return };
                let chosen = ui.get_material() as usize;
                if options.update {
                    let changes = chosen != material && (ui.get_material_touched() || !in_tray);
                    if in_tray && !changes {
                        return;
                    }
                    if !changes {
                        start_shell(options, false, Duration::ZERO);
                        return;
                    }
                    quit_shell(QUIT);
                    let _ = user::leave_choices(&user::Choices {
                        material: Some(material_name(chosen).to_owned()),
                        start_with_windows: None,
                    });
                }
                start_shell(options, in_tray, Duration::ZERO);
            }
        });
        ui.on_open_app({
            let done = done.clone();
            move || {
                done(false);
                let _ = slint::quit_event_loop();
            }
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
        ui.on_close_window({
            let ui = ui.as_weak();
            move || {
                if ui
                    .upgrade()
                    .is_some_and(|ui| ui.get_state() == SetupState::Done)
                {
                    done(true);
                }
                let _ = slint::quit_event_loop();
            }
        });
        // Alt+F4 and the taskbar close it like its own button does.
        ui.window().on_close_requested({
            let ui = ui.as_weak();
            move || {
                let Some(ui) = ui.upgrade() else {
                    return slint::CloseRequestResponse::HideWindow;
                };
                if matches!(ui.get_state(), SetupState::Working | SetupState::Removing) {
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
                ui.invoke_close_window();
                slint::CloseRequestResponse::HideWindow
            }
        });
        ui.show()?;
        if options.update {
            // The person already pressed Update in EasyKey. The window shows
            // the present before it opens.
            slint::Timer::single_shot(Duration::from_millis(600), move || start());
        }
        slint::run_event_loop()?;
        Ok(result.get())
    }

    fn finish(ui: &SetupWindow, options: Options, outcome: Result<(), u32>) {
        ui.invoke_finished(code_of(outcome) as i32);
        match outcome {
            Ok(()) if options.update && !ui.get_season() => {
                let _ = slint::quit_event_loop();
            }
            Ok(()) if options.uninstall => ui.set_state(SetupState::Removed),
            Ok(()) => ui.set_state(SetupState::Done),
            Err(code) => {
                ui.set_failure(
                    explain(code, ui.global::<Lang>().get_english(), options.uninstall).into(),
                );
                ui.set_state(SetupState::Failed);
            }
        }
    }

    fn bind_frame(ui: &SetupWindow) -> slint::Timer {
        let config = cino_ui::windows::FrameConfig {
            radius: ui.global::<Theme>().get_r_window() as i32,
            corners: cino_ui::windows::CornerMode::Auto,
            // The window has its own buttons and says itself where to drag.
            caption_height: 0,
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
