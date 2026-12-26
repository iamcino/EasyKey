//! Windows host for the trial shell: tray icon, hook and focus watch.
//! Only compiled with feature `ui-slint-trial`. The native shell's
//! onboarding, updater and convert windows stay out of this trial path.

use crate::hook::HookDriver;
use crate::settings::SettingsStore;
use crate::tray::TrayAction;
use crate::trial_shell::{
    apply_trial_panel, open_trial_convert, DrawState, TrialConvertCell, TrialPaint,
    TrialSettingsWindow, TrialTrayWindow,
};
use crate::ShellState;
use easykey_ui_slint::{pixels_to_image, press_key, press_row, render_cpu, snap_on, step_animation};
use slint::winit_030::WinitWindowAccessor;
use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

pub struct TrialHost {
    _hook: Arc<crate::hook_win::HookRuntime>,
    _focus: crate::focus_win::FocusWatch,
    tray: Rc<RefCell<Option<crate::tray::native::TrayController>>>,
    panel: Rc<RefCell<Option<TrialTrayWindow>>>,
    _convert: TrialConvertCell,
}

pub fn start<S: SettingsStore + 'static>(
    ui: &TrialSettingsWindow,
    shell: Rc<ShellState<S>>,
    draw: Rc<RefCell<DrawState>>,
    paint: TrialPaint,
    convert: TrialConvertCell,
) -> Option<TrialHost> {
    // Hook: same runtime as the shipped shell, UI only via event loop.
    let driver = HookDriver::new(&shell.settings.borrow());
    let runtime = Arc::new(crate::hook_win::HookRuntime::new(driver));
    runtime.refresh(&shell.settings.borrow());
    crate::hook_win::install_for_shared(&runtime);
    crate::hook_win::set_words_shared(shell.words_snapshot());
    {
        let weak = std::sync::Mutex::new(ui.as_weak());
        crate::hook_win::set_switch_handler(Box::new(move || {
            if let Ok(weak) = weak.lock() {
                let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_switched_by_keys());
            }
        }));
    }
    {
        let weak = std::sync::Mutex::new(ui.as_weak());
        crate::hook_win::set_chat_handler(Box::new(move |open| {
            if let Ok(weak) = weak.lock() {
                let _ = weak.upgrade_in_event_loop(move |ui| ui.invoke_game_chat(open));
            }
        }));
    }
    {
        let weak = std::sync::Mutex::new(ui.as_weak());
        crate::hook_win::set_restored_handler(Box::new(move |word| {
            if let Ok(weak) = weak.lock() {
                let _ = weak.upgrade_in_event_loop(move |ui| ui.invoke_word_restored(word.into()));
            }
        }));
    }
    let focus = {
        let (shell, weak, draw, paint) = (shell.clone(), ui.as_weak(), draw.clone(), paint.clone());
        crate::focus_win::watch(move |app| {
            shell.app_in_front(app);
            if let Some(ui) = weak.upgrade() {
                let settings = shell.settings.borrow();
                crate::trial_shell::apply_trial_settings(&ui, &settings);
                crate::trial_shell::sync_draw_for_focus(&mut draw.borrow_mut(), &settings);
                paint.mark_dirty();
                ui.window().request_redraw();
            }
        })
    };

    // Tray icon marks come from the shipped shell's logo sheet, made once
    // and never shown. This is the feature-only path.
    let tray = Rc::new(RefCell::new(None::<crate::tray::native::TrayController>));
    if let Ok(probe) = crate::SettingsWindow::new() {
        let dark = draw.borrow().dark;
        let marks = probe.global::<crate::Logo>().get_tray().to_rgba8();
        *tray.borrow_mut() = marks.and_then(|marks| {
            crate::tray::native::TrayController::build(marks, &shell.settings.borrow(), dark)
        });
    }
    let panel: Rc<RefCell<Option<TrialTrayWindow>>> = Rc::new(RefCell::new(None));
    {
        let (shell, weak, tray, panel, draw, paint, convert) = (shell.clone(), ui.as_weak(), tray.clone(), panel.clone(), draw.clone(), paint.clone(), convert.clone());
        ui.on_tray_action(move |raw| {
            // Every window of a shell started in the tray opens from
            // here: allow window creation first, as the shipped shell
            // does, or the winit handler keeps blocking it.
            if TrayAction::from_i32(raw) != TrayAction::None {
                crate::system_win::make_windows();
            }
            match TrayAction::from_i32(raw) {
                TrayAction::ShowSettings | TrayAction::ShowByTray => {
                    close_panel(&panel);
                    if let Some(ui) = weak.upgrade() {
                        let _ = ui.show();
                        // The CPU timer stops while hidden; wake it now
                        // the window is visible again.
                        paint.mark_dirty();
                        ui.window().request_redraw();
                    }
                }
                TrayAction::TogglePanel => {
                    if let Some(ui) = weak.upgrade() {
                        toggle_panel(&panel, &ui, &shell, &draw, &paint, &convert);
                    }
                }
                TrayAction::ConvertText => {
                    close_panel(&panel);
                    open_trial_convert(&convert, &shell.settings.borrow());
                }
                TrayAction::Exit => {
                    let _ = slint::quit_event_loop();
                }
                TrayAction::None => {}
            }
            if let Some(tray) = tray.borrow_mut().as_mut() {
                tray.sync(&shell.settings.borrow(), false, false);
            }
            crate::hook_win::refresh_shared(&shell.engine_settings(), shell.reach());
        });
    }
    spawn_tray_threads(ui.as_weak());
    Some(TrialHost { _hook: runtime, _focus: focus, tray, panel, _convert: convert })
}

/// Step a tray panel's reaction (mode keys and rows alike) on a 16 ms
/// timer, repainting the CPU picture each tick and stopping at rest.
fn start_panel_animation(
    timer: &Rc<slint::Timer>,
    weak: slint::Weak<TrialTrayWindow>,
    draw: Rc<RefCell<DrawState>>,
) {
    let tick_timer = timer.clone();
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(16), move || {
        let Some(panel) = weak.upgrade() else {
            tick_timer.stop();
            return;
        };
        let reduced = easykey_ui_slint::reduced_motion() || crate::windows_reduced_motion();
        let (settled, snapshot) = {
            let mut draw = draw.borrow_mut();
            (step_animation(&mut draw, 16.0, reduced), *draw)
        };
        panel.set_core_image(pixels_to_image(&render_cpu(&snapshot, panel.window().scale_factor())));
        if settled {
            tick_timer.stop();
        }
    });
}

fn close_panel(panel: &Rc<RefCell<Option<TrialTrayWindow>>>) {
    if let Some(panel) = panel.take() {
        let _ = panel.hide();
        slint::Timer::single_shot(std::time::Duration::from_millis(1), move || drop(panel));
    }
}

fn toggle_panel<S: SettingsStore + 'static>(
    panel: &Rc<RefCell<Option<TrialTrayWindow>>>,
    ui: &TrialSettingsWindow,
    shell: &Rc<ShellState<S>>,
    main_draw: &Rc<RefCell<DrawState>>,
    main_paint: &TrialPaint,
    convert: &TrialConvertCell,
) {
    if panel.borrow().is_some() {
        close_panel(panel);
        return;
    }
    let Ok(window) = TrialTrayWindow::new() else { return };
    apply_trial_panel(&window, shell, "");
    let mut initial = DrawState { tray: true, ..DrawState::default() };
    crate::trial_shell::sync_draw(&mut initial, &shell.settings.borrow());
    snap_on(&mut initial);
    window.set_core_image(pixels_to_image(&render_cpu(&initial, window.window().scale_factor())));
    let panel_draw = Rc::new(RefCell::new(initial));
    let panel_timer: Rc<slint::Timer> = Rc::new(slint::Timer::default());
    let (shell2, main, panel2, panel_draw2, panel_timer2, main_draw2, main_paint2) =
        (shell.clone(), ui.as_weak(), panel.clone(), panel_draw.clone(), panel_timer.clone(), main_draw.clone(), main_paint.clone());
    let panel_weak = window.as_weak();
    window.on_mode_chosen(move |value| {
        let mode = crate::mode_from_index(value);
        shell2.change_for_front(|settings, front| settings.choose_mode(front, mode));
        // The tray keys react like the main window's: press the chosen
        // key, then step `on` with the material's theme times, repainting
        // the CPU picture each tick until it settles.
        {
            let settings = shell2.settings.borrow();
            let mut draw = panel_draw2.borrow_mut();
            crate::trial_shell::sync_draw(&mut draw, &settings);
            if (0..3).contains(&value) {
                press_key(&mut draw, value as usize);
            }
            let mut main = main_draw2.borrow_mut();
            crate::trial_shell::sync_draw(&mut main, &settings);
            snap_on(&mut main);
        }
        if let Some(panel) = panel_weak.upgrade() {
            apply_trial_panel(&panel, &shell2, "");
        }
        main_paint2.mark_dirty();
        if let Some(ui) = main.upgrade() {
            crate::trial_shell::apply_trial_settings(&ui, &shell2.settings.borrow());
            ui.window().request_redraw();
        }
        start_panel_animation(&panel_timer2, panel_weak.clone(), panel_draw2.clone());
        crate::hook_win::refresh_shared(&shell2.engine_settings(), shell2.reach());
        let _ = &panel2;
    });
    {
        let (draw, timer, weak) = (panel_draw.clone(), panel_timer.clone(), window.as_weak());
        window.on_row_pressed(move |index| {
            press_row(&mut draw.borrow_mut(), index.max(0) as usize);
            start_panel_animation(&timer, weak.clone(), draw.clone());
        });
    }
    let (panel2, main) = (panel.clone(), ui.as_weak());
    window.on_open_window(move || {
        close_panel(&panel2);
        if let Some(ui) = main.upgrade() {
            ui.invoke_tray_action(TrayAction::ShowByTray.as_i32());
        }
    });
    let (panel2, shell3, convert3) = (panel.clone(), shell.clone(), convert.clone());
    window.on_open_convert(move || {
        close_panel(&panel2);
        open_trial_convert(&convert3, &shell3.settings.borrow());
    });
    let panel2 = panel.clone();
    window.on_dismissed(move || close_panel(&panel2));
    {
        let panel2 = panel.clone();
        window.window().on_winit_window_event(move |_, event| {
            use slint::winit_030::winit::event::WindowEvent;
            if matches!(event, WindowEvent::Focused(false)) {
                let panel = panel2.clone();
                slint::Timer::single_shot(std::time::Duration::ZERO, move || close_panel(&panel));
            }
            slint::winit_030::EventResult::Propagate
        });
    }
    let _ = window.show();
    // Once shown, the window knows its real scale and can be placed:
    // redraw at that scale and put the panel beside the tray icon (the
    // cursor is on it when the click opens the panel).
    {
        let snapshot = *panel_draw.borrow();
        window.set_core_image(pixels_to_image(&render_cpu(&snapshot, window.window().scale_factor())));
    }
    place_beside_tray(&window);
    *panel.borrow_mut() = Some(window);
}

/// Put the tray panel beside the tray icon: centred on the cursor (which
/// is on the icon when it opens the panel) and clamped inside the work
/// area of the monitor under it, as the shipped shell does.
fn place_beside_tray(panel: &TrialTrayWindow) {
    use slint::winit_030::WinitWindowAccessor;
    let mut at = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    // SAFETY: the pointer is to a local of the right type.
    if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut at) } == 0 {
        return;
    }
    panel.window().with_winit_window(|window| {
        use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        let mut monitor = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: the pointer is to a local of the right type, and cbSize is set.
        let known = unsafe { GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut monitor) } != 0;
        let size = window.outer_size();
        if !known || size.width == 0 || size.height == 0 {
            return;
        }
        let work = monitor.rcWork;
        let gap = (12.0 * window.scale_factor()) as i32;
        let (x, y) = crate::tray::place_beside(
            (at.x, at.y),
            (size.width as i32, size.height as i32),
            (work.left, work.top, work.right, work.bottom),
            gap,
        );
        window.set_outer_position(slint::winit_030::winit::dpi::PhysicalPosition::new(x, y));
    });
}

fn spawn_tray_threads(weak: slint::Weak<TrialSettingsWindow>) {
    use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
    let menu_weak = weak.clone();
    std::thread::spawn(move || {
        while let Ok(event) = tray_icon::menu::MenuEvent::receiver().recv() {
            let action = crate::tray::action_for_menu_id(event.id().0.as_str());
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
        let mut doubled = false;
        while let Ok(event) = TrayIconEvent::receiver().recv() {
            let action = match event {
                TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => {
                    doubled = true;
                    TrayAction::ShowByTray
                }
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
                    if !std::mem::take(&mut doubled) =>
                {
                    TrayAction::TogglePanel
                }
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
