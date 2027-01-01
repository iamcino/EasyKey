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

/// The installer asked what this user wants before there were settings.
#[cfg(windows)]
fn take_setup_choices(shell: &Shell) {
    let choices = easykey_install::win::user::take_choices();
    if choices == Default::default() {
        return;
    }
    {
        let mut settings = shell.settings.borrow_mut();
        if let Some(start) = choices.start_with_windows {
            settings.start_with_windows = start;
        }
    }
    shell.save_and_publish();
}

/// The notice has the colours of the window.
#[cfg(windows)]
fn notice_look(ui: &SettingsWindow) -> easykey2::notice::Look {
    let material = ui.global::<easykey2::Material>();
    let sheet = ui.global::<easykey2::Sheet>();
    let rgb = |color: slint::Color| [color.red(), color.green(), color.blue()];
    easykey2::notice::Look {
        dark: ui.global::<easykey2::Theme>().get_dark(),
        paper: rgb(sheet.get_fill()),
        ink: rgb(material.get_ink()),
        soft_ink: rgb(material.get_ink2()),
        radius: sheet.get_radius(),
        tile_radius: material.get_r_small(),
        accent: rgb(material.get_fill()),
        on_accent: rgb(material.get_on_fill()),
    }
}

fn main() -> Result<(), slint::PlatformError> {
    init_tracing();
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let force_settings = smoke || std::env::args().any(|arg| arg == "--settings");
    // Started with Windows or by an update: no window until asked.
    let in_tray = !force_settings
        && std::env::args().any(|arg| arg == easykey_install::names::SHELL_TRAY_ARG);
    #[cfg(windows)]
    easykey2::system_win::select_backend(in_tray);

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
    #[cfg(windows)]
    if !smoke && !shell.settings_load_failed() {
        take_setup_choices(&shell);
    }
    #[cfg(windows)]
    let ui = easykey2::system_win::by_card(SettingsWindow::new)?;
    #[cfg(not(windows))]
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
        let marks = ui.global::<easykey2::Logo>().get_tray().to_rgba8();
        *tray_cell.borrow_mut() = marks.and_then(|marks| {
            easykey2::tray::native::TrayController::build(marks, &shell.settings.borrow(), dark)
        });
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
        let tell = move |text: &str| {
            if let Some(ui) = weak.upgrade() {
                notice_window.tell(text, notice_look(&ui));
            }
        };
        easykey2::system_win::wire_admin_switch(&ui, shell.clone(), tell.clone());
        easykey2::system_win::wire_update_switch(&ui, shell.clone(), tell);
    }

    let hotkey_dialog = Rc::new(RefCell::new(None::<HeldHotkeyDialog>));
    #[cfg(windows)]
    wire_hotkey_capture(&ui, shell.clone(), hotkey_dialog.clone());
    let _hotkey_dialog_keepalive = hotkey_dialog.clone();

    #[cfg(windows)]
    let _hook_runtime = {
        use easykey2::hook::HookDriver;
        use easykey2::hook_win::HookRuntime;
        use easykey2::selector::SelectorInputs;
        use std::sync::Arc;
        let driver = HookDriver::new(&shell.settings.borrow());
        let runtime = Arc::new(HookRuntime::new(driver));
        runtime.refresh(&shell.settings.borrow());
        runtime.init_from_inputs(SelectorInputs {
            tip_active: shell.ipc.tip_active(),
            legacy_running: legacy_detection.running,
            secure_desktop: false,
        });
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
                shell.switch_keys();
                let Some(ui) = weak.upgrade() else { return };
                show_state(&ui, &shell, &tray_cell);
                let settings = shell.settings.borrow();
                if follows_mode(&shell) {
                    let english = settings.mode == easykey2::settings::Mode::English;
                    easykey2::keyboard::win::switched(&shell.ipc, english);
                }
                if settings.switch_notice {
                    notice_window.show(&settings, notice_look(&ui));
                }
                if settings.sounds {
                    easykey2::look::play_mode(&settings);
                }
            });
        }

        {
            let weak = std::sync::Mutex::new(ui.as_weak());
            easykey2::hook_win::set_convert_handler(Box::new(move || {
                let Ok(weak) = weak.lock() else { return };
                let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_convert_by_keys());
            }));
            let shell = shell.clone();
            let weak = ui.as_weak();
            let notice_window = notice_window.clone();
            ui.on_convert_by_keys(move || {
                use easykey2::files_win::{copied_text, copy_text};
                let copied = copied_text();
                let (text, message) =
                    easykey2::convert_copied(&shell.settings.borrow(), copied.as_deref());
                let done = text.is_none_or(|text| copy_text(&text));
                if let (true, Some(ui)) = (done, weak.upgrade()) {
                    notice_window.tell(&message, notice_look(&ui));
                }
            });
        }
        wire_shortcut_files(&ui, &shell);
        wire_word_files(&ui, &shell);

        // The hook sees the chat of a game open and close.
        {
            let weak = std::sync::Mutex::new(ui.as_weak());
            easykey2::hook_win::set_chat_handler(Box::new(move |open| {
                let Ok(weak) = weak.lock() else { return };
                let _ = weak.upgrade_in_event_loop(move |ui| ui.invoke_game_chat(open));
            }));
            let shell = shell.clone();
            ui.on_game_chat(move |open| {
                shell.chat(open);
                easykey2::hook_win::refresh_shared(&shell.engine_settings(), shell.reach());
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
        // runs; it is looked for each time another app comes to the front,
        // and when the one that runs ends.
        shell.legacy_running.set(legacy_detection.running);
        if legacy_detection.running && shell.settings.borrow().warn_other_ime {
            notice_window.tell(
                &easykey2::legacy_running_text(&shell.settings.borrow()),
                notice_look(&ui),
            );
        }
        {
            let weak = std::sync::Mutex::new(ui.as_weak());
            shell.ipc.on_tip_focus(move |tip_active, left_out| {
                easykey2::hook_win::set_tip_active_shared(tip_active, left_out);
                let Ok(weak) = weak.lock() else { return };
                let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_tip_focus_changed());
            });
            let shell = shell.clone();
            let tray_cell = tray_cell.clone();
            let weak = ui.as_weak();
            ui.on_tip_focus_changed(move || {
                shell.tip_focus_changed(easykey2::focus_win::is_in_front);
                if let Some(ui) = weak.upgrade() {
                    apply_front_to_window(&ui, &shell);
                }
                let (moved, weak, tray_cell) = (shell.clone(), weak.clone(), tray_cell.clone());
                let watched = shell.clone();
                let mode = move || mode_for_windows(&watched);
                easykey2::keyboard::win::text_service_moved(&shell.ipc, mode, move |english| {
                    if let (true, Some(ui)) = (follows_mode(&moved), weak.upgrade()) {
                        moved.follow_windows(english);
                        show_state(&ui, &moved, &tray_cell);
                    }
                });
            });
        }
        // A TIP may have spoken between the check above and the handler.
        runtime.set_tip_active(shell.ipc.tip_active(), &[]);
        let focus_watch = {
            let runtime = runtime.clone();
            let shell = shell.clone();
            let tray_cell = tray_cell.clone();
            let weak = ui.as_weak();
            let told = RefCell::new(std::collections::HashSet::new());
            let ipc = shell.ipc.clone();
            // Is Legacy there, or another Vietnamese keyboard? True when
            // Legacy came or went.
            let look_for_keyboards = {
                let (shell, tray_cell, weak) = (shell.clone(), tray_cell.clone(), ui.as_weak());
                let notice_window = notice_window.clone();
                let waiting = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                Rc::new(move || {
                    use std::sync::atomic::Ordering;
                    let (detection, other) = easykey2::legacy_guard::detect_keyboards();
                    // No window has to come to the front when Legacy ends, and
                    // Windows does not tell of each one that does.
                    if detection.running && !waiting.swap(true, Ordering::SeqCst) {
                        let ended = waiting.clone();
                        let waits = easykey2::legacy_guard::when_legacy_ends(move || {
                            ended.store(false, Ordering::SeqCst);
                            easykey2::focus_win::look_again();
                        });
                        if !waits {
                            waiting.store(false, Ordering::SeqCst);
                        }
                    }
                    if shell.other_keyboard.replace(other) != other {
                        let settings = shell.settings.borrow();
                        if let (Some(name), true, Some(ui)) =
                            (other, settings.warn_other_ime, weak.upgrade())
                        {
                            notice_window.tell(
                                &easykey2::other_keyboard_text(&settings, name),
                                notice_look(&ui),
                            );
                        }
                    }
                    let changed =
                        shell.legacy_running.replace(detection.running) != detection.running;
                    if changed {
                        runtime.set_legacy_hold(detection.running);
                        if let Some(tray) = tray_cell.borrow_mut().as_mut() {
                            tray.set_legacy_notice(detection.notice(), &shell.settings.borrow());
                        }
                        let settings = shell.settings.borrow();
                        if let (true, true, Some(ui)) =
                            (detection.running, settings.warn_other_ime, weak.upgrade())
                        {
                            notice_window
                                .tell(&easykey2::legacy_running_text(&settings), notice_look(&ui));
                        }
                    }
                    changed
                })
            };
            let moved = {
                let look_for_keyboards = look_for_keyboards.clone();
                let (shell, tray_cell, weak) = (shell.clone(), tray_cell.clone(), ui.as_weak());
                move |settled| {
                    use easykey2::focus_win::{is_hung, processes_in_front};
                    ipc.front_moved(settled, processes_in_front, is_hung);
                    // Legacy may have come or gone just after the first look.
                    // The handler below is not called again for the same app.
                    if settled && look_for_keyboards() {
                        shell.publish_changes();
                        if let Some(ui) = weak.upgrade() {
                            show_state(&ui, &shell, &tray_cell);
                        }
                    }
                }
            };
            easykey2::focus_win::watch(moved, move |app| {
                easykey2::hook_win::renew_hooks();
                look_for_keyboards();
                let blocked = app.out_of_reach.then(|| app.key());
                shell.app_in_front(app);
                if follows_mode(&shell) {
                    let english = shell.settings.borrow().mode == easykey2::settings::Mode::English;
                    easykey2::keyboard::win::app_came_to_front(&shell.ipc, english);
                }
                if let (Some(app), Some(ui)) = (blocked, weak.upgrade()) {
                    let settings = shell.settings.borrow();
                    let types = settings.mode != easykey2::settings::Mode::English
                        && shell.reach() == easykey2::apps::Reach::Everything
                        && !shell.legacy_running.get();
                    // Once for each app: the Apps page says it all the time.
                    if types && told.borrow_mut().insert(app) {
                        notice_window
                            .tell(&easykey2::out_of_reach_text(&settings), notice_look(&ui));
                    }
                }
                if let Some(ui) = weak.upgrade() {
                    show_state(&ui, &shell, &tray_cell);
                }
            })
        };
        if in_tray {
            let watched = shell.clone();
            easykey2::keyboard::win::started_with_windows(&shell.ipc, move || {
                mode_for_windows(&watched)
            });
            // The taskbar may come after EasyKey, or be too busy to answer.
            for seconds in [3, 10, 30] {
                let (shell, tray_cell, weak) = (shell.clone(), tray_cell.clone(), ui.as_weak());
                let time = std::time::Duration::from_secs(seconds);
                slint::Timer::single_shot(time, move || {
                    if let Some(ui) = weak.upgrade() {
                        sync_tray(&tray_cell, &shell, &ui);
                    }
                });
            }
        }
        (runtime, focus_watch)
    };

    let onboarding_complete =
        shell.settings.borrow().onboarding_completed || shell.settings_load_failed();
    #[cfg(windows)]
    if easykey2::update_win::is_installed() {
        easykey2::update_win::sync_autostart(&shell.settings.borrow());
        // The installer did this for who ran it. Others on this PC come here.
        use easykey_install::win::user;
        if let Err(error) = user::replace_old_keyboards() {
            tracing::warn!(%error, "the keyboards of an older version stay");
        }
        // Windows may have added one again.
        if user::keeps_only_easykey() {
            if let Err(error) = user::keep_only_easykey(true) {
                tracing::warn!(%error, "the other keyboards stay");
            }
        }
        let shell_path = std::env::current_exe();
        if let Err(error) = shell_path.and_then(|path| user::renew_desktop_link(&path)) {
            tracing::warn!(%error, "the link on the desktop starts an older version");
        }
        if !onboarding_complete {
            // Once per user: later the list in Windows settings is theirs.
            if let Err(error) = user::set_keyboard(true) {
                tracing::warn!(%error, "keyboard was not added to this user's list");
            }
        } else if shell.settings.borrow().choose_keyboard {
            match user::repair_keyboard() {
                Ok(true) => tracing::info!("EasyKey is back in the list of Windows"),
                Ok(false) => {}
                Err(error) => tracing::warn!(%error, "the list of Windows was not repaired"),
            }
        }
    }
    #[cfg(windows)]
    let _updater = (!smoke).then(|| easykey2::update_win::Updater::start(&ui, shell.clone()));
    let show_settings = force_settings || onboarding_complete;
    let mut onboarding = if show_settings {
        None
    } else {
        #[cfg(windows)]
        let made = easykey2::system_win::by_card(OnboardingWindow::new)?;
        #[cfg(not(windows))]
        let made = OnboardingWindow::new()?;
        Some(made)
    };

    if in_tray {
        onboarding = None;
    } else if let Some(ob) = onboarding.as_mut() {
        apply_settings_to_onboarding(ob, &shell.settings.borrow());
        #[cfg(windows)]
        ob.set_on_desktop(easykey_install::win::user::is_on_desktop());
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
        #[cfg(windows)]
        ui.set_on_desktop(easykey_install::win::user::is_on_desktop());
        ui.set_only_easykey(easykey_install::win::user::keeps_only_easykey());
        ui.set_legacy_found(easykey2::legacy_file().is_some());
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

    #[cfg(windows)]
    if !smoke {
        let (shell, weak) = (shell.clone(), ui.as_weak());
        easykey2::system_win::rest_when_left_alone(move || {
            // Both would be told a second time.
            let nothing_new = weak
                .upgrade()
                .is_some_and(|ui| ui.get_new_version().version.is_empty());
            nothing_new && !shell.legacy_running.get() && shell.other_keyboard.get().is_none()
        });
    }

    let result = slint::run_event_loop_until_quit();
    #[cfg(windows)]
    {
        use easykey2::system_win;
        if let Err(error) = &result {
            tracing::error!(%error, "the windows ended");
            system_win::after_error();
        }
        // The icon would stay in the taskbar otherwise.
        tray_cell.take();
        // The next shell can only start once this one has given up its place.
        drop(_instance);
        system_win::start_next();
        system_win::leave(result.is_err());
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
fn sync_tray(
    tray_cell: &Rc<RefCell<Option<easykey2::tray::native::TrayController>>>,
    shell: &Shell,
    ui: &SettingsWindow,
) {
    if let Some(tray) = tray_cell.borrow_mut().as_mut() {
        let new_version = !ui.get_new_version().version.is_empty();
        let dark = ui.global::<easykey2::Theme>().get_dark();
        let installable = easykey2::installable_version(ui);
        tray.sync(&shell.settings.borrow(), dark, new_version, &installable);
        // Not in a game: showing the new logo changes the keyboard for a moment.
        if easykey2::update_win::is_installed()
            && shell.reach() == easykey2::apps::Reach::Everything
        {
            let changed = tray.draw_keyboard(&shell.settings.borrow());
            easykey2::keyboard::win::show_logo_again(&shell.ipc, changed);
        }
    }
    easykey2::hook_win::refresh_shared(&shell.engine_settings(), shell.reach());
}

/// Do the mode here and ENG or VIE in Windows go together? Not in a game,
/// where a change of keyboard may take the keys away.
#[cfg(windows)]
fn follows_mode(shell: &Shell) -> bool {
    shell.settings.borrow().choose_keyboard && shell.reach() == easykey2::apps::Reach::Everything
}

/// Is the mode English? Nothing where the two do not go together.
#[cfg(windows)]
fn mode_for_windows(shell: &Shell) -> Option<bool> {
    follows_mode(shell).then(|| shell.settings.borrow().mode == easykey2::settings::Mode::English)
}

/// Show what is in use now, everywhere: Settings, the tray and the hook.
#[cfg(windows)]
fn show_state(ui: &SettingsWindow, shell: &Shell, tray_cell: &TrayCell) {
    apply_settings_to_window(ui, &shell.settings.borrow());
    apply_front_to_window(ui, shell);
    sync_tray(tray_cell, shell, ui);
}

#[cfg(windows)]
fn wire_tray(ui: &SettingsWindow, shell: Rc<Shell>, tray_cell: TrayCell) {
    {
        let shell = shell.clone();
        let tray_cell = tray_cell.clone();
        let weak = ui.as_weak();
        ui.on_colours_changed(move || {
            if let Some(ui) = weak.upgrade() {
                show_state(&ui, &shell, &tray_cell);
            }
        });
        let weak = std::sync::Mutex::new(ui.as_weak());
        easykey2::system_win::watch_light_and_dark(move || {
            if let Ok(weak) = weak.lock() {
                let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_colours_changed());
            }
        });
    }
    // Keep the native menu in step after Settings writes. No polling timer is
    // involved: this is a direct callback from the write path.
    {
        let shell = shell.clone();
        let tray_cell = tray_cell.clone();
        let weak = ui.as_weak();
        ui.on_settings_applied(move || {
            if let Some(ui) = weak.upgrade() {
                apply_front_to_window(&ui, &shell);
                sync_tray(&tray_cell, &shell, &ui);
                if easykey2::update_win::is_installed() {
                    easykey2::update_win::sync_autostart(&shell.settings.borrow());
                }
            }
        });
    }

    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        let convert_cell = Rc::new(RefCell::new(None));
        let panel = Rc::new(TrayPanel::default());
        ui.on_update_changed({
            let (shell, panel, weak) = (shell.clone(), panel.clone(), ui.as_weak());
            move || {
                if let Some(ui) = weak.upgrade() {
                    sync_tray(&tray_cell, &shell, &ui);
                    panel.refresh(&ui, &shell);
                }
            }
        });
        ui.on_tray_action(move |raw| {
            let action = TrayAction::from_i32(raw);
            // Every window of a shell in the tray opens from here.
            if action != TrayAction::None {
                easykey2::system_win::make_windows();
            }
            match action {
                TrayAction::ShowSettings | TrayAction::ShowByTray => {
                    // The first click of a double click has opened it.
                    panel.close();
                    if let Some(ui) = weak.upgrade() {
                        ui.set_on_desktop(easykey_install::win::user::is_on_desktop());
                        ui.set_only_easykey(easykey_install::win::user::keeps_only_easykey());
                        ui.set_legacy_found(easykey2::legacy_file().is_some());
                        // The first page, unless the window is open already.
                        if !ui.window().is_visible() {
                            ui.invoke_go_home();
                        }
                        if action == TrayAction::ShowByTray {
                            show_by_tray(&ui, 12.0, |_| {});
                        } else {
                            cino_ui::window::bring_to_front(ui.window());
                        }
                    }
                }
                TrayAction::TogglePanel => {
                    if let Some(ui) = weak.upgrade() {
                        panel.toggle(&ui, &shell);
                    }
                }
                TrayAction::Update => {
                    let Some(ui) = weak.upgrade() else { return };
                    if easykey2::installable_version(&ui).is_empty() {
                        // It shows how the search goes and what it finds.
                        panel.close();
                        panel.open(&ui, &shell, true);
                        ui.invoke_check_updates();
                    } else {
                        ui.invoke_update_now();
                    }
                }
                TrayAction::ConvertText => open_convert(&shell, &convert_cell),
                TrayAction::Exit => {
                    let _ = slint::quit_event_loop();
                }
                TrayAction::None => {}
            }
        });
    }

    let weak = ui.as_weak();
    ui.on_open_convert(move || {
        if let Some(ui) = weak.upgrade() {
            ui.invoke_tray_action(TrayAction::ConvertText.as_i32());
        }
    });

    spawn_tray_event_threads(ui.as_weak());
}

/// The small panel by the tray icon. It is made when it opens and gone when
/// it closes.
#[cfg(windows)]
#[derive(Default)]
struct TrayPanel {
    held: RefCell<Option<(easykey2::TrayWindow, slint::Timer)>>,
    /// Where the pointer was when it opened.
    click: std::cell::Cell<Option<(i32, i32)>>,
    closed: std::cell::Cell<Option<std::time::Instant>>,
}

#[cfg(windows)]
impl TrayPanel {
    fn toggle(self: &Rc<Self>, ui: &SettingsWindow, shell: &Rc<Shell>) {
        // A click on the icon takes the focus away first, and that closes the
        // panel: the same click must not open it again.
        const SAME_CLICK: std::time::Duration = std::time::Duration::from_millis(400);
        let just_closed = self
            .closed
            .take()
            .is_some_and(|at| at.elapsed() < SAME_CLICK);
        if self.held.borrow().is_some() {
            self.close();
        } else if !just_closed {
            self.open(ui, shell, false);
        }
    }

    /// The search for a new version goes on, or has found one.
    fn refresh(&self, ui: &SettingsWindow, shell: &Shell) {
        let window = self.held.borrow().as_ref().map(|held| held.0.as_weak());
        let Some(window) = window.and_then(|window| window.upgrade()) else {
            return;
        };
        easykey2::apply_to_panel(&window, ui, &shell.settings.borrow());
        let click = self.click.get();
        // The layout is known after this turn of the event loop.
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            let now = window
                .window()
                .size()
                .to_logical(window.window().scale_factor());
            let height = window.get_wanted_height();
            if (now.height - height).abs() < 1.0 {
                return;
            }
            window
                .window()
                .set_size(slint::LogicalSize::new(now.width, height));
            place_by_tray(&window, click, 12.0 - window.get_margin());
        });
    }

    fn close(self: &Rc<Self>) {
        let Some((window, motion)) = self.held.take() else {
            return;
        };
        self.closed.set(Some(std::time::Instant::now()));
        let _ = window.hide();
        // Not from inside the window's own callback.
        slint::Timer::single_shot(std::time::Duration::from_millis(1), move || {
            drop((window, motion));
        });
    }

    /// `looking`: for a new version, which the panel then tells about.
    fn open(self: &Rc<Self>, ui: &SettingsWindow, shell: &Rc<Shell>, looking: bool) {
        use slint::winit_030::winit::event::WindowEvent;
        use slint::winit_030::winit::platform::windows::WindowExtWindows;
        use slint::winit_030::{EventResult, WinitWindowAccessor};

        let Ok(window) = easykey2::system_win::by_processor(|| {
            easykey2::system_win::with_own_shadow(easykey2::TrayWindow::new)
        }) else {
            return;
        };
        easykey2::apply_windows_motion_preference(&window);
        easykey2::apply_to_panel(&window, ui, &shell.settings.borrow());
        window.set_looking(looking);
        self.click.set(cursor());

        // What closes the panel, before it acts.
        let closing = |act: fn(&SettingsWindow)| {
            let panel = self.clone();
            let weak = ui.as_weak();
            move || {
                panel.close();
                if let Some(ui) = weak.upgrade() {
                    act(&ui);
                }
            }
        };
        window.on_dismissed(closing(|_| {}));
        window.on_open_window(closing(|ui| {
            ui.invoke_tray_action(TrayAction::ShowByTray.as_i32());
        }));
        window.on_open_convert(closing(|ui| ui.invoke_open_convert()));
        window.on_update_now(closing(|ui| ui.invoke_update_now()));
        window.on_update_later(closing(|ui| ui.invoke_update_later()));
        {
            let shell = shell.clone();
            let main = ui.as_weak();
            let panel = window.as_weak();
            window.on_mode_chosen(move |value| {
                let mode = easykey2::mode_from_index(value);
                shell.change_for_front(|settings, front| settings.choose_mode(front, mode));
                let (Some(ui), Some(panel)) = (main.upgrade(), panel.upgrade()) else {
                    return;
                };
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
                easykey2::apply_to_panel(&panel, &ui, &shell.settings.borrow());
                if shell.settings.borrow().sounds {
                    easykey2::look::play_mode(&shell.settings.borrow());
                }
            });
        }
        let panel = self.clone();
        window.window().on_winit_window_event(move |_, event| {
            if matches!(event, WindowEvent::Focused(false)) {
                let panel = panel.clone();
                slint::Timer::single_shot(std::time::Duration::ZERO, move || panel.close());
            }
            EventResult::Propagate
        });
        // The clear edge for the shadow lies over the edge of the screen.
        let gap = 12.0 - window.get_margin();
        show_by_tray(&window, gap, |window| window.set_skip_taskbar(true));
        let motion = easykey2::watch_windows_motion_preference(&window);
        *self.held.borrow_mut() = Some((window, motion));
    }
}

/// Show a window by the tray icon that was just clicked, `gap` points from
/// the edges of the screen, and do `also` to it.
#[cfg(windows)]
fn show_by_tray<C: ComponentHandle + 'static>(
    ui: &C,
    gap: f32,
    also: fn(&slint::winit_030::winit::window::Window),
) {
    use slint::winit_030::WinitWindowAccessor;

    let click = cursor();
    let place = move |ui: &C| {
        place_by_tray(ui, click, gap);
        ui.window().with_winit_window(also);
    };
    // A window that was shown before moves before it is seen.
    place(ui);
    cino_ui::window::bring_to_front(ui.window());
    // The first time, Windows makes the window only after this turn of the
    // event loop. It has no size until then, and can't be placed.
    let weak = ui.as_weak();
    let _ = slint::spawn_local(async move {
        let Some(ui) = weak.upgrade() else { return };
        // It may be closed again by then, as the panel is by a double click.
        if ui.window().winit_window().await.is_ok() && ui.window().is_visible() {
            place(&ui);
            cino_ui::window::bring_to_front(ui.window());
        }
    });
}

#[cfg(windows)]
fn place_by_tray<C: ComponentHandle>(ui: &C, click: Option<(i32, i32)>, gap: f32) {
    use slint::winit_030::WinitWindowAccessor;

    ui.window().with_winit_window(|window| {
        if let Some(position) = click.and_then(|click| beside_tray(window, click, gap)) {
            window.set_outer_position(position);
        }
    });
}

#[cfg(windows)]
fn cursor() -> Option<(i32, i32)> {
    let mut at = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    // SAFETY: the pointer is to a local of the right type.
    let known = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut at) };
    (known != 0).then_some((at.x, at.y))
}

#[cfg(windows)]
fn beside_tray(
    window: &slint::winit_030::winit::window::Window,
    click: (i32, i32),
    gap: f32,
) -> Option<slint::winit_030::winit::dpi::PhysicalPosition<i32>> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };

    let at = POINT {
        x: click.0,
        y: click.1,
    };
    let mut monitor = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the pointer is to a local of the right type, and cbSize is set.
    let known = unsafe {
        GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut monitor) != 0
    };
    let size = window.outer_size();
    if !known || size.width == 0 || size.height == 0 {
        return None;
    }
    let work = monitor.rcWork;
    let (x, y) = easykey2::tray::place_beside(
        click,
        (size.width as i32, size.height as i32),
        (work.left, work.top, work.right, work.bottom),
        (f64::from(gap) * window.scale_factor()) as i32,
    );
    Some((x, y).into())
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
        // Letting go after a double click is not one more click.
        let mut doubled = false;
        while let Ok(event) = TrayIconEvent::receiver().recv() {
            let action = match event {
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    doubled = true;
                    TrayAction::ShowByTray
                }
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } if !std::mem::take(&mut doubled) => TrayAction::TogglePanel,
                _ => continue,
            };
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_tray_action(action.as_i32());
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
    let Ok(window) = easykey2::system_win::by_processor(easykey2::ConvertWindow::new) else {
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
    for_convert: bool,
    refocus_opener: Rc<dyn Fn()>,
) {
    if let Some(held) = cell.borrow().as_ref() {
        cino_ui::window::bring_to_front(held.window.window());
        return;
    }
    let Ok(dialog) = easykey2::system_win::by_processor(HotkeyCaptureWindow::new) else {
        return;
    };
    apply_theme_to_component(&dialog, &shell.settings.borrow());
    easykey2::apply_windows_motion_preference(&dialog);
    {
        let settings = shell.settings.borrow();
        let keys = if for_convert {
            &settings.convert_keys
        } else {
            &settings.switch_keys
        };
        dialog.set_hotkey_text(keys.into());
        dialog.set_for_convert(for_convert);
        dialog.set_can_remove(for_convert && !keys.is_empty());
    }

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
                let problem =
                    easykey2::put_keys(&mut shell.settings.borrow_mut(), for_convert, &text);
                if let Some(problem) = problem {
                    if let Some(dialog) = weak_dialog.upgrade() {
                        dialog.set_conflict_text(problem.into());
                    }
                    return;
                }
                shell.save_and_publish();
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
    dialog.on_remove_hotkey({
        let finish = finish.clone();
        move || finish.as_ref()(true, String::new())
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
    let change = move |for_convert: bool| {
        let weak_settings = weak_settings.clone();
        let saved = shell.clone();
        open_hotkey_capture(
            shell.clone(),
            cell.clone(),
            for_convert,
            Rc::new(move || {
                if let Some(settings_ui) = weak_settings.upgrade() {
                    apply_settings_to_window(&settings_ui, &saved.settings.borrow());
                    settings_ui.invoke_settings_applied();
                    cino_ui::window::bring_to_front(settings_ui.window());
                }
            }),
        );
    };
    let change = Rc::new(change);
    settings_window.on_change_switch_keys({
        let change = change.clone();
        move || change(false)
    });
    settings_window.on_change_convert_keys(move || change(true));
}

#[cfg(windows)]
fn wire_shortcut_files(ui: &SettingsWindow, shell: &Rc<Shell>) {
    use easykey2::files_win::choose_text_file;
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_load_shortcuts(move || {
            if let (Some(bytes), Some(ui)) = (chosen_list(), weak.upgrade()) {
                easykey2::offer_shortcut_file(&ui, &shell, &bytes);
            }
        });
    }
    let shell = shell.clone();
    let weak = ui.as_weak();
    ui.on_save_shortcuts(move || {
        let (Some(path), Some(ui)) = (choose_text_file(Some("go-tat.txt")), weak.upgrade()) else {
            return;
        };
        let settings = shell.settings.borrow();
        let written = std::fs::write(path, easykey2::shortcut_file::write(&settings.shortcuts));
        let count = settings.shortcuts.len();
        let status = saved_status(written.is_ok(), settings.in_english(), count, "mục");
        ui.set_shortcut_file_status(status.into());
    });
}

#[cfg(windows)]
fn wire_word_files(ui: &SettingsWindow, shell: &Rc<Shell>) {
    use easykey2::files_win::choose_text_file;
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_load_words(move || {
            if let (Some(bytes), Some(ui)) = (chosen_list(), weak.upgrade()) {
                easykey2::offer_word_file(&ui, &shell, &bytes);
            }
        });
    }
    let shell = shell.clone();
    let weak = ui.as_weak();
    ui.on_save_words(move || {
        let (Some(path), Some(ui)) = (choose_text_file(Some("tu-rieng.txt")), weak.upgrade())
        else {
            return;
        };
        let (text, count) = easykey2::words_to_save(&shell);
        let written = std::fs::write(path, text);
        let english = shell.settings.borrow().in_english();
        ui.set_word_file_status(saved_status(written.is_ok(), english, count, "từ").into());
    });
}

/// The bytes of a list the person picks, empty if it cannot be read; `None`
/// if they picked nothing.
#[cfg(windows)]
fn chosen_list() -> Option<Vec<u8>> {
    let path = easykey2::files_win::choose_text_file(None)?;
    // Far more than any list; a film is not read into memory.
    const MAX_SIZE: u64 = 16 << 20;
    let small = std::fs::metadata(&path).is_ok_and(|file| file.len() <= MAX_SIZE);
    let bytes = small.then(|| std::fs::read(&path).ok()).flatten();
    Some(bytes.unwrap_or_default())
}

#[cfg(windows)]
fn saved_status(written: bool, english: bool, count: usize, unit: &str) -> String {
    match (written, english) {
        (true, false) => format!("Đã lưu {count} {unit}"),
        (true, true) => format!("{count} saved"),
        (false, false) => "Không ghi được file ở chỗ đó".into(),
        (false, true) => "The file could not be written there".into(),
    }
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
                false,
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

    {
        let shell = shell.clone();
        let weak = settings_window.as_weak();
        onboarding.on_tray_icon_changed(move |wanted| {
            shell.settings.borrow_mut().tray_icon = wanted;
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
            }
        });
    }
    let weak = onboarding.as_weak();
    onboarding.on_on_desktop_changed(move |wanted| {
        let there = easykey2::put_on_desktop(wanted);
        if let Some(ui) = weak.upgrade() {
            ui.set_on_desktop(there);
        }
    });

    let weak_onboarding = onboarding.as_weak();
    let weak_settings = settings_window.as_weak();
    let weak_legacy = weak_settings.clone();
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
    onboarding.set_legacy_found(easykey2::legacy_file().is_some());
    onboarding.on_open_legacy({
        let (finish, settings_ui) = (finish.clone(), weak_legacy);
        move || {
            finish(true);
            if let Some(ui) = settings_ui.upgrade() {
                ui.invoke_show_legacy();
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
