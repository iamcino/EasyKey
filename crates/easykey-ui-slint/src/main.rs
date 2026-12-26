//! Trial binary for the Slint shell. It is not EasyKey.exe and it does not
//! touch the engine, the TIP, the keyboard hook or any settings file:
//! changes are only printed, so the shell can be measured on its own.

use easykey_ui_slint::{
    apply_glass_backdrop, apply_os_prefs, filter_pairs, pixels_to_image, press_key, press_row,
    reduced_motion, render_cpu, set_colours, set_tray_colours, step_animation, windows_text_scale,
    write_png, SettingsWindow, ShellState, ShortcutPair, TrayWindow, TrialPaint,
};
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

struct NeverRawInput;
impl slint::winit_030::CustomApplicationHandler for NeverRawInput {
    fn resumed(
        &mut self,
        events: &slint::winit_030::winit::event_loop::ActiveEventLoop,
    ) -> slint::winit_030::EventResult {
        // Keep EasyKey 2.1.0's rule (system_win.rs): winit raw input would
        // make Windows bypass the app's own keyboard hook in this window.
        events.listen_device_events(slint::winit_030::winit::event_loop::DeviceEvents::Never);
        slint::winit_030::EventResult::Propagate
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--render-dir") {
        let dir = std::path::PathBuf::from(args.get(pos + 1).map(String::as_str).unwrap_or("renders"));
        std::fs::create_dir_all(&dir)?;
        for material in 0..4 {
            for dark in [false, true] {
                let state = ShellState { material, dark, mode: 0, ..ShellState::default() };
                let name = format!("main-m{material}-{}.png", if dark { "dark" } else { "light" });
                write_png(&render_cpu(&state, 1.0), &dir.join(name))?;
                let tray = ShellState { tray: true, ..state };
                let name = format!("tray-m{material}-{}.png", if dark { "dark" } else { "light" });
                write_png(&render_cpu(&tray, 1.0), &dir.join(name))?;
            }
        }
        println!("wrote CPU renders to {}", dir.display());
        return Ok(());
    }

    let started = Instant::now();
    let tray_mode = args.iter().any(|a| a == "--tray");
    let _ = slint::BackendSelector::new()
        .with_winit_custom_application_handler(NeverRawInput)
        .select();
    if std::env::var_os("EK_TRIAL_FRAMES").is_some() {
        println!("easykey-ui-slint: backend selected after {} ms", started.elapsed().as_millis());
    }

    let mut initial = ShellState { tray: tray_mode, text_scale: windows_text_scale(), ..ShellState::default() };
    apply_os_prefs(&mut initial);
    let state = Rc::new(RefCell::new(initial));
    let paint = TrialPaint::new(started);
    if tray_mode {
        run_tray(state, started)
    } else {
        run_settings(state, paint, started)
    }
}

fn run_settings(
    state: Rc<RefCell<ShellState>>,
    paint: TrialPaint,
    started: Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    let ui = SettingsWindow::new()?;
    set_colours(&ui, &state.borrow());
    paint.attach(&ui, &state);
    let dirty = paint.dirty.clone();

    // A small real list; EK_TRIAL_1000=1 fills 1,000 rows for scroll checks.
    let pairs: Rc<VecModel<ShortcutPair>> = Rc::new(VecModel::default());
    pairs.push(ShortcutPair { key: "vn".into(), value: "Việt Nam".into() });
    pairs.push(ShortcutPair { key: "ek".into(), value: "EasyKey".into() });
    if std::env::var_os("EK_TRIAL_1000").is_some() {
        for i in 0..1000 {
            pairs.push(ShortcutPair {
                key: format!("gt{i}").into(),
                value: format!("gõ tắt {i}").into(),
            });
        }
    }
    let all: Rc<RefCell<Vec<ShortcutPair>>> =
        Rc::new(RefCell::new((0..pairs.row_count()).filter_map(|i| pairs.row_data(i)).collect()));
    ui.set_shortcut_pairs(ModelRc::from(pairs.clone()));

    let anim = Rc::new(RefCell::new([1.0f32, 0.0, 0.0]));
    let timer = Rc::new(slint::Timer::default());
    let kick = {
        let (ui_w, st, di, tm, an) = (ui.as_weak(), state.clone(), dirty.clone(), timer.clone(), anim.clone());
        move |ui_ref: &SettingsWindow| {
            let _ = ui_ref;
            let (st2, di2, an2) = (st.clone(), di.clone(), an.clone());
            let ui_w2 = ui_w.clone();
            let tm2 = tm.clone();
            tm.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(16), move || {
                let Some(ui) = ui_w2.upgrade() else { return };
                let reduced = reduced_motion();
                let settled = {
                    let mut s = st2.borrow_mut();
                    let settled = step_animation(&mut s, 16.0, reduced);
                    an2.borrow_mut().copy_from_slice(&s.on);
                    settled
                };
                di2.set(true);
                ui.window().request_redraw();
                if settled {
                    tm2.stop(); // At rest: no redraw loop when idle.
                }
            });
            let _ = an;
        }
    };

    {
        let st = state.clone();
        let ui_w = ui.as_weak();
        let kick2 = kick.clone();
        ui.on_row_pressed(move |index| {
            press_row(&mut st.borrow_mut(), index.max(0) as usize);
            if let Some(ui) = ui_w.upgrade() {
                kick2(&ui);
            }
        });
    }
    {
        let (st, di) = (state.clone(), dirty.clone());
        let ui_w = ui.as_weak();
        let kick2 = kick.clone();
        ui.on_int_setting_changed(move |key, value| {
            println!("int-setting-changed {key}={value}");
            {
                let mut s = st.borrow_mut();
                match key.as_str() {
                    "mode" => {
                        s.mode = value;
                        if (0..3).contains(&value) {
                            press_key(&mut s, value as usize);
                        }
                    }
                    "material" => s.material = value,
                    "color-mode" => {
                        s.color_mode = value;
                        s.dark = value == 1;
                    }
                    "ui-language" => s.ui_language = value,
                    _ => {}
                }
            }
            if let Some(ui) = ui_w.upgrade() {
                set_colours(&ui, &st.borrow());
                apply_glass_backdrop(&ui, &st.borrow());
                kick2(&ui);
            }
            di.set(true);
            if let Some(ui) = ui_w.upgrade() {
                ui.window().request_redraw();
            }
        });
    }
    // Search, add, edit, remove keep one full list and one filtered view.
    let rebuild = {
        let (all2, pairs2) = (all.clone(), pairs.clone());
        Rc::new(move |query: &str| {
            let rows = filter_pairs(&all2.borrow(), query);
            pairs2.set_vec(rows);
        })
    };
    {
        let rebuild = rebuild.clone();
        ui.on_search_changed(move |q| rebuild(&q));
    }
    {
        let ui_w = ui.as_weak();
        ui.on_shortcut_edit_requested(move |key, value| {
            if let Some(ui) = ui_w.upgrade() {
                ui.set_new_key(key.clone());
                ui.set_new_value(value);
                ui.set_editing_key(key);
                ui.set_editing_shortcut(true);
            }
        });
    }
    {
        let (all2, rebuild2) = (all.clone(), rebuild.clone());
        let ui_w = ui.as_weak();
        ui.on_shortcut_add(move |key, value| {
            if key.is_empty() {
                return;
            }
            println!("shortcut-add {key}={value}");
            all2.borrow_mut().push(ShortcutPair { key, value });
            if let Some(ui) = ui_w.upgrade() {
                rebuild2(&ui.get_shortcut_search());
            }
        });
    }
    {
        let (all2, rebuild2) = (all.clone(), rebuild.clone());
        let ui_w = ui.as_weak();
        ui.on_shortcut_edit(move |old, key, value| {
            println!("shortcut-edit {old} -> {key}={value}");
            {
                let mut all = all2.borrow_mut();
                if let Some(row) = all.iter_mut().find(|p| p.key == old) {
                    row.key = key;
                    row.value = value;
                }
            }
            if let Some(ui) = ui_w.upgrade() {
                ui.set_editing_shortcut(false);
                ui.set_editing_key("".into());
                rebuild2(&ui.get_shortcut_search());
            }
        });
    }
    {
        let (all2, rebuild2) = (all.clone(), rebuild.clone());
        let ui_w = ui.as_weak();
        ui.on_shortcut_remove(move |key| {
            println!("shortcut-remove {key}");
            all2.borrow_mut().retain(|p| p.key != key);
            if let Some(ui) = ui_w.upgrade() {
                rebuild2(&ui.get_shortcut_search());
            }
        });
    }
    {
        let (st, di) = (state.clone(), dirty.clone());
        let all2 = all.clone();
        let ui_w = ui.as_weak();
        ui.on_page_changed(move |page| {
            let mut s = st.borrow_mut();
            s.page = page;
            s.shortcut_rows = all2.borrow().len() as i32;
            drop(s);
            di.set(true);
            if let Some(ui) = ui_w.upgrade() {
                ui.window().request_redraw();
            }
        });
    }
    ui.on_open_convert(|| println!("open-convert (conversion window is out of scope)"));
    {
        let ui_w = ui.as_weak();
        ui.on_close_window(move || {
            // Closing is hiding: in EasyKey.exe the tray, hook, pipe and
            // updater keep running. The trial only hides its window.
            if let Some(ui) = ui_w.upgrade() {
                let _ = ui.hide();
            }
        });
    }

    if std::env::var_os("EK_TRIAL_FRAMES").is_some() {
        println!("easykey-ui-slint: window created after {} ms", started.elapsed().as_millis());
    }
    ui.show()?;
    apply_glass_backdrop(&ui, &state.borrow());
    if std::env::var_os("EK_TRIAL_FRAMES").is_some() {
        println!("easykey-ui-slint: show() returned after {} ms", started.elapsed().as_millis());
    }
    {
        let (st, pa) = (state.clone(), paint.clone());
        let ui_w = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(30), move || {
            if let Some(ui) = ui_w.upgrade() {
                pa.paint_now(&ui, &st);
            }
        });
    }
    // Bench driver: cycle mode (and page every other step) so the reaction
    // animation runs continuously; with EK_TRIAL_FRAMES=1 the frame lines
    // give core-paint intervals over the run. Stops after 7 s by itself.
    if std::env::var_os("EK_TRIAL_BENCH_SWITCH").is_some() {
        let ui_w = ui.as_weak();
        let step = Rc::new(RefCell::new(0i32));
        let bench = slint::Timer::default();
        bench.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(600), move || {
            let Some(ui) = ui_w.upgrade() else { return };
            let mut n = step.borrow_mut();
            *n += 1;
            if *n > 12 {
                return; // ~7.2 s of switching, then let it settle.
            }
            ui.invoke_int_setting_changed("mode".into(), (*n % 3).into());
            if *n % 2 == 0 {
                ui.set_page(if ui.get_page() == 0 { 3 } else { 0 });
            }
        });
        std::mem::forget(bench);
    }
    let _ = timer;
    slint::run_event_loop_until_quit()?;
    Ok(())
}

fn run_tray(
    state: Rc<RefCell<ShellState>>,
    started: Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    // Panel by the tray: CPU picture only, as in EasyKey 2.1.0.
    let _ = started;
    let panel = TrayWindow::new()?;
    let redraw = {
        let st = state.clone();
        let weak = panel.as_weak();
        Rc::new(move || {
            if let Some(panel) = weak.upgrade() {
                let snapshot = *st.borrow();
                // Draw at the window's own scale, so the panel stays
                // sharp at 125/150/200% instead of upscaling 100%.
                let scale = panel.window().scale_factor();
                panel.set_core_image(pixels_to_image(&render_cpu(&snapshot, scale)));
                // Follow the shell language, as the EasyKey.exe panel does.
                panel.set_en(snapshot.ui_language == 1);
                panel.set_text_scale(snapshot.text_scale);
                set_tray_colours(&panel, &snapshot);
            }
        })
    };
    redraw();
    {
        let st = state.clone();
        let redraw = redraw.clone();
        panel.on_mode_chosen(move |mode| {
            println!("mode-chosen {mode}");
            let mut s = st.borrow_mut();
            s.mode = mode;
            easykey_ui_slint::snap_on(&mut s);
            drop(s);
            redraw();
        });
    }
    {
        let st = state.clone();
        let redraw = redraw.clone();
        let weak = panel.as_weak();
        panel.on_row_pressed(move |index| {
            press_row(&mut st.borrow_mut(), index.max(0) as usize);
            // Step the reaction like the main window until it settles.
            let timer = Rc::new(slint::Timer::default());
            let tick = timer.clone();
            let (st2, redraw2, weak2) = (st.clone(), redraw.clone(), weak.clone());
            timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(16), move || {
                let reduced = reduced_motion();
                let settled = step_animation(&mut st2.borrow_mut(), 16.0, reduced);
                redraw2();
                if settled {
                    tick.stop();
                }
                let _ = &weak2;
            });
            std::mem::forget(timer);
        });
    }
    panel.on_open_window(|| println!("open-window"));
    panel.on_open_convert(|| println!("open-convert"));
    {
        let weak = panel.as_weak();
        panel.on_dismissed(move || {
            println!("dismissed");
            if let Some(panel) = weak.upgrade() {
                let _ = panel.hide();
            }
        });
    }
    // Left click opens it (host does that); losing focus closes it.
    {
        let weak = panel.as_weak();
        panel.window().on_winit_window_event(move |_, event| {
            use slint::winit_030::winit::event::WindowEvent;
            if matches!(event, WindowEvent::Focused(false)) {
                if let Some(panel) = weak.upgrade() {
                    panel.invoke_dismissed();
                }
            }
            slint::winit_030::EventResult::Propagate
        });
    }
    panel.show()?;
    // The window only knows its real scale factor once shown; redraw so
    // the first picture is already at 125/150/200%, not upscaled 100%.
    redraw();
    slint::run_event_loop_until_quit()?;
    Ok(())
}
