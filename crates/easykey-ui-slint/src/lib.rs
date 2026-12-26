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

/// Whether Windows asks for solid surfaces instead of transparency:
/// the trial override `EK_NO_TRANSPARENCY=1`, Windows transparency effects
/// off, or High Contrast on. Off Windows only the override counts.
pub fn transparency_reduced() -> bool {
    if std::env::var_os("EK_NO_TRANSPARENCY").is_some() {
        return true;
    }
    #[cfg(windows)]
    {
        cino_ui::windows::should_reduce_transparency()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// The ground the GPU painter lays under a window: Glass shows the
/// desktop (`Clear`) only while Windows allows transparency; with
/// transparency off Glass is a solid ground like every other material.
pub fn glass_ground(state: &ShellState) -> Ground {
    if state.kind() == Kind::Glass && !transparency_reduced() {
        Ground::Clear(0.5)
    } else {
        Ground::Solid
    }
}

/// WCAG contrast ratio between two sRGB colours (1.0 to 21.0).
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    fn lum(c: [u8; 3]) -> f32 {
        let f = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    }
    let (hi, lo) = if lum(a) >= lum(b) { (lum(a), lum(b)) } else { (lum(b), lum(a)) };
    (hi + 0.05) / (lo + 0.05)
}

/// The fill of a selected (lit) key. White text sits on it, so the theme
/// accent is darkened until white on the fill reaches 4.5:1
/// (UX-CONTRAST-01); accents that already pass keep their exact colour.
/// In High Contrast the Windows highlight colour is the fill instead.
pub fn selected_fill(kind: Kind, dark: bool, high_contrast: bool, highlight: [u8; 3]) -> [u8; 3] {
    if high_contrast && highlight != [0; 3] {
        return highlight;
    }
    let (accent, ..) = theme_colours(kind, dark);
    let mut fill = accent;
    // Darken in small steps. The core lightens the centre of a lit key
    // (Paper mixes the accent into its light base, Glass glows), so the
    // raw fill aims well past the 4.5 floor; the rendered centre is
    // sampled in the tests and must still reach 4.5:1.
    let target = if kind == Kind::Paper { 16.0 } else { 7.0 };
    for step in 0..=20 {
        let t = 1.0 - step as f32 * 0.05;
        fill = accent.map(|v| (v as f32 * t).round() as u8);
        if contrast_ratio([255, 255, 255], fill) >= target {
            break;
        }
    }
    fill
}

/// The colour the centre of a lit key actually shows. Every material
/// except Ink paints the (darkened) accent there; Ink ignores the
/// accent in the core (`(Kind::Ink, Part::Key)` paints fixed ink on
/// fixed paper), so its lit key is near-black in light mode and
/// near-white in dark mode whatever accent it is given.
pub fn selected_key_fill(kind: Kind, dark: bool, high_contrast: bool, highlight: [u8; 3]) -> [u8; 3] {
    if high_contrast && highlight != [0; 3] {
        return highlight;
    }
    match (kind, dark) {
        (Kind::Ink, true) => [237, 238, 241],
        (Kind::Ink, false) => [19, 20, 24],
        _ => selected_fill(kind, dark, high_contrast, highlight),
    }
}

/// White or near-black, whichever reads on the lit key of this
/// material: white everywhere except on Ink's light lit key in dark
/// mode, where the core leaves no way to darken the key itself.
pub fn selected_text_for(kind: Kind, dark: bool, high_contrast: bool, highlight_text: [u8; 3]) -> [u8; 3] {
    if high_contrast && highlight_text != [0; 3] {
        return highlight_text;
    }
    let fill = selected_key_fill(kind, dark, high_contrast, [0; 3]);
    let white = contrast_ratio([255, 255, 255], fill);
    let black = contrast_ratio([10, 10, 12], fill);
    if white >= black { [255, 255, 255] } else { [10, 10, 12] }
}

/// The text colour on a selected key: the High Contrast highlight text
/// in High Contrast, white otherwise (on the darkened fill above).
pub fn selected_text(high_contrast: bool, highlight_text: [u8; 3]) -> [u8; 3] {
    if high_contrast && highlight_text != [0; 3] {
        highlight_text
    } else {
        [255, 255, 255]
    }
}

/// Windows accessibility settings this shell follows, as plain RGB so
/// the state stays `Copy`. Read from Windows on Windows; the `EK_*`
/// overrides exist so a bench or test machine can force each one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OsPrefs {
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub text_scale: f32,
    pub window: [u8; 3],
    pub window_text: [u8; 3],
    pub gray_text: [u8; 3],
    pub highlight: [u8; 3],
    pub highlight_text: [u8; 3],
    pub button_face: [u8; 3],
    pub button_text: [u8; 3],
}

impl Default for OsPrefs {
    fn default() -> Self {
        Self {
            high_contrast: false,
            reduced_motion: false,
            text_scale: 1.0,
            window: [0; 3],
            window_text: [0; 3],
            gray_text: [0; 3],
            highlight: [0; 3],
            highlight_text: [0; 3],
            button_face: [0; 3],
            button_text: [0; 3],
        }
    }
}

pub fn os_prefs() -> OsPrefs {
    let mut prefs = OsPrefs::default();
    #[cfg(windows)]
    {
        let os = cino_ui::accessibility::os_settings();
        prefs.reduced_motion = os.reduced_motion;
        prefs.text_scale = os.text_scale;
        if let Some(p) = os.contrast {
            let rgb = |c: slint::Color| [c.red(), c.green(), c.blue()];
            prefs.high_contrast = true;
            prefs.window = rgb(p.window);
            prefs.window_text = rgb(p.window_text);
            prefs.gray_text = rgb(p.gray_text);
            prefs.highlight = rgb(p.highlight);
            prefs.highlight_text = rgb(p.highlight_text);
            prefs.button_face = rgb(p.button_face);
            prefs.button_text = rgb(p.button_text);
        }
    }
    if std::env::var_os("EK_REDUCED_MOTION").is_some() {
        prefs.reduced_motion = true;
    }
    if std::env::var_os("EK_HIGH_CONTRAST").is_some() {
        // Windows 11 "Aquatic", so tests can force High Contrast anywhere.
        prefs.high_contrast = true;
        prefs.window = [0x20, 0x20, 0x20];
        prefs.window_text = [0xff, 0xff, 0xff];
        prefs.gray_text = [0xa6, 0xa6, 0xa6];
        prefs.highlight = [0x8e, 0xe3, 0xf0];
        prefs.highlight_text = [0x26, 0x3b, 0x50];
        prefs.button_face = [0x20, 0x20, 0x20];
        prefs.button_text = [0xff, 0xff, 0xff];
    }
    if let Some(v) = std::env::var("EK_TEXT_SCALE").ok().and_then(|v| v.parse::<f32>().ok()) {
        if (1.0..=2.25).contains(&v) {
            prefs.text_scale = v;
        }
    }
    prefs
}

/// True when motion must jump to its final state: the trial override
/// or Windows "Animation effects" off (UX-MOTION-01).
pub fn reduced_motion() -> bool {
    os_prefs().reduced_motion
}

/// Windows "Text size" as a scale (1.0 at 100%, 1.5 at 150%). 1.0 off
/// Windows or when the setting is absent.
pub fn windows_text_scale() -> f32 {
    #[cfg(windows)]
    {
        cino_ui::windows::text_scale_factor()
    }
    #[cfg(not(windows))]
    {
        1.0
    }
}

/// Give the window the DWM backdrop its material needs: `ClearGlass`
/// while Glass may show the desktop, none (solid) otherwise. Without
/// this the `Clear` ground has no see-through window to show through.
/// No-op off Windows.
pub fn apply_glass_backdrop(ui: &SettingsWindow, state: &ShellState) {
    #[cfg(windows)]
    {
        use cino_ui::windows::{set_window_backdrop, BackdropMode};
        let clear = state.kind() == Kind::Glass && !transparency_reduced();
        let mode = if clear { BackdropMode::ClearGlass } else { BackdropMode::None };
        let _ = set_window_backdrop(ui.window(), mode, state.dark);
    }
    #[cfg(not(windows))]
    {
        let _ = (ui, state);
    }
}

/// What the shell asks the core to draw, in one state snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellState {
    pub mode: i32,
    pub material: i32,
    pub dark: bool,
    /// Trial colour numbering: 0 light, 1 dark, 2 automatic.
    pub color_mode: i32,
    /// Trial language numbering: 0 Vietnamese, 1 English.
    pub ui_language: i32,
    /// Windows text scale the layout was built for (1.0 = 100%).
    pub text_scale: f32,
    /// 0 main, 1 shortcuts, 3 appearance (same numbering as EasyKey).
    pub page: i32,
    /// Shortcut rows shown on page 1, for its per-row core-drawn keys.
    pub shortcut_rows: i32,
    pub tray: bool,
    /// Animated numbers for the three mode keys: 0..1 each.
    pub on: [f32; 3],
    pub press: [f32; 3],
    pub glow: [f32; 3],
    /// Touch reaction for the five settings rows (UX-STATE-01): press and
    /// glow per row, stepped by `step_animation` like the mode keys. The
    /// tray panel reuses rows 0..2 for its two rows.
    pub row_press: [f32; 5],
    pub row_glow: [f32; 5],
    /// Windows High Contrast is on, with its colours as RGB.
    pub high_contrast: bool,
    pub hc_highlight: [u8; 3],
    pub hc_highlight_text: [u8; 3],
    pub hc_text: [u8; 3],
    pub hc_gray: [u8; 3],
}

impl Default for ShellState {
    fn default() -> Self {
        Self { mode: 0, material: 0, dark: false, color_mode: 0, ui_language: 0, text_scale: 1.0, page: 0, shortcut_rows: 0, tray: false, on: [1.0, 0.0, 0.0], press: [0.0; 3], glow: [0.0; 3], row_press: [0.0; 5], row_glow: [0.0; 5], high_contrast: false, hc_highlight: [0; 3], hc_highlight_text: [0; 3], hc_text: [0; 3], hc_gray: [0; 3] }
    }
}

/// Follow the Windows accessibility settings in `state`: text scale,
/// High Contrast colours. Called at startup and on every paint, so a
/// setting changed while the shell runs is picked up at the next frame.
pub fn apply_os_prefs(state: &mut ShellState) {
    let prefs = os_prefs();
    state.text_scale = prefs.text_scale;
    state.high_contrast = prefs.high_contrast;
    state.hc_highlight = prefs.highlight;
    state.hc_highlight_text = prefs.highlight_text;
    state.hc_text = prefs.window_text;
    state.hc_gray = prefs.gray_text;
}

impl ShellState {
    pub fn kind(&self) -> Kind {
        Kind::from_index(self.material)
    }
    fn surf(&self, part: Part, width: f32, height: f32, seed: u32) -> Surface {
        let kind = self.kind();
        let (theme_accent, ..) = theme_colours(kind, self.dark);
        // A lit key carries white (or highlight) text: its fill is the
        // contrast-checked colour, not the raw theme accent.
        let accent = if part == Part::Key {
            selected_fill(kind, self.dark, self.high_contrast, self.hc_highlight)
        } else {
            theme_accent
        };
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
            for (r, y) in [160.0, 212.0].iter().enumerate() {
                // A pressed row sinks to a Well: Paper's card ignores
                // press/glow/on, so the part change is its reaction.
                let part = if self.row_press[r] > 0.001 { Part::Well } else { Part::Card };
                let mut row = self.surf(part, 288.0, 44.0, 20 + r as u32);
                // `on` carries the spread from the touch: Paper's card
                // ignores press/glow, so the spread is what shows there.
                row.on = self.row_press[r];
                row.press = self.row_press[r];
                row.glow = self.row_glow[r];
                row.touch = (144.0, 22.0);
                v.push(([40.0, *y], row));
            }
            return v;
        }
        let mut v = vec![([20.0, 404.0], self.scene())];
        if self.page == 3 {
            v.push(([20.0, 64.0], self.surf(Part::Card, 400.0, 324.0, 30)));
            // One core-drawn key behind every appearance choice, at the
            // positions `app.slint` lays the labels out: section label,
            // then a 36 px row, 8 px gaps. The label height follows the
            // Windows text scale on both sides of this contract.
            let label_h = 22.0 * self.text_scale.max(1.0);
            let mat_y = 64.0 + label_h + 8.0;
            let col_y = mat_y + 36.0 + 8.0 + label_h + 8.0;
            let lang_y = col_y + 36.0 + 8.0 + label_h + 8.0;
            // Inner padding inside the card, like the text rows on the
            // other pages: card at x=20, choices start 16 px inside it.
            for i in 0..4 {
                let mut k = self.surf(Part::Key, 86.0, 36.0, 40 + i as u32);
                k.on = if self.material == i { 1.0 } else { 0.0 };
                v.push(([36.0 + i as f32 * 94.0, mat_y], k));
            }
            for i in 0..3 {
                let mut k = self.surf(Part::Key, 117.0, 36.0, 50 + i as u32);
                k.on = if self.color_mode == i { 1.0 } else { 0.0 };
                v.push(([36.0 + i as f32 * 125.0, col_y], k));
            }
            for i in 0..2 {
                let mut k = self.surf(Part::Key, 180.0, 36.0, 60 + i as u32);
                k.on = if self.ui_language == i { 1.0 } else { 0.0 };
                v.push(([36.0 + i as f32 * 188.0, lang_y], k));
            }
            return v;
        }
        if self.page == 1 {
            v.push(([20.0, 64.0], self.surf(Part::Card, 400.0, 324.0, 30)));
            // Inputs are core-drawn wells, actions core-drawn keys, at
            // the positions app.slint lays them out: search, then the
            // key/value/add row, then one edit/delete pair per row.
            v.push(([20.0, 64.0], self.surf(Part::Well, 400.0, 32.0, 70)));
            v.push(([20.0, 104.0], self.surf(Part::Well, 160.0, 32.0, 71)));
            v.push(([188.0, 104.0], self.surf(Part::Well, 160.0, 32.0, 72)));
            v.push(([356.0, 104.0], self.surf(Part::Key, 64.0, 32.0, 73)));
            for r in 0..self.shortcut_rows.max(0) {
                let y = 144.0 + r as f32 * 36.0;
                if y + 36.0 > 388.0 { break; }
                v.push(([302.0, y], self.surf(Part::Key, 52.0, 36.0, 80 + r as u32 * 2)));
                v.push(([362.0, y], self.surf(Part::Key, 52.0, 36.0, 81 + r as u32 * 2)));
            }
            return v;
        }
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
                let part = if self.row_press[r] > 0.001 { Part::Well } else { Part::Card };
                let mut row = self.surf(part, 400.0, 44.0, 20 + r as u32);
                row.on = self.row_press[r];
                row.press = self.row_press[r];
                row.glow = self.row_glow[r];
                row.touch = (200.0, 22.0);
                v.push(([20.0, 128.0 + r as f32 * 52.0], row));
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
    // The tray panel has no ground of its own: outside its card the
    // picture stays transparent, so the window shows no solid border.
    let mut out: Pixels = if state.tray {
        Pixels { width: pw, height: ph, data: vec![[0; 4]; (pw * ph) as usize] }
    } else {
        ground(state.kind(), w, h, state.dark, scale)
    };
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
                let da = d[3] as f32 / 255.0;
                let out_a = a + da * (1.0 - a);
                for c in 0..3 {
                    d[c] = if out_a > 0.0 {
                        ((s[c] as f32 * a + d[c] as f32 * da * (1.0 - a)) / out_a).round() as u8
                    } else {
                        0
                    };
                }
                d[3] = (out_a * 255.0).round() as u8;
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

/// Start the touch reaction on one settings row (0..5 on the main page,
/// 0..2 on the tray panel). Out-of-range rows do nothing.
pub fn press_row(state: &mut ShellState, index: usize) {
    if index < state.row_press.len() {
        state.row_press[index] = 1.0;
        state.row_glow[index] = 1.0;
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
    // Rows react with the same decay as the mode keys; the reaction is
    // still running (not settled) while any row press/glow is visible.
    let decay = tick_ms / 16.0;
    for i in 0..state.row_press.len() {
        if reduced {
            state.row_press[i] = 0.0;
            state.row_glow[i] = 0.0;
        } else {
            state.row_press[i] = (state.row_press[i] - 0.1 * decay).max(0.0);
            state.row_glow[i] = (state.row_glow[i] - 0.02 * decay).max(0.0);
            if state.row_press[i] > 0.001 || state.row_glow[i] > 0.001 {
                settled = false;
            }
        }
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
    // High Contrast replaces the theme text colours with the Windows
    // contrast theme's, and the selected-key text with its highlight text.
    let ink = if state.high_contrast && state.hc_text != [0; 3] { state.hc_text } else { ink };
    let ink2 = if state.high_contrast && state.hc_gray != [0; 3] { state.hc_gray } else { ink2 };
    let on = selected_text_for(state.kind(), state.dark, state.high_contrast, state.hc_highlight_text);
    ui.set_ink(slint::Color::from_rgb_u8(ink[0], ink[1], ink[2]));
    ui.set_ink2(slint::Color::from_rgb_u8(ink2[0], ink2[1], ink2[2]));
    ui.set_on_ink(slint::Color::from_rgb_u8(on[0], on[1], on[2]));
    ui.set_dark(state.dark);
    ui.set_text_scale(state.text_scale);
}

pub fn set_tray_colours(ui: &TrayWindow, state: &ShellState) {
    let (_, ink, ink2, _) = theme_colours(state.kind(), state.dark);
    let ink = if state.high_contrast && state.hc_text != [0; 3] { state.hc_text } else { ink };
    let ink2 = if state.high_contrast && state.hc_gray != [0; 3] { state.hc_gray } else { ink2 };
    let on = selected_text_for(state.kind(), state.dark, state.high_contrast, state.hc_highlight_text);
    ui.set_ink(slint::Color::from_rgb_u8(ink[0], ink[1], ink[2]));
    ui.set_ink2(slint::Color::from_rgb_u8(ink2[0], ink2[1], ink2[2]));
    ui.set_on_ink(slint::Color::from_rgb_u8(on[0], on[1], on[2]));
}

pub fn pixels_to_image(pixels: &Pixels) -> slint::Image {
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(pixels.width, pixels.height);
    for (dst, src) in buffer.make_mut_slice().iter_mut().zip(pixels.data.iter()) {
        *dst = slint::Rgba8Pixel { r: src[0], g: src[1], b: src[2], a: src[3] };
    }
    slint::Image::from_rgba8(buffer)
}

/// Whether the 16 ms CPU-fallback timer may run: only while the window
/// is visible and there is something to paint (a dirty frame, or a GPU
/// painter still being waited on). Hidden or settled means the timer
/// stops; `TrialPaint::mark_dirty` starts it again on the next change.
pub fn cpu_timer_should_run(visible: bool, dirty: bool, waiting_for_gpu: bool) -> bool {
    visible && (dirty || waiting_for_gpu)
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
    fallback_timer: Rc<RefCell<Option<Rc<slint::Timer>>>>,
    fallback_tick: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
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
            fallback_tick: Rc::new(RefCell::new(None)),
        }
    }
    pub fn mark_dirty(&self) {
        self.dirty.set(true);
        // Restart the CPU-fallback timer if it stopped at rest or while
        // hidden; on the GPU path there is no fallback timer to start.
        if let (Some(timer), Some(tick)) =
            (self.fallback_timer.borrow().clone(), self.fallback_tick.borrow().clone())
        {
            if !timer.running() {
                timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(16), move || tick());
            }
        }
    }
    /// True while the CPU-fallback timer is running (test/bench evidence).
    pub fn fallback_running(&self) -> bool {
        self.fallback_timer.borrow().as_ref().is_some_and(|t| t.running())
    }
    /// True while a GPU painter exists but its programs are not ready yet.
    pub fn waiting_for_gpu(&self) -> bool {
        self.gpu_waiting.get()
    }
    pub fn paint_now(&self, ui: &SettingsWindow, state: &Rc<RefCell<ShellState>>) {
        if !self.dirty.get() {
            return;
        }
        apply_os_prefs(&mut state.borrow_mut());
        let snapshot = *state.borrow();
        set_colours(ui, &snapshot);
        // The DWM backdrop follows the material here, at paint time:
        // right after `show()` the win32 window may not exist yet, but
        // by the first paint it does, and every material change paints.
        apply_glass_backdrop(ui, &snapshot);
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
                        let ground = glass_ground(&snapshot);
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
            // after the first frame. Poll `dirty` instead, but stop the
            // 16 ms timer when the window is hidden or nothing changed
            // (`cpu_timer_should_run`); `mark_dirty` restarts it.
            let weak = ui.as_weak();
            let (me, st) = (self.clone(), state.clone());
            let timer = Rc::new(slint::Timer::default());
            let tick_timer = timer.clone();
            let tick: Rc<dyn Fn()> = Rc::new(move || {
                let Some(ui) = weak.upgrade() else {
                    tick_timer.stop();
                    return;
                };
                if !cpu_timer_should_run(ui.window().is_visible(), me.dirty.get(), me.gpu_waiting.get()) {
                    tick_timer.stop();
                    return;
                }
                me.paint_now(&ui, &st);
            });
            *self.fallback_tick.borrow_mut() = Some(tick.clone());
            timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(16), move || tick());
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
            ShortcutPair { key: "vn".into(), value: "Viá»‡t Nam".into() },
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
    fn appearance_page_draws_one_core_key_per_choice() {
        // 9 choices: 4 materials, 3 colour modes, 2 languages. Scene and
        // the page card come first; every key after them is lit exactly
        // when its choice is the stored one.
        let s = ShellState { page: 3, material: 1, color_mode: 2, ui_language: 1, ..ShellState::default() };
        let items = s.items();
        let keys: Vec<&Surface> = items[2..].iter().map(|(_, surf)| surf).collect();
        assert_eq!(keys.len(), 9);
        let lit: Vec<f32> = keys.iter().map(|k| k.on).collect();
        assert_eq!(lit, [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0]);
        // Rows follow the label/choice layout at the stored text scale,
        // and the last row ends above the scene at y=404.
        let scaled = ShellState { page: 3, text_scale: 1.5, ..s };
        let rows = |st: &ShellState| -> Vec<f32> {
            let mut ys: Vec<f32> = st.items()[2..].iter().map(|(at, _)| at[1]).collect();
            ys.dedup();
            ys
        };
        assert_eq!(rows(&s), [94.0, 168.0, 242.0]);
        assert_eq!(rows(&scaled), [105.0, 190.0, 275.0]);
        assert!(rows(&scaled).last().unwrap() + 36.0 < 404.0);
    }

    #[test]
    fn shortcuts_page_draws_wells_for_inputs_and_keys_for_actions() {
        let s = ShellState { page: 1, shortcut_rows: 2, ..ShellState::default() };
        let items = s.items();
        let parts: Vec<Part> = items.iter().map(|(_, surf)| surf.part).collect();
        assert_eq!(parts.iter().filter(|p| **p == Part::Well).count(), 3, "{parts:?}");
        // Add plus edit/delete for both rows.
        assert_eq!(parts.iter().filter(|p| **p == Part::Key).count(), 5, "{parts:?}");
        let at: Vec<[f32; 2]> = items.iter().map(|(at, _)| *at).collect();
        assert!(at.contains(&[356.0, 104.0]), "add key at {at:?}");
        assert!(at.contains(&[302.0, 144.0]) && at.contains(&[362.0, 180.0]), "row keys at {at:?}");
    }

    #[test]
    fn appearance_choices_sit_inside_the_card_with_padding() {
        let s = ShellState { page: 3, ..ShellState::default() };
        let items = s.items();
        // Card spans 20..420; every choice key starts at least 16 px in
        // and ends at least 16 px before the card's right edge.
        for (at, surf) in &items[2..] {
            assert!(at[0] >= 36.0, "key at {at:?} flush with card edge");
            assert!(at[0] + surf.width <= 404.0, "key at {at:?} w {} overruns", surf.width);
        }
    }

    #[test]
    fn tray_picture_is_transparent_outside_its_card_and_scales() {
        let s = ShellState { tray: true, ..ShellState::default() };
        for (scale, want) in [(1.0, (368, 300)), (1.25, (460, 375)), (1.5, (552, 450)), (2.0, (736, 600))] {
            let p = render_cpu(&s, scale);
            assert_eq!((p.width, p.height), want, "scale {scale}");
            assert_eq!(p.data[0], [0, 0, 0, 0], "corner must stay clear at scale {scale}");
            // The card centre is drawn and opaque.
            let centre = p.data[(150.0 * scale) as usize * p.width as usize + (184.0 * scale) as usize];
            assert_eq!(centre[3], 255, "scale {scale}");
        }
    }

    #[test]
    fn glass_ground_is_solid_for_other_materials() {
        for material in [0, 2, 3] {
            let s = ShellState { material, ..ShellState::default() };
            assert_eq!(glass_ground(&s), Ground::Solid, "material {material}");
        }
    }

    #[test]
    fn selected_key_white_text_reaches_4_5_in_every_material() {
        // UX-CONTRAST-01: sample the solid centre of the lit mode key in
        // the CPU render (the same surface the GPU draws), white on it.
        for material in 0..4 {
            for dark in [false, true] {
                let s = ShellState { material, dark, mode: 0, on: [1.0, 0.0, 0.0], ..ShellState::default() };
                let p = render_cpu(&s, 1.0);
                let px = p.data[92 * p.width as usize + 84];
                let fill = [px[0], px[1], px[2]];
                let text = selected_text_for(s.kind(), dark, false, [0; 3]);
                let ratio = contrast_ratio(text, fill);
                assert!(ratio >= 4.5, "material {material} dark {dark}: {text:?} on {fill:?} = {ratio:.2}:1");
                // White specifically, on the materials whose lit key
                // takes the accent (Glass, Paper, Porcelain): the raw
                // fill is checked too, so a GPU centre close to the
                // accent cannot fall below the floor.
                if s.kind() != Kind::Ink {
                    assert_eq!(text, [255, 255, 255], "material {material} dark {dark}");
                    assert!(contrast_ratio([255, 255, 255], selected_fill(s.kind(), dark, false, [0; 3])) >= 4.5);
                    assert!(contrast_ratio([255, 255, 255], fill) >= 4.5, "material {material} dark {dark}: white on rendered {fill:?}");
                }
            }
        }
    }

    #[test]
    fn high_contrast_uses_the_windows_highlight_pair() {
        let mut s = ShellState { material: 3, dark: true, ..ShellState::default() };
        apply_os_prefs(&mut s);
        // No override in the test environment: HC only when forced.
        std::env::set_var("EK_HIGH_CONTRAST", "1");
        apply_os_prefs(&mut s);
        std::env::remove_var("EK_HIGH_CONTRAST");
        assert!(s.high_contrast);
        let fill = selected_fill(s.kind(), s.dark, s.high_contrast, s.hc_highlight);
        assert_eq!(fill, [0x8e, 0xe3, 0xf0]);
        let text = selected_text(s.high_contrast, s.hc_highlight_text);
        assert!(contrast_ratio(text, fill) >= 4.5, "{}:1", contrast_ratio(text, fill));
        // Glass and Paper dark accents no longer carry white below 4.5:1;
        // Ink's lit key is light by core design, so its text is near-black.
        assert!(contrast_ratio([255, 255, 255], selected_fill(Kind::Glass, true, false, [0; 3])) >= 4.5);
        assert!(contrast_ratio([255, 255, 255], selected_fill(Kind::Paper, true, false, [0; 3])) >= 4.5);
        assert_eq!(selected_text_for(Kind::Ink, true, false, [0; 3]), [10, 10, 12]);
        assert!(contrast_ratio([10, 10, 12], selected_key_fill(Kind::Ink, true, false, [0; 3])) >= 4.5);
    }

    #[test]
    fn reduced_motion_override_snaps_in_one_step() {
        std::env::set_var("EK_REDUCED_MOTION", "1");
        let reduced = reduced_motion();
        assert!(reduced);
        std::env::remove_var("EK_REDUCED_MOTION");
        let mut s = ShellState { material: 1, mode: 1, ..ShellState::default() };
        press_key(&mut s, 1);
        assert!(step_animation(&mut s, 16.0, reduced));
        assert_eq!(s.on, [0.0, 1.0, 0.0]);
    }

    #[test]
    fn row_touch_reaction_changes_the_row_picture_and_decays() {
        // UX-STATE-01: pressing a row must change its core-drawn card and
        // then settle back to the resting picture, on every material.
        for material in 0..4 {
            let base = ShellState { material, ..ShellState::default() };
            let resting = render_cpu(&base, 1.0);
            let mut pressed = base;
            press_row(&mut pressed, 1);
            assert_eq!(pressed.row_press[1], 1.0);
            assert_ne!(render_cpu(&pressed, 1.0).data, resting.data, "material {material}");
            // Still running after one tick, settled well within 2 s.
            assert!(!step_animation(&mut pressed, 16.0, false), "material {material}");
            let mut settled = false;
            for _ in 0..120 {
                if step_animation(&mut pressed, 16.0, false) { settled = true; break; }
            }
            assert!(settled, "material {material}");
            assert_eq!(pressed.row_press, [0.0; 5]);
            assert_eq!(render_cpu(&pressed, 1.0).data, resting.data, "material {material}");
            // Tray rows reuse rows 0..2 and react the same way.
            let mut tray = ShellState { material, tray: true, ..ShellState::default() };
            let tray_rest = render_cpu(&tray, 1.0);
            press_row(&mut tray, 0);
            assert_ne!(render_cpu(&tray, 1.0).data, tray_rest.data, "tray material {material}");
        }
        // Out-of-range rows are ignored, reduced motion clears at once.
        let mut s = ShellState::default();
        press_row(&mut s, 9);
        assert_eq!(s.row_press, [0.0; 5]);
        press_row(&mut s, 2);
        assert!(step_animation(&mut s, 16.0, true));
        assert_eq!(s.row_press, [0.0; 5]);
    }

    #[test]
    fn cpu_timer_runs_only_when_visible_with_work_to_do() {
        assert!(cpu_timer_should_run(true, true, false));
        assert!(cpu_timer_should_run(true, false, true));
        assert!(!cpu_timer_should_run(true, false, false), "idle: stop");
        assert!(!cpu_timer_should_run(false, true, false), "hidden: stop");
        assert!(!cpu_timer_should_run(false, false, true), "hidden: stop");
    }

    #[test]
    fn text_scale_applies_outside_the_appearance_page() {
        // 150% text is a Slint font-size contract: the header and tray
        // texts (outside page 3) must scale with `text-scale` too.
        let slint = include_str!("../ui/app.slint");
        let line_with = |needle: &str| {
            slint.lines().find(|l| l.contains(needle)).unwrap_or_else(|| panic!("missing {needle}"))
        };
        assert!(line_with("text: \"EasyKey\"").contains("18px * root.text-scale"));
        assert!(line_with("\"Typing mode\"").contains("14px * root.text-scale"));
        assert!(line_with("root.note").contains("12px * root.text-scale"));
        // No fixed-size font is left anywhere in the file.
        for line in slint.lines() {
            if line.contains("font-size:") {
                assert!(line.contains("text-scale"), "unscaled font: {line}");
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
