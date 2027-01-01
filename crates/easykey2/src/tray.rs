//! The tray icon, its tooltip and its menu.
//!
//! A click on the icon opens a small panel beside it, with the modes. The menu
//! of the other button opens the window, looks for a new version or installs it,
//! or ends EasyKey.

use crate::settings::{Mode, Settings};
use slint::{Rgba8Pixel, SharedPixelBuffer};

pub const ID_OPEN: &str = "tray.open";
pub const ID_UPDATE: &str = "tray.update";
pub const ID_EXIT: &str = "tray.exit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    None,
    /// Show the window where it was last.
    ShowSettings,
    /// Show it beside the tray icon.
    ShowByTray,
    /// Show the small panel beside the tray icon, or close it.
    TogglePanel,
    ConvertText,
    /// Install the new version, or look for one.
    Update,
    Exit,
}

impl TrayAction {
    const ALL: [Self; 7] = [
        Self::None,
        Self::ShowSettings,
        Self::ShowByTray,
        Self::TogglePanel,
        Self::ConvertText,
        Self::Update,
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
        ID_UPDATE => TrayAction::Update,
        ID_EXIT => TrayAction::Exit,
        _ => TrayAction::None,
    }
}

/// The rows of the menu: open, update and exit. `new_version` is the one that
/// can be installed now, or empty.
pub fn menu_labels(settings: &Settings, new_version: &str) -> [String; 3] {
    let english = settings.in_english();
    let update = match (new_version, english) {
        ("", true) => "Check for updates".to_owned(),
        ("", false) => "Kiểm tra cập nhật".to_owned(),
        (version, true) => format!("Update to {version}"),
        (version, false) => format!("Cập nhật lên {version}"),
    };
    let [open, exit] = if english {
        ["Open EasyKey", "Exit EasyKey"]
    } else {
        ["Mở EasyKey", "Thoát EasyKey"]
    };
    [open.to_owned(), update, exit.to_owned()]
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

/// The sizes that the tray marks are drawn for.
const SIZES: [usize; 4] = [16, 20, 24, 32];

/// Which tray mark to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub mode: Mode,
    /// The theme, see [`crate::look::shown`].
    pub look: i32,
    /// The taskbar is dark, so the mark is light.
    pub dark: bool,
    /// With the arrow that says a new version is there.
    pub new_version: bool,
}

/// Cut `mark` out of the picture that holds them all, for an icon of `size`
/// pixels: its side and its pixels as RGBA. Between two sizes it is the
/// larger one, which Windows brings to size.
///
/// The picture has two rows, light and dark, for each theme. In a row are
/// the three modes, then the same with the arrow, and of each the four sizes.
pub fn cut_mark(all: &SharedPixelBuffer<Rgba8Pixel>, mark: Mark, size: usize) -> (usize, Vec<u8>) {
    let at = SIZES.iter().position(|side| *side >= size);
    let at = at.unwrap_or(SIZES.len() - 1);
    let side = SIZES[at];
    let mode = match mark.mode {
        Mode::Vietnamese => 0,
        Mode::Mixed => 1,
        Mode::English => 2,
    };
    let group = mode + if mark.new_version { 3 } else { 0 };
    let left = group * SIZES.iter().sum::<usize>() + SIZES[..at].iter().sum::<usize>();
    let row = mark.look as usize * 2 + usize::from(mark.dark);
    let top = row * SIZES[SIZES.len() - 1];
    let width = all.width() as usize;
    let pixels = (top..top + side)
        .flat_map(|y| &all.as_slice()[y * width + left..][..side])
        .flat_map(|p| [p.r, p.g, p.b, p.a])
        .collect();
    (side, pixels)
}

/// The logo of the keyboard in the taskbar, as an icon file.
pub fn keyboard_icon(all: &SharedPixelBuffer<Rgba8Pixel>, mark: Mark) -> Vec<u8> {
    let small = SIZES.map(|size| cut_mark(all, mark, size));
    // Windows takes the picture of twice the size and halves it. So that one
    // has each pixel twice both ways, and the logo looks like the tray icon.
    let double = small.each_ref().map(|(side, pixels)| {
        let row = |row: &[u8]| {
            row.as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p, p])
                .flatten()
                .copied()
                .collect()
        };
        let rows = pixels.chunks_exact(side * 4).map(row);
        (
            side * 2,
            rows.flat_map(|row: Vec<u8>| [row.clone(), row])
                .flatten()
                .collect(),
        )
    });
    let sizes: Vec<(usize, Vec<u8>)> = small.into_iter().take(3).chain(double).collect();
    easykey_install::icon::ico(&sizes)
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
    use tray_icon::menu::{Menu, MenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON;

    pub struct NativeTrayMenu {
        pub menu: Menu,
        items: [MenuItem; 3],
    }

    impl NativeTrayMenu {
        pub fn build(settings: &Settings) -> Result<Self, Box<dyn Error>> {
            let [open, update, exit] = menu_labels(settings, "");
            let items = [
                MenuItem::with_id(ID_OPEN, open, true, None),
                MenuItem::with_id(ID_UPDATE, update, true, None),
                MenuItem::with_id(ID_EXIT, exit, true, None),
            ];
            let menu = Menu::new();
            for item in &items {
                menu.append(item)?;
            }
            Ok(Self { menu, items })
        }

        pub fn sync(&self, settings: &Settings, new_version: &str) {
            for (item, label) in self.items.iter().zip(menu_labels(settings, new_version)) {
                if item.text() != label {
                    item.set_text(label);
                }
            }
        }
    }

    pub struct TrayController {
        /// None where the person wants no icon.
        tray: Option<TrayIcon>,
        native_menu: NativeTrayMenu,
        marks: SharedPixelBuffer<Rgba8Pixel>,
        dark: bool,
        mark: Mark,
        /// The logo drawn last for the keyboard under VIE.
        keyboard: Option<Mark>,
        legacy_notice: Option<&'static str>,
    }

    impl TrayController {
        /// `marks` is the picture with every tray mark, `dark` is for the
        /// menu.
        pub fn build(
            marks: SharedPixelBuffer<Rgba8Pixel>,
            settings: &Settings,
            dark: bool,
        ) -> Option<Self> {
            cino_ui::windows::set_menu_theme(dark);
            let native_menu = NativeTrayMenu::build(settings).ok()?;
            let mark = mark_for(settings, false);
            let mut controller = Self {
                tray: None,
                native_menu,
                marks,
                dark,
                mark,
                keyboard: None,
                legacy_notice: None,
            };
            if settings.tray_icon {
                controller.tray = Some(controller.icon_beside_the_clock(settings)?);
            }
            Some(controller)
        }

        /// Draws the logos of the keyboard: V or EV under VIE, E under ENG.
        /// Which of the two changed, so that the taskbar shows an old one.
        pub fn draw_keyboard(&mut self, settings: &Settings) -> [bool; 2] {
            let mut mark = mark_for(settings, false);
            if mark.mode == Mode::English {
                // VIE keeps what it had: it comes back with another mode.
                mark.mode = self.keyboard.map_or(Mode::Vietnamese, |last| last.mode);
            }
            if self.keyboard == Some(mark) {
                return [false; 2];
            }
            self.keyboard = Some(mark);
            [mark.mode, Mode::English].map(|mode| {
                let icon = keyboard_icon(&self.marks, Mark { mode, ..mark });
                let english = mode == Mode::English;
                easykey_install::win::user::write_keyboard_icon(english, &icon).unwrap_or_else(
                    |error| {
                        tracing::warn!(%error, "the logo of the keyboard was not written");
                        false
                    },
                )
            })
        }

        fn icon_beside_the_clock(&self, settings: &Settings) -> Option<TrayIcon> {
            TrayIconBuilder::new()
                .with_menu(Box::new(self.native_menu.menu.clone()))
                .with_menu_on_left_click(false)
                .with_tooltip(super::tooltip_text(settings, self.legacy_notice))
                .with_icon(icon(&self.marks, self.mark)?)
                .build()
                .ok()
        }

        /// Legacy guard verdict for the tooltip; applied immediately.
        pub fn set_legacy_notice(&mut self, notice: Option<&'static str>, settings: &Settings) {
            self.legacy_notice = notice;
            if let Some(tray) = &self.tray {
                let _ = tray.set_tooltip(Some(super::tooltip_text(settings, notice)));
            }
        }

        /// `marked`: the icon says that a new version waits. `new_version` is
        /// the one that can be installed now, or empty.
        pub fn sync(&mut self, settings: &Settings, dark: bool, marked: bool, new_version: &str) {
            if dark != self.dark {
                cino_ui::windows::set_menu_theme(dark);
                self.dark = dark;
            }
            self.native_menu.sync(settings, new_version);

            let mark = mark_for(settings, marked);
            if !settings.tray_icon {
                self.tray = None;
                self.mark = mark;
                return;
            }
            let Some(tray) = &self.tray else {
                self.mark = mark;
                self.tray = self.icon_beside_the_clock(settings);
                return;
            };
            if self.mark != mark {
                if let Some(icon) = icon(&self.marks, mark) {
                    if tray.set_icon(Some(icon)).is_ok() {
                        self.mark = mark;
                    }
                }
            }
            let tooltip = super::tooltip_text(settings, self.legacy_notice);
            if self.mark != mark || tray.set_tooltip(Some(tooltip)).is_err() {
                // The taskbar does not have the icon: Windows is starting, or
                // it was too busy to take it. A new one shows what holds now,
                // also where the taskbar comes later.
                self.tray = None;
                self.mark = mark;
                self.tray = self.icon_beside_the_clock(settings);
            }
        }
    }

    fn mark_for(settings: &Settings, new_version: bool) -> Mark {
        Mark {
            mode: settings.mode,
            look: crate::look::shown(settings),
            dark: !cino_ui::windows::taskbar_prefers_light(),
            new_version,
        }
    }

    fn icon(marks: &SharedPixelBuffer<Rgba8Pixel>, mark: Mark) -> Option<Icon> {
        let (side, pixels) = cut_mark(marks, mark, tray_icon_size());
        Icon::from_rgba(pixels, side as u32, side as u32).ok()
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
            ui_language: crate::settings::UiLanguage::Vietnamese,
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
        assert_eq!(action_for_menu_id(ID_UPDATE), TrayAction::Update);
        assert_eq!(action_for_menu_id(ID_EXIT), TrayAction::Exit);
    }

    #[test]
    fn the_menu_updates_as_soon_as_there_is_a_new_version() {
        let mut settings = Settings {
            ui_language: crate::settings::UiLanguage::Vietnamese,
            ..Settings::default()
        };
        assert_eq!(menu_labels(&settings, "")[1], "Kiểm tra cập nhật");
        assert_eq!(menu_labels(&settings, "2.1.1")[1], "Cập nhật lên 2.1.1");
        settings.ui_language = crate::settings::UiLanguage::English;
        assert_eq!(menu_labels(&settings, "")[1], "Check for updates");
        assert_eq!(menu_labels(&settings, "2.1.1")[1], "Update to 2.1.1");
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
    fn each_tray_mark_is_cut_from_its_own_place() {
        let picture = include_bytes!("../../../assets/logo/tray.png");
        // The width and height in the head of a PNG.
        let number = |at: usize| u32::from_be_bytes(picture[at..at + 4].try_into().unwrap());
        assert_eq!((number(16), number(20)), (6 * 92, 14 * 32));

        // Each pixel says where it is.
        let mut all = SharedPixelBuffer::<Rgba8Pixel>::new(6 * 92, 14 * 32);
        for (index, pixel) in all.make_mut_slice().iter_mut().enumerate() {
            let (x, y) = (index % (6 * 92), index / (6 * 92));
            *pixel = Rgba8Pixel::new((x / 4) as u8, (y / 2) as u8, 0, 255);
        }
        let mark = Mark {
            mode: Mode::Vietnamese,
            look: 0,
            dark: false,
            new_version: false,
        };
        let start = |mark: Mark, size: usize| {
            let (side, pixels) = cut_mark(&all, mark, size);
            assert_eq!(pixels.len(), side * side * 4);
            (side, usize::from(pixels[0]) * 4, usize::from(pixels[1]) * 2)
        };
        assert_eq!(start(mark, 16), (16, 0, 0));
        assert_eq!(start(mark, 18), (20, 16, 0));
        assert_eq!(start(mark, 48), (32, 60, 0));
        let last = Mark {
            mode: Mode::English,
            look: crate::look::CINDER,
            dark: true,
            new_version: true,
        };
        assert_eq!(start(last, 32), (32, 5 * 92 + 60, 13 * 32));
    }

    /// What the taskbar shows before the shell has run once.
    #[test]
    fn the_first_logo_of_the_keyboard_is_the_porcelain_one() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/logo/tray.png");
        let all = slint::Image::load_from_path(path.as_ref()).unwrap();
        let all = all.to_rgba8().unwrap();
        let first: [&[u8]; 2] = [
            include_bytes!("../../../assets/keyboard-v.ico"),
            include_bytes!("../../../assets/keyboard-e.ico"),
        ];
        for (mode, icon) in [Mode::Vietnamese, Mode::English].into_iter().zip(first) {
            let mark = Mark {
                mode,
                look: 0,
                dark: false,
                new_version: false,
            };
            assert!(keyboard_icon(&all, mark) == icon);
        }
    }
}
