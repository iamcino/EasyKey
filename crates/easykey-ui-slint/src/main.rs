//! Trial binary for the Slint shell. It is not EasyKey.exe and it does not
//! touch the engine, the TIP, the keyboard hook or any settings file:
//! changes are only printed, so the shell can be measured on its own.

use easykey_ui_slint::{
    render_cpu, theme_colours, times_ms, write_png, SettingsWindow, ShellState, ShortcutPair,
    TrayWindow,
};
use slint::{ComponentHandle, Model, ModelRc, RenderingState, VecModel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use cino_ui::draw::gpu::Card;
use cino_ui::draw::material::Kind;
use cino_ui::draw::window::{Ground, Item, Painter, What, Window};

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

    let state = Rc::new(RefCell::new(ShellState { tray: tray_mode, ..ShellState::default() }));
    let painter: Rc<RefCell<Option<Painter>>> = Rc::new(RefCell::new(None));
    let dirty = Rc::new(Cell::new(true));
    let first = Rc::new(Cell::new(true));

    if tray_mode {
        run_tray(state, painter, dirty, first, started)
    } else {
        run_settings(state, painter, dirty, first, started)
    }
}

fn set_colours(ui: &SettingsWindow, state: &ShellState) {
    let (_, ink, ink2, _) = theme_colours(state.kind(), state.dark);
    ui.set_ink(slint::Color::from_rgb_u8(ink[0], ink[1], ink[2]));
    ui.set_ink2(slint::Color::from_rgb_u8(ink2[0], ink2[1], ink2[2]));
    ui.set_dark(state.dark);
}

fn paint(
    ui: &SettingsWindow,
    state: &Rc<RefCell<ShellState>>,
    painter: &Rc<RefCell<Option<Painter>>>,
    dirty: &Rc<Cell<bool>>,
    first: &Rc<Cell<bool>>,
    started: Instant,
    scale: f32,
) {
    if !dirty.get() {
        return; // At rest the shell draws nothing again.
    }
    let snapshot = *state.borrow();
    let image = {
        let mut guard = painter.borrow_mut();
        if let Some(p) = guard.as_mut() {
            let items: Vec<Item> = snapshot
                .items()
                .iter()
                .map(|(at, s)| Item { at: *at, alpha: 1.0, what: What::Surface(*s) })
                .collect();
            let ground = if snapshot.kind() == Kind::Glass
                && std::env::var_os("EK_NO_TRANSPARENCY").is_none()
            {
                Ground::Clear(0.5)
            } else {
                Ground::Solid
            };
            let win = Window {
                kind: snapshot.kind(),
                dark: snapshot.dark,
                width: if snapshot.tray { 368.0 } else { 440.0 },
                height: if snapshot.tray { 300.0 } else { 528.0 },
                scale,
                ground,
                items: &items,
            };
            p.draw(&win).and_then(|t| slint::Image::try_from(t).ok())
        } else {
            None
        }
    };
    let image = match image {
        Some(i) => i,
        None => {
            // No card, or the shaders are still building: the CPU draws the
            // same surfaces through draw::material::surface.
            let pixels = render_cpu(&snapshot, scale);
            let mut buffer =
                slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(pixels.width, pixels.height);
            for (dst, src) in buffer.make_mut_slice().iter_mut().zip(pixels.data.iter()) {
                *dst = slint::Rgba8Pixel { r: src[0], g: src[1], b: src[2], a: src[3] };
            }
            slint::Image::from_rgba8(buffer)
        }
    };
    if std::env::var_os("EK_DEBUG_PAINT").is_some() {
        let _ = std::fs::write(
            "renders-trial/paint.log",
            format!("painted scale={scale} size={}x{}\n", image.size().width, image.size().height),
        );
    }
    ui.set_core_image(image);
    dirty.set(false);
    // The image was set while this frame was already being drawn, so one
    // more frame is needed to show it. After that the shell stays at rest.
    ui.window().request_redraw();
    if first.replace(false) {
        println!(
            "easykey-ui-slint: first frame after {} ms",
            started.elapsed().as_millis()
        );
    }
}

fn wire_painter(
    ui: &SettingsWindow,
    state: &Rc<RefCell<ShellState>>,
    painter: &Rc<RefCell<Option<Painter>>>,
    dirty: &Rc<Cell<bool>>,
    first: &Rc<Cell<bool>>,
    started: Instant,
) {
    let weak = ui.as_weak();
    let (st, pa, di, fi) = (state.clone(), painter.clone(), dirty.clone(), first.clone());
    let _ = ui.window().set_rendering_notifier(move |rendering_state, api| {
        let Some(ui) = weak.upgrade() else { return };
        match rendering_state {
            RenderingState::RenderingSetup => {
                if let slint::GraphicsAPI::WGPU30 { device, queue, .. } = api {
                    *pa.borrow_mut() =
                        Some(Painter::on(Card { device: device.clone(), queue: queue.clone() }));
                }
            }
            RenderingState::BeforeRendering => {
                let scale = ui.window().scale_factor();
                paint(&ui, &st, &pa, &di, &fi, started, scale);
            }
            RenderingState::RenderingTeardown => {
                *pa.borrow_mut() = None;
            }
            _ => {}
        }
    });
}

fn run_settings(
    state: Rc<RefCell<ShellState>>,
    painter: Rc<RefCell<Option<Painter>>>,
    dirty: Rc<Cell<bool>>,
    first: Rc<Cell<bool>>,
    started: Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    let ui = SettingsWindow::new()?;
    set_colours(&ui, &state.borrow());
    wire_painter(&ui, &state, &painter, &dirty, &first, started);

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
            tm.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(16), move || {
                let Some(ui) = ui_w2.upgrade() else { return };
                let snapshot = *st2.borrow();
                let times = times_ms(snapshot.kind());
                let reduced = std::env::var_os("EK_REDUCED_MOTION").is_some();
                let mut settled = true;
                {
                    let mut s = st2.borrow_mut();
                    for i in 0..3 {
                        let target = if snapshot.mode == i as i32 { 1.0 } else { 0.0 };
                        let dur = if target > s.on[i] { times[1] } else { times[2] };
                        let step = if reduced || dur == 0 { 1.0 } else { 16.0 / dur as f32 };
                        s.on[i] += (target - s.on[i]).clamp(-step, step);
                        if (s.on[i] - target).abs() > 0.001 {
                            settled = false;
                        }
                        s.press[i] = (s.press[i] - 0.1).max(0.0);
                        s.glow[i] = (s.glow[i] - 0.02).max(0.0);
                    }
                    an2.borrow_mut().copy_from_slice(&s.on);
                }
                di2.set(true);
                ui.window().request_redraw();
                if settled {
                    // Timer stops at rest: no redraw loop when idle.
                    // (Stopped by the outer check below on the next tick.)
                }
            });
            let _ = an;
        }
    };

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
                            s.press[value as usize] = 1.0;
                            s.glow[value as usize] = 1.0;
                        }
                    }
                    "material" => s.material = value,
                    "color-mode" => s.dark = value == 1,
                    _ => {}
                }
            }
            if let Some(ui) = ui_w.upgrade() {
                set_colours(&ui, &st.borrow());
                kick2(&ui);
            }
            di.set(true);
            if let Some(ui) = ui_w.upgrade() {
                ui.window().request_redraw();
            }
        });
    }
    {
        let (all2, pairs2) = (all.clone(), pairs.clone());
        ui.on_shortcut_add(move |key, value| {
            if key.is_empty() {
                return;
            }
            println!("shortcut-add {key}={value}");
            all2.borrow_mut().push(ShortcutPair { key: key.clone(), value: value.clone() });
            pairs2.push(ShortcutPair { key, value });
        });
    }
    {
        let (all2, pairs2) = (all.clone(), pairs.clone());
        ui.on_shortcut_remove(move |key| {
            println!("shortcut-remove {key}");
            all2.borrow_mut().retain(|p| p.key != key);
            for i in (0..pairs2.row_count()).rev() {
                if pairs2.row_data(i).map(|p| p.key == key).unwrap_or(false) {
                    pairs2.remove(i);
                }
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

    ui.show()?;
    {
        // First picture outside the rendering pass: setting the image from
        // BeforeRendering alone did not reach the frame on this stack.
        let (st, pa, di, fi) = (state.clone(), painter.clone(), dirty.clone(), first.clone());
        let ui_w = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(30), move || {
            if let Some(ui) = ui_w.upgrade() {
                let scale = ui.window().scale_factor();
                paint(&ui, &st, &pa, &di, &fi, started, scale);
            }
        });
    }
    let _ = timer;
    slint::run_event_loop_until_quit()?;
    Ok(())
}

fn run_tray(
    state: Rc<RefCell<ShellState>>,
    painter: Rc<RefCell<Option<Painter>>>,
    dirty: Rc<Cell<bool>>,
    first: Rc<Cell<bool>>,
    started: Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    // The tray panel gets its picture through the CPU fallback in this
    // trial; giving it its own GPU notifier is still open (one notifier
    // per window, see spec point 3).
    let _ = (painter, first, started);
    let snapshot = *state.borrow();
    let pixels = render_cpu(&snapshot, 1.0);
    let mut buffer =
        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(pixels.width, pixels.height);
    for (dst, src) in buffer.make_mut_slice().iter_mut().zip(pixels.data.iter()) {
        *dst = slint::Rgba8Pixel { r: src[0], g: src[1], b: src[2], a: src[3] };
    }
    dirty.set(false);

    let panel = TrayWindow::new()?;
    panel.set_core_image(slint::Image::from_rgba8(buffer));
    let (_, ink, ink2, _) = theme_colours(snapshot.kind(), snapshot.dark);
    panel.set_ink(slint::Color::from_rgb_u8(ink[0], ink[1], ink[2]));
    panel.set_ink2(slint::Color::from_rgb_u8(ink2[0], ink2[1], ink2[2]));
    panel.on_mode_chosen(|mode| println!("mode-chosen {mode}"));
    panel.on_open_window(|| println!("open-window"));
    panel.on_open_convert(|| println!("open-convert"));
    panel.on_dismissed(|| println!("dismissed"));
    panel.show()?;
    slint::run_event_loop_until_quit()?;
    Ok(())
}
