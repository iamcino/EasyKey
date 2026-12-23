//! The tray icon, its tooltip and its menu.
//!
//! A click on the icon opens the window beside it, which holds every choice.
//! The menu of the other button only has what the window cannot do.

use crate::settings::{Mode, Settings, UiLanguage};

pub const ID_OPEN: &str = "tray.open";
pub const ID_EXIT: &str = "tray.exit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    None,
    /// Show the window where it was last.
    ShowSettings,
    /// Show it beside the tray icon.
    ShowByTray,
    ConvertText,
    Exit,
}

impl TrayAction {
    const ALL: [Self; 5] = [
        Self::None,
        Self::ShowSettings,
        Self::ShowByTray,
        Self::ConvertText,
        Self::Exit,
    ];

    pub fn as_i32(self) -> i32 {
        self as i32
    }

    pub fn from_i32(value: i32) -> Self {
        Self::ALL
            .into_iter()
            .find(|action| action.as_i32() == value)
            .unwrap_or(Self::None)
    }
}

pub fn action_for_menu_id(id: &str) -> TrayAction {
    match id {
        ID_OPEN => TrayAction::ShowByTray,
        ID_EXIT => TrayAction::Exit,
        _ => TrayAction::None,
    }
}

/// The rows of the menu: open, which is the default, and exit.
pub fn menu_labels(settings: &Settings) -> [&'static str; 2] {
    if matches!(settings.ui_language, UiLanguage::English) {
        ["Open EasyKey", "Exit EasyKey"]
    } else {
        ["Mở EasyKey", "Thoát EasyKey"]
    }
}

/// Where a window goes that a click at `click` opens: its middle at the
/// click, moved as far as it takes to stay `gap` inside the `work` area
/// (left, top, right, bottom). Beside a taskbar on any side that is the
/// corner by the icon.
pub fn place_beside(
    click: (i32, i32),
    size: (i32, i32),
    work: (i32, i32, i32, i32),
    gap: i32,
) -> (i32, i32) {
    let along = |click: i32, size: i32, from: i32, to: i32| {
        let last = (to - gap - size).max(from + gap);
        (click - size / 2).clamp(from + gap, last)
    };
    (
        along(click.0, size.0, work.0, work.2),
        along(click.1, size.1, work.1, work.3),
    )
}

/// The tray icon of a mode as RGBA. The shape of the tile tells the modes
/// apart where letters are too small to read: filled for Vietnamese, an
/// outline for Mixed, grey for English.
pub fn render_letter_icon(mode: Mode, accent: [u8; 3], size: usize) -> Vec<u8> {
    const V: [[(f32, f32); 2]; 2] = [[(0.29, 0.29), (0.50, 0.72)], [(0.50, 0.72), (0.71, 0.29)]];
    const E: [[(f32, f32); 2]; 4] = [
        [(0.35, 0.28), (0.35, 0.72)],
        [(0.35, 0.28), (0.67, 0.28)],
        [(0.35, 0.50), (0.62, 0.50)],
        [(0.35, 0.72), (0.67, 0.72)],
    ];
    let n = size as f32;
    let radius = n * 0.24;
    let frame = (n * 0.09).round().max(1.0);
    let (lines, width): (&[_], f32) = match mode {
        Mode::Vietnamese | Mode::Mixed => (&V, 0.135),
        Mode::English => (&E, 0.105),
    };
    let width = (n * width).max(1.6);
    // Lighter at the top, darker at the bottom.
    let (top, bottom) = match mode {
        Mode::English => ([0x6B, 0x72, 0x80], [0x56, 0x5D, 0x6B]),
        _ => (
            accent.map(|c| (f32::from(c) + (255.0 - f32::from(c)) * 0.16) as u8),
            accent.map(|c| (f32::from(c) * 0.92) as u8),
        ),
    };
    // White on a light accent colour cannot be read.
    let light =
        0.299 * f32::from(accent[0]) + 0.587 * f32::from(accent[1]) + 0.114 * f32::from(accent[2])
            > 150.0;
    let letter = match mode {
        Mode::Mixed => accent,
        Mode::Vietnamese if light => [0x10, 0x18, 0x24],
        _ => [255; 3],
    };

    let mut rgba = Vec::with_capacity(size * size * 4);
    for row in 0..size {
        for column in 0..size {
            let (x, y) = (column as f32 + 0.5, row as f32 + 0.5);
            let mut tile = tile_cover(x, y, n, 0.0, radius);
            if mode == Mode::Mixed {
                tile *= 1.0 - tile_cover(x, y, n, frame, radius - frame);
            }
            let ink = lines
                .iter()
                .map(|line| stroke_cover(x, y, line.map(|(x, y)| (x * n, y * n)), width))
                .fold(0.0, f32::max);
            let alpha = ink + tile * (1.0 - ink);
            for channel in 0..3 {
                let down = y / n;
                let fill =
                    f32::from(top[channel]) * (1.0 - down) + f32::from(bottom[channel]) * down;
                let mixed = f32::from(letter[channel]) * ink + fill * tile * (1.0 - ink);
                rgba.push(if alpha > 0.0 {
                    (mixed / alpha).round() as u8
                } else {
                    0
                });
            }
            rgba.push((alpha * 255.0).round() as u8);
        }
    }
    rgba
}

/// How far a rounded tile, `inset` from the edges of the icon, covers the
/// pixel whose middle is at `x`, `y`.
fn tile_cover(x: f32, y: f32, n: f32, inset: f32, radius: f32) -> f32 {
    let half = n / 2.0 - inset - radius;
    let dx = (x - n / 2.0).abs() - half;
    let dy = (y - n / 2.0).abs() - half;
    let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
    (0.5 - outside).clamp(0.0, 1.0)
}

/// The same for a line with round ends.
fn stroke_cover(x: f32, y: f32, line: [(f32, f32); 2], width: f32) -> f32 {
    let [a, b] = line;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let along = ((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy);
    let t = along.clamp(0.0, 1.0);
    let away = (x - a.0 - t * dx).hypot(y - a.1 - t * dy);
    (width / 2.0 + 0.5 - away).clamp(0.0, 1.0)
}

/// Tray tooltip text. While the Legacy guard holds, the notice wins
/// over the mode label (every settings sync used to
/// overwrite the notice with "EasyKey · V").
pub fn tooltip_text(settings: &Settings, legacy_notice: Option<&str>) -> String {
    if let Some(notice) = legacy_notice {
        return notice.to_owned();
    }
    let mode = crate::notice::mode_text(settings);
    if settings.mode == Mode::English {
        return format!("EasyKey · {mode}");
    }
    format!(
        "EasyKey · {mode} · {} · {}",
        crate::notice::method_text(settings),
        crate::notice::encoding_text(settings)
    )
}

#[cfg(windows)]
pub mod native {
    use super::*;
    use std::error::Error;
    use tray_icon::menu::{ContextMenu, Menu, MenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetMenuDefaultItem, MF_BYPOSITION, SM_CXSMICON,
    };

    pub struct NativeTrayMenu {
        pub menu: Menu,
        items: [MenuItem; 2],
    }

    impl NativeTrayMenu {
        pub fn build(settings: &Settings) -> Result<Self, Box<dyn Error>> {
            let [open, exit] = menu_labels(settings);
            let items = [
                MenuItem::with_id(ID_OPEN, open, true, None),
                MenuItem::with_id(ID_EXIT, exit, true, None),
            ];
            let menu = Menu::new();
            for item in &items {
                menu.append(item)?;
            }
            Ok(Self { menu, items })
        }

        pub fn sync(&self, settings: &Settings) {
            for (item, label) in self.items.iter().zip(menu_labels(settings)) {
                if item.text() != label {
                    item.set_text(label);
                }
            }
        }

        /// Shows the first row in bold: it does what a click does.
        pub fn mark_default(&self) -> bool {
            // SAFETY: hpopupmenu is valid while self.menu is alive, and this
            // call only changes display state. The menu is not destroyed here.
            unsafe {
                SetMenuDefaultItem(
                    self.menu.hpopupmenu() as *mut core::ffi::c_void,
                    0,
                    MF_BYPOSITION,
                ) != 0
            }
        }
    }

    pub struct TrayController {
        pub tray: TrayIcon,
        pub native_menu: NativeTrayMenu,
        dark: bool,
        icon_key: Option<(Mode, [u8; 3])>,
        legacy_notice: Option<&'static str>,
    }

    impl TrayController {
        pub fn build(settings: &Settings, dark: bool) -> Option<Self> {
            cino_ui::windows::set_menu_theme(dark);
            let native_menu = NativeTrayMenu::build(settings).ok()?;
            native_menu.mark_default();
            let accent = accent_bytes(settings, dark);
            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(native_menu.menu.clone()))
                .with_menu_on_left_click(false)
                .with_tooltip("EasyKey")
                .with_icon(icon_for_mode(settings.mode, accent))
                .build()
                .ok()?;
            Some(Self {
                tray,
                native_menu,
                dark,
                icon_key: Some((settings.mode, accent)),
                legacy_notice: None,
            })
        }

        /// Legacy guard verdict for the tooltip; applied immediately.
        pub fn set_legacy_notice(&mut self, notice: Option<&'static str>, settings: &Settings) {
            self.legacy_notice = notice;
            let _ = self
                .tray
                .set_tooltip(Some(super::tooltip_text(settings, notice)));
        }

        pub fn sync(&mut self, settings: &Settings, dark: bool) {
            if dark != self.dark {
                cino_ui::windows::set_menu_theme(dark);
                self.dark = dark;
            }
            self.native_menu.sync(settings);

            let accent = accent_bytes(settings, dark);
            let key = (settings.mode, accent);
            if self.icon_key != Some(key)
                && self
                    .tray
                    .set_icon(Some(icon_for_mode(settings.mode, accent)))
                    .is_ok()
            {
                self.icon_key = Some(key);
            }
            let tip = super::tooltip_text(settings, self.legacy_notice);
            let _ = self.tray.set_tooltip(Some(tip));
        }
    }

    pub fn accent_bytes(settings: &Settings, dark: bool) -> [u8; 3] {
        cino_ui::color::parse_slint(&crate::accent_hex(settings, dark))
            .map(|color| [color.red(), color.green(), color.blue()])
            .unwrap_or(if dark {
                [0x00, 0x78, 0xD4]
            } else {
                [0x00, 0x5F, 0xB8]
            })
    }

    pub fn icon_for_mode(mode: Mode, accent: [u8; 3]) -> Icon {
        let size = tray_icon_size();
        Icon::from_rgba(
            render_letter_icon(mode, accent, size),
            size as u32,
            size as u32,
        )
        .expect("generated tray icon dimensions are valid")
    }

    pub fn tray_icon_size() -> usize {
        // SAFETY: both are thread-safe system metric reads with no input pointers.
        unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }.max(16) as usize
    }
}

#[cfg(test)]
mod tooltip_tests {
    use super::*;

    #[test]
    fn legacy_notice_survives_settings_sync() {
        let mut settings = Settings {
            mode: Mode::Vietnamese,
            ..Settings::default()
        };
        assert_eq!(
            tooltip_text(&settings, None),
            "EasyKey · Tiếng Việt · Telex · Unicode"
        );
        let notice = crate::legacy_guard::LEGACY_RUNNING_NOTICE;
        assert_eq!(tooltip_text(&settings, Some(notice)), notice);
        settings.mode = Mode::English;
        assert_eq!(tooltip_text(&settings, Some(notice)), notice);
        assert_eq!(tooltip_text(&settings, None), "EasyKey · Tiếng Anh");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_survive_the_way_through_the_window() {
        for action in TrayAction::ALL {
            assert_eq!(TrayAction::from_i32(action.as_i32()), action);
        }
        assert_eq!(TrayAction::from_i32(99), TrayAction::None);
        assert_eq!(action_for_menu_id(ID_OPEN), TrayAction::ShowByTray);
        assert_eq!(action_for_menu_id(ID_EXIT), TrayAction::Exit);
    }

    #[test]
    fn the_window_opens_by_the_icon_and_inside_the_work_area() {
        let size = (480, 500);
        // Taskbar at the bottom, icon near the right end.
        let work = (0, 0, 1920, 1032);
        assert_eq!(place_beside((1700, 1056), size, work, 12), (1428, 520));
        assert_eq!(place_beside((1200, 1056), size, work, 12), (960, 520));
        // At the top, and on a screen left of the first one.
        assert_eq!(
            place_beside((-100, 20), size, (-1920, 48, 0, 1080), 12),
            (-492, 60)
        );
        // Larger than the screen: the title stays in reach.
        assert_eq!(
            place_beside((300, 390), size, (0, 0, 400, 380), 12),
            (12, 12)
        );
    }

    #[test]
    fn tray_icons_are_nonempty_and_mode_specific() {
        let v = render_letter_icon(Mode::Vietnamese, [0, 95, 184], 32);
        let ev = render_letter_icon(Mode::Mixed, [0, 95, 184], 32);
        let e = render_letter_icon(Mode::English, [0, 95, 184], 32);
        assert_eq!(v.len(), 32 * 32 * 4);
        assert!(v.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
        assert_ne!(v, ev);
        assert_ne!(v, e);
        assert_ne!(ev, e);
    }

    #[cfg(windows)]
    #[test]
    fn native_menu_opens_the_window_by_default() {
        let native = native::NativeTrayMenu::build(&Settings::default()).unwrap();
        assert!(native.mark_default());
    }
}
