//! Trial Slint shell on the Cino UI drawing core.
//! Slint owns the window, layout, text, input, focus and accessibility.
//! Everything visible behind the text comes from `draw::window::Painter`
//! on the graphics card, or from `draw::material::surface` on the CPU.
//! No core code is changed by this crate.

slint::include_modules!();

use cino_ui::draw::gpu::Card;
use cino_ui::draw::material::{ground, surface, Kind, Part, Surface, PAD};
use cino_ui::draw::window::{Ground, Item, Painter, What, Window};
use cino_ui::draw::Pixels;
use slint::{ComponentHandle, RenderingState};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

/// Reaction times in milliseconds: press, on, off, linger. Taken from
/// `themes/<id>/theme.json` as resolved in Cino UI `ui/theme-data.slint`
/// (Porcelain 60/190/170/420, Glass 90/300/220/420, Paper 110/0/240/420,
/// Ink 60/430/400/1300). The shell never invents its own times.
pub fn times_ms(kind: Kind) -> [u64; 4] {
    match kind {
        Kind::Glass => [90, 300, 220, 420],
        Kind::Paper => [110, 0, 240, 420],
        Kind::Ink => [60, 430, 400, 1300],
        _ => [60, 190, 170, 420],
    }
}

/// Accent (theme `fill`), ink, ink2 and sheet colours from
/// `themes/<id>/theme.json`, as RGB.
pub fn theme_colours(kind: Kind, dark: bool) -> ([u8; 3], [u8; 3], [u8; 3], [u8; 3]) {
    match (kind, dark) {
        (Kind::Glass, false) => ([10, 88, 216], [14, 22, 38], [43, 53, 71], [250, 251, 255]),
        (Kind::Glass, true) => ([85, 173, 255], [244, 247, 253], [219, 226, 238], [24, 29, 60]),
        (Kind::Paper, false) => ([178, 58, 34], [42, 28, 16], [102, 80, 57], [251, 244, 232]),
        (Kind::Paper, true) => ([240, 154, 85], [246, 234, 214], [196, 176, 151], [55, 30, 16]),
        (Kind::Ink, false) => ([21, 22, 26], [18, 19, 23], [83, 84, 90], [248, 248, 246]),
        (Kind::Ink, true) => ([238, 239, 242], [240, 240, 242], [169, 169, 176], [27, 27, 35]),
        (_, false) => ([22, 80, 184], [16, 26, 43], [76, 90, 112], [251, 252, 254]),
        (_, true) => ([47, 98, 196], [239, 243, 250], [169, 180, 198], [25, 33, 59]),
    }
}

fn corner(kind: Kind, card: bool) -> f32 {
    match (kind, card) {
        (Kind::Paper, true) => 5.0,
        (Kind::Paper, false) => 5.0,
        (Kind::Ink, true) => 0.0,
        (Kind::Ink, false) => 13.0,
        (_, true) => 18.0,
        (_, false) => 14.0,
    }
}

/// What the shell asks the core to draw, in one state snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellState {
    pub mode: i32,
    pub material: i32,
    pub dark: bool,
    /// 0 main, 1 shortcuts, 3 appearance (same numbering as EasyKey).
    pub page: i32,
    pub tray: bool,
    /// Animated numbers for the three mode keys: 0..1 each.
    pub on: [f32; 3],
    pub press: [f32; 3],
    pub glow: [f32; 3],
}

impl Default for ShellState {
    fn default() -> Self {
        Self { mode: 0, material: 0, dark: false, page: 0, tray: false, on: [1.0, 0.0, 0.0], press: [0.0; 3], glow: [0.0; 3] }
    }
}

impl ShellState {
    pub fn kind(&self) -> Kind {
        Kind::from_index(self.material)
    }
    fn surf(&self, part: Part, width: f32, height: f32, seed: u32) -> Surface {
        let kind = self.kind();
        let (accent, ..) = theme_colours(kind, self.dark);
        Surface {
            kind,
            part,
            width,
            height,
            radius: corner(kind, part == Part::Card),
            dark: self.dark,
            accent,
            on: 0.0,
            press: 0.0,
            glow: 0.0,
            touch: (width / 2.0, height / 2.0),
            seed,
        }
    }
    /// Scene stage for the mode: V all of it, EV half, E the bare material.
    /// `Surface::stage` in the core maps press>0.5 to 0, on>0.5 to 1, else 2.
    fn scene(&self) -> Surface {
        let mut s = self.surf(Part::Scene, 400.0, 104.0, 7);
        match self.mode {
            0 => s.on = 0.0,
            1 => s.on = 0.75,
            _ => s.press = 1.0,
        }
        s
    }
    /// Items from the lowest to the top, with their upper-left corners.
    pub fn items(&self) -> Vec<([f32; 2], Surface)> {
        if self.tray {
            let mut v = vec![([24.0, 24.0], self.surf(Part::Card, 320.0, 252.0, 1))];
            for i in 0..3 {
                let mut k = self.surf(Part::Key, 88.0, 56.0, 10 + i as u32);
                k.on = self.on[i];
                k.press = self.press[i];
                k.glow = self.glow[i];
                v.push(([40.0 + i as f32 * 96.0, 88.0], k));
            }
            v.push(([40.0, 160.0], self.surf(Part::Card, 288.0, 44.0, 20)));
            v.push(([40.0, 212.0], self.surf(Part::Card, 288.0, 44.0, 21)));
            return v;
        }
        let mut v = vec![([20.0, 404.0], self.scene())];
        if self.page == 0 {
            for i in 0..3 {
                let mut k = self.surf(Part::Key, 128.0, 56.0, 10 + i as u32);
                k.on = self.on[i];
                k.press = self.press[i];
                k.glow = self.glow[i];
                k.touch = (64.0, 28.0);
                v.push(([20.0 + i as f32 * 136.0, 64.0], k));
            }
            for r in 0..5 {
                v.push(([20.0, 128.0 + r as f32 * 52.0], self.surf(Part::Card, 400.0, 44.0, 20 + r as u32)));
            }
        } else {
            v.push(([20.0, 64.0], self.surf(Part::Card, 400.0, 324.0, 30)));
        }
        v
    }
}

/// The same window drawn on the CPU: `draw::material::surface` per item,
/// blended in order over the material ground, exactly the ground the GPU
/// painter lays first, so a CPU frame and a GPU frame share a background.
/// Straight-alpha blending.
pub fn render_cpu(state: &ShellState, scale: f32) -> Pixels {
    let (w, h) = if state.tray { (368.0, 300.0) } else { (440.0, 528.0) };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let mut out: Pixels = ground(state.kind(), w, h, state.dark, scale);
    debug_assert_eq!((out.width, out.height), (pw, ph));
    for (at, surf) in state.items() {
        let pic: Pixels = surface(&surf, scale);
        let ox = ((at[0] - PAD) * scale) as i32;
        let oy = ((at[1] - PAD) * scale) as i32;
        for y in 0..pic.height as i32 {
            for x in 0..pic.width as i32 {
                let (dx, dy) = (x + ox, y + oy);
                if dx < 0 || dy < 0 || dx >= pw as i32 || dy >= ph as i32 {
                    continue;
                }
                let s = pic.data[(y as u32 * pic.width + x as u32) as usize];
                let a = s[3] as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                let d = &mut out.data[(dy as u32 * pw + dx as u32) as usize];
                for c in 0..3 {
                    d[c] = (s[c] as f32 * a + d[c] as f32 * (1.0 - a)).round() as u8;
                }
                d[3] = 255;
            }
        }
    }
    out
}

/// Lit-key targets for a mode: V is 0, EV is 1, E is 2.
pub fn mode_on(mode: i32) -> [f32; 3] {
    let mut on = [0.0; 3];
    if (0..3).contains(&mode) {
        on[mode as usize] = 1.0;
    }
    on
}

/// Snap the lit key to the current mode, with no reaction left running.
/// Used at startup and for the static tray picture.
pub fn snap_on(state: &mut ShellState) {
    state.on = mode_on(state.mode);
    state.press = [0.0; 3];
    state.glow = [0.0; 3];
}

/// Start the touch reaction on one mode key.
pub fn press_key(state: &mut ShellState, index: usize) {
    if index < 3 {
        state.press[index] = 1.0;
        state.glow[index] = 1.0;
    }
}

/// Advance `on`/`press`/`glow` by one tick, using the current material's
/// theme times. Returns true when the lit key has settled on the mode.
/// This is the one animation rule shared by the standalone shell and by
/// EasyKey.exe, so both react with the same times for the same material.
pub fn step_animation(state: &mut ShellState, tick_ms: f32, reduced: bool) -> bool {
    let times = times_ms(state.kind());
    let mut settled = true;
    for i in 0..3 {
        let target = if state.mode == i as i32 { 1.0 } else { 0.0 };
        if reduced {
            state.on[i] = target;
        } else {
            let dur = if target > state.on[i] { times[1] } else { times[2] };
            let step = if dur == 0 { 1.0 } else { tick_ms / dur as f32 };
            state.on[i] += (target - state.on[i]).clamp(-step, step);
            if (state.on[i] - target).abs() > 0.001 {
                settled = false;
            }
        }
        let decay = tick_ms / 16.0;
        state.press[i] = (state.press[i] - 0.1 * decay).max(0.0);
        state.glow[i] = (state.glow[i] - 0.02 * decay).max(0.0);
    }
    if reduced {
        state.press = [0.0; 3];
        state.glow = [0.0; 3];
    }
    settled
}

/// Rows matching a search text, case-insensitive, on key or value.
pub fn filter_pairs(all: &[ShortcutPair], query: &str) -> Vec<ShortcutPair> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return all.to_vec();
    }
    all.iter()
        .filter(|p| p.key.to_lowercase().contains(&q) || p.value.to_lowercase().contains(&q))
        .cloned()
        .collect()
}

pub fn set_colours(ui: &SettingsWindow, state: &ShellState) {
    let (_, ink, ink2, _) = theme_colours(state.kind(), state.dark);
    ui.set_ink(slint::Color::from_rgb_u8(ink[0], ink[1], ink[2]));
    ui.set_ink2(slint::Color::from_rgb_u8(ink2[0], ink2[1], ink2[2]));
    ui.set_dark(state.dark);
}

pub fn pixels_to_image(pixels: &Pixels) -> slint::Image {
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(pixels.width, pixels.height);
    for (dst, src) in buffer.make_mut_slice().iter_mut().zip(pixels.data.iter()) {
        *dst = slint::Rgba8Pixel { r: src[0], g: src[1], b: src[2], a: src[3] };
    }
    slint::Image::from_rgba8(buffer)
}

/// GPU painter for one SettingsWindow, with CPU fallback and rest state.
///
/// Timing honesty: `started` must be the process-start instant held by the
/// caller. The first-frame line below fires in `BeforeRendering`, before
/// Slint composites and presents, and the first core image may be the CPU
/// fallback while the GPU painter is not ready yet; the first GPU image is
/// reported separately. Neither line is a presented-frame timestamp - an
/// external window/screenshot check is the presented-frame measure.
/// With `EK_TRIAL_FRAMES=1` every core-image paint is logged with its path.
#[derive(Clone)]
pub struct TrialPaint {
    painter: Rc<RefCell<Option<Painter>>>,
    pub dirty: Rc<Cell<bool>>,
    first: Rc<Cell<bool>>,
    first_gpu: Rc<Cell<bool>>,
    frames: Rc<Cell<u64>>,
    started: Instant,
    has_image: Rc<Cell<bool>>,
    gpu_waiting: Rc<Cell<bool>>,
    gpu_failed: Rc<Cell<bool>>,
    fallback_timer: Rc<RefCell<Option<slint::Timer>>>,
}

impl TrialPaint {
    pub fn new(started: Instant) -> Self {
        Self {
            painter: Rc::new(RefCell::new(None)),
            dirty: Rc::new(Cell::new(true)),
            first: Rc::new(Cell::new(true)),
            first_gpu: Rc::new(Cell::new(true)),
            frames: Rc::new(Cell::new(0)),
            started,
            has_image: Rc::new(Cell::new(false)),
            gpu_waiting: Rc::new(Cell::new(false)),
            gpu_failed: Rc::new(Cell::new(false)),
            fallback_timer: Rc::new(RefCell::new(None)),
        }
    }
    pub fn mark_dirty(&self) {
        self.dirty.set(true);
    }
    /// True while a GPU painter exists but its programs are not ready yet.
    pub fn waiting_for_gpu(&self) -> bool {
        self.gpu_waiting.get()
    }
    pub fn paint_now(&self, ui: &SettingsWindow, state: &Rc<RefCell<ShellState>>) {
        if !self.dirty.get() {
            return;
        }
        let snapshot = *state.borrow();
        let scale = ui.window().scale_factor();
        // Three paths, kept apart: no painter at all is a plain CPU frame;
        // a painter whose programs failed is a permanent CPU frame; a
        // painter that is still compiling must not lose `dirty`, or the
        // first frame stays a CPU picture until the next user input.
        enum Path {
            Cpu,
            Gpu(slint::Image),
            Waiting,
        }
        let path = {
            let mut guard = self.painter.borrow_mut();
            match guard.as_mut() {
                None => Path::Cpu,
                Some(_) if self.gpu_failed.get() => Path::Cpu,
                Some(p) => match p.ready(snapshot.kind()) {
                    None => Path::Waiting,
                    Some(false) => {
                        self.gpu_failed.set(true);
                        Path::Cpu
                    }
                    Some(true) => {
                        let items: Vec<Item> = snapshot.items().iter().map(|(at, s)| Item { at: *at, alpha: 1.0, what: What::Surface(*s) }).collect();
                        let ground = if snapshot.kind() == Kind::Glass && std::env::var_os("EK_NO_TRANSPARENCY").is_none() {
                            Ground::Clear(0.5)
                        } else {
                            Ground::Solid
                        };
                        let win = Window { kind: snapshot.kind(), dark: snapshot.dark, width: if snapshot.tray { 368.0 } else { 440.0 }, height: if snapshot.tray { 300.0 } else { 528.0 }, scale, ground, items: &items };
                        match p.draw(&win).and_then(|t| slint::Image::try_from(t).ok()) {
                            Some(image) => Path::Gpu(image),
                            None => Path::Cpu,
                        }
                    }
                },
            }
        };
        if matches!(path, Path::Waiting) {
            self.gpu_waiting.set(true);
            if self.has_image.get() {
                // A CPU frame is already on screen with the same ground;
                // ask for the next frame so `ready` is polled again, but
                // do not repaint or count frames while waiting.
                ui.window().request_redraw();
                return;
            }
            // First frame: fall through and show the CPU picture once,
            // keeping `dirty` set so the GPU frame follows on its own.
        } else {
            self.gpu_waiting.set(false);
        }
        let via_gpu = matches!(path, Path::Gpu(_));
        let waiting = matches!(path, Path::Waiting);
        let image = match path {
            Path::Gpu(image) => image,
            _ => pixels_to_image(&render_cpu(&snapshot, scale)),
        };
        ui.set_core_image(image);
        self.has_image.set(true);
        if !waiting {
            self.dirty.set(false);
        }
        ui.window().request_redraw();
        let at_ms = self.started.elapsed().as_millis();
        let n = self.frames.get() + 1;
        self.frames.set(n);
        if std::env::var_os("EK_TRIAL_FRAMES").is_some() {
            println!("easykey-ui-slint: frame {n} at {at_ms} ms via {}", if via_gpu { "gpu" } else { "cpu-fallback" });
        }
        if via_gpu && self.first_gpu.replace(false) {
            println!("easykey-ui-slint: first GPU core image at BeforeRendering after {at_ms} ms (not presented)");
        }
        if self.first.replace(false) {
            println!(
                "easykey-ui-slint: first core image ({}) at BeforeRendering after {at_ms} ms (not presented)",
                if via_gpu { "gpu" } else { "cpu-fallback" }
            );
        }
    }
    pub fn attach(&self, ui: &SettingsWindow, state: &Rc<RefCell<ShellState>>) {
        let weak = ui.as_weak();
        let (me, st) = (self.clone(), state.clone());
        let result = ui.window().set_rendering_notifier(move |rendering_state, api| {
            let Some(ui) = weak.upgrade() else { return };
            match rendering_state {
                RenderingState::RenderingSetup => {
                    if let slint::GraphicsAPI::WGPU30 { device, queue, .. } = api {
                        me.gpu_failed.set(false);
                        me.gpu_waiting.set(false);
                        *me.painter.borrow_mut() = Some(Painter::on(Card { device: device.clone(), queue: queue.clone() }));
                    }
                }
                RenderingState::BeforeRendering => me.paint_now(&ui, &st),
                RenderingState::RenderingTeardown => *me.painter.borrow_mut() = None,
                _ => {}
            }
        });
        if result.is_err() {
            // The software renderer has no rendering notifier: it reports
            // `Unsupported` and nothing would ever call `paint_now` again
            // after the first frame. Poll `dirty` instead; `paint_now`
            // returns at once when nothing changed, so at rest this timer
            // paints nothing and counts no frames.
            let weak = ui.as_weak();
            let (me, st) = (self.clone(), state.clone());
            let timer = slint::Timer::default();
            timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(16), move || {
                let Some(ui) = weak.upgrade() else { return };
                me.paint_now(&ui, &st);
            });
            *self.fallback_timer.borrow_mut() = Some(timer);
            if std::env::var_os("EK_TRIAL_FRAMES").is_some() {
                println!("easykey-ui-slint: rendering notifier unsupported, CPU repaint timer started");
            }
        }
    }
}

/// Write a CPU render as PNG, for side-by-side checks against the core.
pub fn write_png(pixels: &Pixels, path: &std::path::Path) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), pixels.width, pixels.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(std::io::Error::other)?;
    let flat: Vec<u8> = pixels.data.iter().flatten().copied().collect();
    writer.write_image_data(&flat).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_stage_follows_mode() {
        let mut s = ShellState::default();
        assert_eq!(s.scene().on, 0.0);
        s.mode = 1;
        assert!(s.scene().on > 0.5);
        s.mode = 2;
        assert!(s.scene().press > 0.5);
    }

    #[test]
    fn four_materials_have_theme_times() {
        assert_eq!(times_ms(Kind::Glass), [90, 300, 220, 420]);
        assert_eq!(times_ms(Kind::Paper)[1], 0);
        assert_eq!(times_ms(Kind::Ink)[3], 1300);
    }

    #[test]
    fn search_filters_on_key_and_value() {
        let all = vec![
            ShortcutPair { key: "vn".into(), value: "Việt Nam".into() },
            ShortcutPair { key: "ek".into(), value: "EasyKey".into() },
        ];
        assert_eq!(filter_pairs(&all, "VN").len(), 1);
        assert_eq!(filter_pairs(&all, "easy").len(), 1);
        assert_eq!(filter_pairs(&all, "").len(), 2);
        assert_eq!(filter_pairs(&all, "zzz").len(), 0);
    }

    #[test]
    fn animation_uses_each_materials_theme_times() {
        // Ink turns a key on over 430 ms, Porcelain over 190 ms: one 16 ms
        // tick must move Ink less, and both must settle on the mode.
        let mut ink = ShellState { material: 3, mode: 2, ..ShellState::default() };
        assert!(!step_animation(&mut ink, 16.0, false));
        let ink_step = ink.on[2];
        let mut porcelain = ShellState { material: 0, mode: 2, ..ShellState::default() };
        assert!(!step_animation(&mut porcelain, 16.0, false));
        assert!(ink_step < porcelain.on[2], "{ink_step} vs {}", porcelain.on[2]);
        for _ in 0..60 {
            if step_animation(&mut ink, 16.0, false) {
                break;
            }
        }
        assert_eq!(ink.on, [0.0, 0.0, 1.0]);
        // Paper has a zero on-time: it snaps in one tick.
        let mut paper = ShellState { material: 2, mode: 1, ..ShellState::default() };
        step_animation(&mut paper, 16.0, false);
        assert_eq!(paper.on[1], 1.0);
        // Reduced motion snaps and clears the reaction.
        let mut glass = ShellState { material: 1, mode: 1, ..ShellState::default() };
        press_key(&mut glass, 1);
        assert!(step_animation(&mut glass, 16.0, true));
        assert_eq!(glass.on, [0.0, 1.0, 0.0]);
        assert_eq!(glass.press, [0.0; 3]);
    }

    #[test]
    fn snap_on_lights_the_key_of_the_mode() {
        let mut s = ShellState { mode: 2, ..ShellState::default() };
        snap_on(&mut s);
        assert_eq!(s.on, [0.0, 0.0, 1.0]);
        s.mode = 7;
        snap_on(&mut s);
        assert_eq!(s.on, [0.0; 3]);
    }

    #[test]
    fn cpu_render_changes_with_mode_material_dark_and_page() {
        let base = render_cpu(&ShellState::default(), 1.0);
        let changed = |s: ShellState| render_cpu(&s, 1.0).data != base.data;
        assert!(changed(ShellState { mode: 2, on: [0.0, 0.0, 1.0], ..ShellState::default() }));
        assert!(changed(ShellState { material: 3, ..ShellState::default() }));
        assert!(changed(ShellState { dark: true, ..ShellState::default() }));
        assert!(changed(ShellState { page: 3, ..ShellState::default() }));
    }

    #[test]
    fn cpu_ground_is_the_material_ground_the_gpu_lays_first() {
        for material in 0..4 {
            for dark in [false, true] {
                let s = ShellState { material, dark, ..ShellState::default() };
                let cpu = render_cpu(&s, 1.0);
                let base: Pixels = ground(s.kind(), 440.0, 528.0, dark, 1.0);
                // The window corner carries no item, so it is pure ground.
                assert_eq!(cpu.data[0], base.data[0], "material {material} dark {dark}");
            }
        }
    }

    #[test]
    fn cpu_render_has_window_size_and_nonempty_scene() {
        let s = ShellState { material: 1, ..ShellState::default() };
        let p = render_cpu(&s, 1.0);
        assert_eq!((p.width, p.height), (440, 528));
        assert!(p.data.iter().any(|px| px[3] == 255 && px[0] != 250));
    }
}
