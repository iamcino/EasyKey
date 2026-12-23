#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

use easykey2::settings::{InputMethod, UiLanguage};
use easykey2::tray::TrayAction;
use easykey2::{
    apply_front_to_window, apply_settings_to_onboarding, apply_settings_to_window,
    apply_theme_to_component, bind_frame_for, bind_native_frame, bind_onboarding_native_frame,
    switch_key_names, wire_settings_window, wire_window_chrome, HotkeyCaptureWindow,
    OnboardingWindow, SettingsWindow, ShellState,
};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;

struct HeldHotkeyDialog {
    window: HotkeyCaptureWindow,
    _frame_timer: Option<slint::Timer>,
    _motion_timer: slint::Timer,
}

#[cfg(windows)]
type Shell = ShellState<easykey2::settings::registry::RegistrySettingsStore>;
#[cfg(windows)]
type TrayCell = Rc<RefCell<Option<easykey2::tray::native::TrayController>>>;

fn canonical_hotkey(text: &str) -> Option<String> {
    let mut control = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut key = None::<String>;
    for part in text.split('+') {
        match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => control = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "win" | "meta" => win = true,
            "" => {}
            other => {
                if key.replace(other.to_owned()).is_some() {
                    return None;
                }
            }
        }
    }
    let mut key = key?;
    if key.chars().count() == 1 {
        key = key.to_ascii_uppercase();
    }
    if !(control || alt || shift || win) {
        return None;
    }
    let mut out = String::new();
    for (enabled, name) in [
        (control, "Ctrl"),
        (alt, "Alt"),
        (shift, "Shift"),
        (win, "Win"),
    ] {
        if enabled {
            out.push_str(name);
            out.push('+');
        }
    }
    out.push_str(&key);
    Some(out)
}

fn main() -> Result<(), slint::PlatformError> {
    init_tracing();
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let force_settings = smoke || std::env::args().any(|arg| arg == "--settings");
    #[cfg(windows)]
    cino_ui::windows::select_backend();

    #[cfg(windows)]
    let store = Rc::new(easykey2::settings::registry::RegistrySettingsStore::production());
    #[cfg(not(windows))]
    let store = Rc::new(easykey2::settings::MemorySettingsStore::new());

    #[cfg(windows)]
    {
        use easykey2::settings::SettingsStore;
        let run_as_admin = store
            .load()
            .is_ok_and(|loaded| loaded.settings.run_as_admin);
        if !smoke && easykey2::system_win::handed_over(run_as_admin) {
            return Ok(());
        }
    }

    // One shell per session. A second start shows the first one's Settings.
    #[cfg(windows)]
    let shown_by_signal =
        std::sync::Arc::new(std::sync::Mutex::new(None::<slint::Weak<SettingsWindow>>));
    #[cfg(windows)]
    let _instance = if smoke {
        None
    } else {
        let window = shown_by_signal.clone();
        let Some(instance) = easykey_install::win::instance::claim(move |signal| {
            answer_signal(signal, &window);
        }) else {
            return Ok(());
        };
        Some(instance)
    };

    let shell = Rc::new(ShellState::load(store));
    let ui = SettingsWindow::new()?;
    apply_settings_to_window(&ui, &shell.settings.borrow());
    easykey2::apply_windows_motion_preference(&ui);
    #[cfg(windows)]
    if let Ok(mut window) = shown_by_signal.lock() {
        *window = Some(ui.as_weak());
    }
    let settings_motion_timer = easykey2::watch_windows_motion_preference(&ui);
    wire_settings_window(&ui, shell.clone());
    wire_window_chrome(&ui);

    #[cfg(windows)]
    let legacy_detection = easykey2::legacy_guard::detect_legacy_running();
    #[cfg(windows)]
    let tray_cell = Rc::new(RefCell::new(None::<easykey2::tray::native::TrayController>));
    #[cfg(windows)]
    {
        let dark = ui.global::<easykey2::Theme>().get_dark();
        *tray_cell.borrow_mut() =
            easykey2::tray::native::TrayController::build(&shell.settings.borrow(), dark);
        if let Some(tray) = tray_cell.borrow_mut().as_mut() {
            tray.set_legacy_notice(legacy_detection.notice(), &shell.settings.borrow());
        }
    }

    // Settings close is a hide in the tray-hosted shell. Onboarding close is
    // a no-completion exit. Explicit Exit in the tray is the only normal quit.
    {
        let weak = ui.as_weak();
        #[cfg(windows)]
        let tray_for_close = tray_cell.clone();
        ui.on_close_window(move || {
            #[cfg(windows)]
            {
                if tray_for_close.borrow().is_some() {
                    if let Some(ui) = weak.upgrade() {
                        let _ = ui.hide();
                    }
                    return;
                }
            }
            let _ = slint::quit_event_loop();
        });
    }

    #[cfg(windows)]
    let notice_window = Rc::new(easykey2::notice_win::SwitchNotice::default());
    #[cfg(windows)]
    wire_tray(&ui, shell.clone(), tray_cell.clone());
    #[cfg(windows)]
    {
        let notice_window = notice_window.clone();
        let weak = ui.as_weak();
        easykey2::system_win::wire_admin_switch(&ui, shell.clone(), move |text| {
            let dark = weak
                .upgrade()
                .is_some_and(|ui| ui.global::<easykey2::Theme>().get_dark());
            notice_window.tell(text, dark);
        });
    }

    let hotkey_dialog = Rc::new(RefCell::new(None::<HeldHotkeyDialog>));
    #[cfg(windows)]
    wire_hotkey_capture(&ui, shell.clone(), hotkey_dialog.clone());
    let _hotkey_dialog_keepalive = hotkey_dialog.clone();

    #[cfg(windows)]
    let _hook_runtime = {
        use easykey2::hook::HookDriver;
        use easykey2::hook_win::HookRuntime;
        use easykey2::selector::{LatchedPath, SelectorInputs};
        use std::sync::Arc;
        let inputs = SelectorInputs {
            tip_active: shell.ipc.tip_active(),
            legacy_running: legacy_detection.running,
            secure_desktop: false,
        };
        let mut latch = LatchedPath::new();
        let _decision = latch.begin(inputs);
        let driver = HookDriver::new(&shell.settings.borrow());
        let runtime = Arc::new(HookRuntime::new(driver));
        runtime.refresh(&shell.settings.borrow());
        runtime.set_legacy_hold(legacy_detection.running, latch.hook_enabled(inputs));
        easykey2::hook_win::install_for_shared(&runtime);

        // The switch keys (Alt+Z by default): the hook hands them to the
        // event loop, which knows the mode in use and stores the next one.
        {
            let weak = std::sync::Mutex::new(ui.as_weak());
            easykey2::hook_win::set_switch_handler(Box::new(move || {
                let Ok(weak) = weak.lock() else { return };
                let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_switched_by_keys());
            }));
            let shell = shell.clone();
            let tray_cell = tray_cell.clone();
            let weak = ui.as_weak();
            let notice_window = notice_window.clone();
            ui.on_switched_by_keys(move || {
                use easykey2::{apps, notice};
                shell.change_for_front(|settings, front| {
                    let next = apps::next_mode(settings.mode, settings.only_two_modes);
                    settings.choose_mode(front, next);
                });
                let Some(ui) = weak.upgrade() else { return };
                show_state(&ui, &shell, &tray_cell);
                let settings = shell.settings.borrow();
                if settings.switch_notice {
                    let text = notice::mode_text(&settings);
                    notice_window.show(text, ui.global::<easykey2::Theme>().get_dark());
                }
                if settings.switch_beep {
                    easykey2::notice_win::beep();
                }
            });
        }

        // Words taken back with Esc come from the hook and from the TIPs;
        // both hand them to the event loop, which owns the list.
        easykey2::hook_win::set_words_shared(shell.words_snapshot());
        {
            let weak = std::sync::Arc::new(std::sync::Mutex::new(ui.as_weak()));
            let hand_over = move |word: String| {
                let Ok(weak) = weak.lock() else { return };
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.invoke_word_restored(word.into());
                });
            };
            easykey2::hook_win::set_restored_handler(Box::new(hand_over.clone()));
            shell.ipc.on_restored(hand_over);
        }

        // Who types is settled when the focus moves (R-ARCH-2), and only
        // then: nothing polls (R-PERF-3). A TIP says over IPC when its text
        // gains or loses the focus. Legacy can start or exit while EasyKey
        // runs; it is looked for each time another app
        // comes to the front.
        shell.legacy_running.set(legacy_detection.running);
        if legacy_detection.running && shell.settings.borrow().warn_other_ime {
            notice_window.tell(
                &easykey2::legacy_running_text(&shell.settings.borrow()),
                ui.global::<easykey2::Theme>().get_dark(),
            );
        }
        {
            let weak = std::sync::Mutex::new(ui.as_weak());
            shell.ipc.on_tip_focus(move |tip_active| {
                easykey2::hook_win::set_tip_active_shared(tip_active);
                let Ok(weak) = weak.lock() else { return };
                let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_tip_focus_changed());
            });
            let shell = shell.clone();
            let weak = ui.as_weak();
            ui.on_tip_focus_changed(move || {
                shell.tip_focus_changed(easykey2::focus_win::is_in_front);
                if let Some(ui) = weak.upgrade() {
                    apply_front_to_window(&ui, &shell);
                }
            });
        }
        // A TIP may have spoken between the check above and the handler.
        runtime.set_tip_active(shell.ipc.tip_active());
        let focus_watch = {
            let runtime = runtime.clone();
            let shell = shell.clone();
            let tray_cell = tray_cell.clone();
            let weak = ui.as_weak();
            easykey2::focus_win::watch(move |app| {
                let (detection, other) = easykey2::legacy_guard::detect_keyboards();
                if shell.other_keyboard.replace(other) != other {
                    let settings = shell.settings.borrow();
                    if let (Some(name), true, Some(ui)) =
                        (other, settings.warn_other_ime, weak.upgrade())
                    {
                        notice_window.tell(
                            &easykey2::other_keyboard_text(&settings, name),
                            ui.global::<easykey2::Theme>().get_dark(),
                        );
                    }
                }
                if shell.legacy_running.replace(detection.running) != detection.running {
                    let inputs = SelectorInputs {
                        tip_active: shell.ipc.tip_active(),
                        legacy_running: detection.running,
                        secure_desktop: false,
                    };
                    let mut latch = LatchedPath::new();
                    latch.begin(inputs);
                    runtime.set_legacy_hold(detection.running, latch.hook_enabled(inputs));
                    if let Some(tray) = tray_cell.borrow_mut().as_mut() {
                        tray.set_legacy_notice(detection.notice(), &shell.settings.borrow());
                    }
                    let settings = shell.settings.borrow();
                    if let (true, true, Some(ui)) =
                        (detection.running, settings.warn_other_ime, weak.upgrade())
                    {
                        notice_window.tell(
                            &easykey2::legacy_running_text(&settings),
                            ui.global::<easykey2::Theme>().get_dark(),
                        );
                    }
                    tracing::info!(legacy_running = detection.running, "Legacy guard changed");
                }
                shell.app_in_front(app);
                if let Some(ui) = weak.upgrade() {
                    show_state(&ui, &shell, &tray_cell);
                }
            })
        };
        (runtime, focus_watch)
    };

    let onboarding_complete = shell.settings.borrow().onboarding_completed;
    #[cfg(windows)]
    if easykey2::update_win::is_installed() {
        easykey2::update_win::sync_autostart(&shell.settings.borrow());
        if !onboarding_complete {
            // Once per user: later the list in Windows settings is theirs.
            if let Err(error) = easykey_install::win::user::set_keyboard(true) {
                tracing::warn!(%error, "keyboard was not added to this user's list");
            }
        }
    }
    #[cfg(windows)]
    let _updater = (!smoke).then(|| easykey2::update_win::Updater::start(&ui, shell.clone()));
    let show_settings = force_settings || onboarding_complete;
    let mut onboarding = if show_settings {
        None
    } else {
        Some(OnboardingWindow::new()?)
    };

    let in_tray = std::env::args().any(|arg| arg == easykey_install::names::SHELL_TRAY_ARG);
    if in_tray && !force_settings {
        // Started with Windows or by an update: no window until asked.
        onboarding = None;
    } else if let Some(ob) = onboarding.as_mut() {
        apply_settings_to_onboarding(ob, &shell.settings.borrow());
        ob.set_show_legacy_import(legacy_settings_root_exists());
        ob.set_legacy_import(shell.settings.borrow().legacy_import_requested);
        easykey2::apply_windows_motion_preference(ob);
        #[cfg(windows)]
        wire_onboarding(
            ob,
            shell.clone(),
            &ui,
            tray_cell.clone(),
            hotkey_dialog.clone(),
        );
        #[cfg(not(windows))]
        wire_onboarding(ob, shell.clone(), &ui);
        ob.show()?;
    } else {
        ui.show()?;
    }

    #[cfg(windows)]
    let _settings_timers =
        easykey2::WindowTimers::new(&ui, vec![bind_native_frame(&ui), settings_motion_timer]);
    #[cfg(not(windows))]
    let _settings_timers = settings_motion_timer;
    let onboarding_motion_timer = onboarding
        .as_ref()
        .map(easykey2::watch_windows_motion_preference);
    #[cfg(windows)]
    let _onboarding_timers =
        onboarding
            .as_ref()
            .zip(onboarding_motion_timer)
            .map(|(onboarding, motion)| {
                let frame = bind_onboarding_native_frame(onboarding);
                easykey2::WindowTimers::new(onboarding, vec![frame, motion])
            });
    #[cfg(not(windows))]
    let _onboarding_timers = onboarding_motion_timer;

    if smoke {
        let weak = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(350), move || {
            if let Some(ui) = weak.upgrade() {
                println!(
                    "easykey2-smoke: window shown visible-size={}x{}",
                    ui.window().size().width,
                    ui.window().size().height
                );
            }
            let _ = slint::quit_event_loop();
        });
    }

    let result = slint::run_event_loop_until_quit();
    #[cfg(windows)]
    {
        // The next shell can only start once this one has given up its place.
        drop(_instance);
        easykey2::system_win::start_next();
    }
    result
}

/// Runs on the listener thread, possibly before the window exists.
#[cfg(windows)]
fn answer_signal(
    signal: easykey_install::win::instance::Signal,
    window: &std::sync::Mutex<Option<slint::Weak<SettingsWindow>>>,
) {
    use easykey_install::win::instance::Signal;
    match signal {
        Signal::Show => {
            let weak = window.lock().ok().and_then(|window| window.clone());
            if let Some(weak) = weak {
                let _ = weak.upgrade_in_event_loop(|ui| {
                    ui.invoke_tray_action(TrayAction::ShowSettings.as_i32());
                });
            }
        }
        Signal::Quit => {
            // The event loop may not run yet during startup.
            while slint::quit_event_loop().is_err() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
}

#[cfg(windows)]
fn legacy_settings_root_exists() -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY_CURRENT_USER, KEY_READ,
    };
    let subkey: Vec<u16> = "Software\\EasyKey\0".encode_utf16().collect();
    let mut key = std::ptr::null_mut();
    let status =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut key) };
    if status == 0 {
        unsafe { RegCloseKey(key) };
        true
    } else {
        false
    }
}

#[cfg(not(windows))]
fn legacy_settings_root_exists() -> bool {
    false
}

#[cfg(windows)]
fn sync_tray(
    tray_cell: &Rc<RefCell<Option<easykey2::tray::native::TrayController>>>,
    shell: &Shell,
    dark: bool,
) {
    if let Some(tray) = tray_cell.borrow_mut().as_mut() {
        tray.sync(
            &shell.settings.borrow(),
            shell.front.borrow().as_ref(),
            dark,
        );
    }
    easykey2::hook_win::refresh_shared(&shell.engine_settings());
}

/// Show what is in use now, everywhere: Settings, the tray and the hook.
#[cfg(windows)]
fn show_state(ui: &SettingsWindow, shell: &Shell, tray_cell: &TrayCell) {
    apply_settings_to_window(ui, &shell.settings.borrow());
    apply_front_to_window(ui, shell);
    sync_tray(tray_cell, shell, ui.global::<easykey2::Theme>().get_dark());
}

#[cfg(windows)]
fn wire_tray(ui: &SettingsWindow, shell: Rc<Shell>, tray_cell: TrayCell) {
    // Keep the native menu in step after Settings writes. No polling timer is
    // involved: this is a direct callback from the write path.
    {
        let shell = shell.clone();
        let tray_cell = tray_cell.clone();
        let weak = ui.as_weak();
        ui.on_settings_applied(move || {
            if let Some(ui) = weak.upgrade() {
                apply_front_to_window(&ui, &shell);
                let dark = ui.global::<easykey2::Theme>().get_dark();
                sync_tray(&tray_cell, &shell, dark);
                if easykey2::update_win::is_installed() {
                    easykey2::update_win::sync_autostart(&shell.settings.borrow());
                }
            }
        });
    }

    {
        let shell = shell.clone();
        let tray_cell = tray_cell.clone();
        let weak = ui.as_weak();
        let convert_cell = Rc::new(RefCell::new(None));
        ui.on_tray_action(move |raw| {
            let action = TrayAction::from_i32(raw);
            let mut changed = false;
            match action {
                TrayAction::ShowSettings => {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_page(0);
                        cino_ui::window::bring_to_front(ui.window());
                    }
                }
                TrayAction::OpenShortcutList => {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_page(1);
                        cino_ui::window::bring_to_front(ui.window());
                    }
                }
                TrayAction::SetMode(mode) => {
                    let front = shell.front.borrow();
                    shell
                        .settings
                        .borrow_mut()
                        .choose_mode(front.as_ref(), mode);
                    changed = true;
                }
                TrayAction::SetInputMethod(method) => {
                    shell.settings.borrow_mut().input_method = method;
                    changed = true;
                }
                TrayAction::SetEncoding(encoding) => {
                    let front = shell.front.borrow();
                    let mut settings = shell.settings.borrow_mut();
                    settings.choose_encoding(front.as_ref(), encoding);
                    changed = true;
                }
                TrayAction::ToggleGame => {
                    if let Some(app) = shell.front.borrow().as_ref() {
                        shell.settings.borrow_mut().toggle_game(app);
                        changed = true;
                    }
                }
                TrayAction::ConvertText => open_convert(&shell, &convert_cell),
                TrayAction::CheckUpdates => {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_page(4);
                        ui.invoke_check_updates();
                        cino_ui::window::bring_to_front(ui.window());
                    }
                }
                TrayAction::Exit => {
                    let _ = slint::quit_event_loop();
                }
                TrayAction::None => {}
            }
            if changed {
                shell.save_and_publish();
                if let Some(ui) = weak.upgrade() {
                    show_state(&ui, &shell, &tray_cell);
                }
            }
        });
    }

    spawn_tray_event_threads(ui.as_weak());
}

#[cfg(windows)]
fn spawn_tray_event_threads(weak: slint::Weak<SettingsWindow>) {
    use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

    let menu_weak = weak.clone();
    std::thread::spawn(move || {
        while let Ok(event) = tray_icon::menu::MenuEvent::receiver().recv() {
            let action = easykey2::tray::action_for_menu_id(event.id().0.as_str());
            if action == TrayAction::None {
                continue;
            }
            let weak = menu_weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_tray_action(action.as_i32());
                }
            });
        }
    });

    std::thread::spawn(move || {
        while let Ok(event) = TrayIconEvent::receiver().recv() {
            let show = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            );
            if !show {
                continue;
            }
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_tray_action(TrayAction::ShowSettings.as_i32());
                }
            });
        }
    });
}

#[cfg(windows)]
struct HeldConvertWindow {
    window: easykey2::ConvertWindow,
    _frame_timer: slint::Timer,
    _motion_timer: slint::Timer,
}

/// "Convert text". The window and its text are gone once it is closed.
#[cfg(windows)]
fn open_convert(shell: &Shell, cell: &Rc<RefCell<Option<HeldConvertWindow>>>) {
    if let Some(held) = cell.borrow().as_ref() {
        cino_ui::window::bring_to_front(held.window.window());
        return;
    }
    let Ok(window) = easykey2::ConvertWindow::new() else {
        return;
    };
    apply_theme_to_component(&window, &shell.settings.borrow());
    easykey2::apply_windows_motion_preference(&window);
    easykey2::convert::wire(&window);
    let weak = window.as_weak();
    window.on_drag_window(move || {
        if let Some(window) = weak.upgrade() {
            cino_ui::window::drag(window.window());
        }
    });
    let weak = window.as_weak();
    let held = cell.clone();
    window.on_close_window(move || {
        if let Some(window) = weak.upgrade() {
            let _ = window.hide();
        }
        // Not from inside the window's own callback.
        let held = held.clone();
        slint::Timer::single_shot(std::time::Duration::from_millis(1), move || {
            held.borrow_mut().take();
        });
    });
    // Alt+F4 as well.
    let weak = window.as_weak();
    window.window().on_close_requested(move || {
        if let Some(window) = weak.upgrade() {
            window.invoke_close_window();
        }
        slint::CloseRequestResponse::HideWindow
    });
    if window.show().is_ok() {
        let frame_timer = bind_frame_for(&window, false, false, |window, frame| {
            window.set_frame(frame);
        });
        let motion_timer = easykey2::watch_windows_motion_preference(&window);
        cino_ui::window::bring_to_front(window.window());
        *cell.borrow_mut() = Some(HeldConvertWindow {
            window,
            _frame_timer: frame_timer,
            _motion_timer: motion_timer,
        });
    }
}

#[cfg(windows)]
fn release_hotkey_dialog(cell: Rc<RefCell<Option<HeldHotkeyDialog>>>) {
    slint::Timer::single_shot(std::time::Duration::from_millis(1), move || {
        let _ = cell.borrow_mut().take();
    });
}

#[cfg(windows)]
fn open_hotkey_capture(
    shell: Rc<ShellState<easykey2::settings::registry::RegistrySettingsStore>>,
    cell: Rc<RefCell<Option<HeldHotkeyDialog>>>,
    refocus_opener: Rc<dyn Fn()>,
) {
    if let Some(held) = cell.borrow().as_ref() {
        cino_ui::window::bring_to_front(held.window.window());
        return;
    }
    let Ok(dialog) = HotkeyCaptureWindow::new() else {
        return;
    };
    apply_theme_to_component(&dialog, &shell.settings.borrow());
    easykey2::apply_windows_motion_preference(&dialog);
    dialog.set_hotkey_text(shell.settings.borrow().switch_keys.clone().into());

    let weak_dialog = dialog.as_weak();
    let weak_dialog_for_drag = weak_dialog.clone();
    dialog.on_drag_window(move || {
        if let Some(dialog) = weak_dialog_for_drag.upgrade() {
            cino_ui::window::drag(dialog.window());
        }
    });

    let finish = {
        let cell = cell.clone();
        let shell = shell.clone();
        Rc::new(move |save: bool, text: String| {
            if save {
                if let Some(text) = canonical_hotkey(text.trim()) {
                    shell.settings.borrow_mut().switch_keys = text;
                    shell.save_and_publish();
                }
            }
            if let Some(dialog) = weak_dialog.upgrade() {
                let _ = dialog.hide();
            }
            // The capture window is modal in behavior even though it is a
            // separate top-level surface: closing it puts its opener back in
            // front before the dialog object is released.
            refocus_opener();
            release_hotkey_dialog(cell.clone());
        })
    };

    dialog.on_save_hotkey({
        let finish = finish.clone();
        move |text| finish.as_ref()(true, text.to_string())
    });
    dialog.on_cancel(move || finish.as_ref()(false, String::new()));

    if dialog.show().is_ok() {
        let frame_timer = Some(bind_frame_for(&dialog, false, false, |dialog, frame| {
            dialog.set_frame(frame);
        }));
        let motion_timer = easykey2::watch_windows_motion_preference(&dialog);
        *cell.borrow_mut() = Some(HeldHotkeyDialog {
            window: dialog,
            _frame_timer: frame_timer,
            _motion_timer: motion_timer,
        });
    }
}

#[cfg(windows)]
fn wire_hotkey_capture(
    settings_window: &SettingsWindow,
    shell: Rc<ShellState<easykey2::settings::registry::RegistrySettingsStore>>,
    cell: Rc<RefCell<Option<HeldHotkeyDialog>>>,
) {
    let weak_settings = settings_window.as_weak();
    settings_window.on_change_switch_keys(move || {
        let weak_settings = weak_settings.clone();
        let saved = shell.clone();
        open_hotkey_capture(
            shell.clone(),
            cell.clone(),
            Rc::new(move || {
                if let Some(settings_ui) = weak_settings.upgrade() {
                    settings_ui.set_switch_keys(switch_key_names(&saved.settings.borrow()));
                    cino_ui::window::bring_to_front(settings_ui.window());
                }
            }),
        );
    });
}

#[cfg(windows)]
fn wire_onboarding(
    onboarding: &OnboardingWindow,
    shell: Rc<ShellState<easykey2::settings::registry::RegistrySettingsStore>>,
    settings_window: &SettingsWindow,
    tray_cell: Rc<RefCell<Option<easykey2::tray::native::TrayController>>>,
    hotkey_cell: Rc<RefCell<Option<HeldHotkeyDialog>>>,
) {
    let weak = onboarding.as_weak();
    onboarding.on_drag_window(move || {
        if let Some(ui) = weak.upgrade() {
            cino_ui::window::drag(ui.window());
        }
    });
    // Closing is not "stop typing": EasyKey stays in the tray, and this
    // window comes back at the next start by hand.
    {
        let weak = onboarding.as_weak();
        let tray_cell = tray_cell.clone();
        onboarding.on_close_window(move || {
            if tray_cell.borrow().is_none() {
                let _ = slint::quit_event_loop();
            } else if let Some(ui) = weak.upgrade() {
                let _ = ui.hide();
            }
        });
    }

    {
        let shell = shell.clone();
        let weak_onboarding = onboarding.as_weak();
        let weak_settings = settings_window.as_weak();
        onboarding.on_change_switch_keys(move || {
            let weak_onboarding = weak_onboarding.clone();
            let weak_settings = weak_settings.clone();
            let saved = shell.clone();
            open_hotkey_capture(
                shell.clone(),
                hotkey_cell.clone(),
                Rc::new(move || {
                    let keys = switch_key_names(&saved.settings.borrow());
                    if let Some(settings_ui) = weak_settings.upgrade() {
                        settings_ui.set_switch_keys(keys.clone());
                    }
                    if let Some(onboarding) = weak_onboarding.upgrade() {
                        onboarding.set_switch_keys(keys);
                        cino_ui::window::bring_to_front(onboarding.window());
                    }
                }),
            );
        });
    }

    let weak_onboarding = onboarding.as_weak();
    let weak_settings = settings_window.as_weak();
    let finish = Rc::new(move |open_settings: bool| {
        let Some(ob) = weak_onboarding.upgrade() else {
            return;
        };
        {
            let mut settings = shell.settings.borrow_mut();
            settings.input_method = match ob.get_input_method() {
                1 => InputMethod::Vni,
                2 => InputMethod::SimpleTelex,
                _ => InputMethod::Telex,
            };
            settings.ui_language = if ob.get_ui_language() == 1 {
                UiLanguage::English
            } else {
                UiLanguage::Vietnamese
            };
            settings.onboarding_completed = true;
            settings.legacy_import_requested = ob.get_legacy_import();
        }
        shell.save_and_publish();
        let _ = ob.hide();
        if let Some(settings_ui) = weak_settings.upgrade() {
            apply_settings_to_window(&settings_ui, &shell.settings.borrow());
            settings_ui.invoke_settings_applied();
            // With no tray icon this window is the only way to EasyKey.
            if open_settings || tray_cell.borrow().is_none() {
                cino_ui::window::bring_to_front(settings_ui.window());
            }
        }
    });
    onboarding.on_open_settings({
        let finish = finish.clone();
        move || finish(true)
    });
    onboarding.on_start_onboarding(move || finish(false));
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .try_init();
}
