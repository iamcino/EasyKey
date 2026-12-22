//! Tray menu model, native menu construction, and dynamic letter icon.
//!
//! The model is pure and testable. The Windows implementation is a native
//! Win32 popup menu through `tray-icon`/`muda`, themed by cino-ui.

use crate::apps::FrontApp;
use crate::settings::{Encoding, InputMethod, Mode, Settings, UiLanguage};

pub const ID_MODE_VI: &str = "tray.mode-vi";
pub const ID_MODE_MIXED: &str = "tray.mode-mixed";
pub const ID_MODE_EN: &str = "tray.mode-en";
pub const ID_METHOD_TELEX: &str = "tray.method.telex";
pub const ID_METHOD_VNI: &str = "tray.method.vni";
pub const ID_METHOD_SIMPLE: &str = "tray.method.simple-telex";
pub const ID_ENCODING_UNICODE: &str = "tray.encoding.unicode";
pub const ID_ENCODING_TCVN3: &str = "tray.encoding.tcvn3";
pub const ID_ENCODING_VNI: &str = "tray.encoding.vni-windows";
pub const ID_SHORTCUT_LIST: &str = "tray.shortcut-list";
pub const ID_CONVERT: &str = "tray.convert";
pub const ID_SETTINGS: &str = "tray.settings";
pub const ID_GAME_HERE: &str = "tray.game.here";
pub const ID_UPDATE: &str = "tray.update";
pub const ID_EXIT: &str = "tray.exit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    None,
    ShowSettings,
    SetMode(Mode),
    SetInputMethod(InputMethod),
    SetEncoding(Encoding),
    OpenShortcutList,
    ConvertText,
    /// Turn game mode on or off for the app in front.
    ToggleGame,
    CheckUpdates,
    Exit,
}

impl TrayAction {
    pub fn as_i32(self) -> i32 {
        match self {
            Self::None => 0,
            Self::ShowSettings => 1,
            Self::SetMode(Mode::Vietnamese) => 10,
            Self::SetMode(Mode::Mixed) => 11,
            Self::SetMode(Mode::English) => 12,
            Self::SetInputMethod(InputMethod::Telex) => 20,
            Self::SetInputMethod(InputMethod::Vni) => 21,
            Self::SetInputMethod(InputMethod::SimpleTelex) => 22,
            Self::SetEncoding(Encoding::Unicode) => 30,
            Self::SetEncoding(Encoding::Tcvn3) => 31,
            Self::SetEncoding(Encoding::VniWindows) => 32,
            Self::OpenShortcutList => 40,
            Self::ConvertText => 41,
            Self::CheckUpdates => 42,
            Self::ToggleGame => 43,
            Self::Exit => 50,
        }
    }

    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::ShowSettings,
            10 => Self::SetMode(Mode::Vietnamese),
            11 => Self::SetMode(Mode::Mixed),
            12 => Self::SetMode(Mode::English),
            20 => Self::SetInputMethod(InputMethod::Telex),
            21 => Self::SetInputMethod(InputMethod::Vni),
            22 => Self::SetInputMethod(InputMethod::SimpleTelex),
            30 => Self::SetEncoding(Encoding::Unicode),
            31 => Self::SetEncoding(Encoding::Tcvn3),
            32 => Self::SetEncoding(Encoding::VniWindows),
            40 => Self::OpenShortcutList,
            41 => Self::ConvertText,
            42 => Self::CheckUpdates,
            43 => Self::ToggleGame,
            50 => Self::Exit,
            _ => Self::None,
        }
    }
}

pub fn action_for_menu_id(id: &str) -> TrayAction {
    match id {
        ID_MODE_VI => TrayAction::SetMode(Mode::Vietnamese),
        ID_MODE_MIXED => TrayAction::SetMode(Mode::Mixed),
        ID_MODE_EN => TrayAction::SetMode(Mode::English),
        ID_METHOD_TELEX => TrayAction::SetInputMethod(InputMethod::Telex),
        ID_METHOD_VNI => TrayAction::SetInputMethod(InputMethod::Vni),
        ID_METHOD_SIMPLE => TrayAction::SetInputMethod(InputMethod::SimpleTelex),
        ID_ENCODING_UNICODE => TrayAction::SetEncoding(Encoding::Unicode),
        ID_ENCODING_TCVN3 => TrayAction::SetEncoding(Encoding::Tcvn3),
        ID_ENCODING_VNI => TrayAction::SetEncoding(Encoding::VniWindows),
        ID_SHORTCUT_LIST => TrayAction::OpenShortcutList,
        ID_CONVERT => TrayAction::ConvertText,
        ID_SETTINGS => TrayAction::ShowSettings,
        ID_GAME_HERE => TrayAction::ToggleGame,
        ID_UPDATE => TrayAction::CheckUpdates,
        ID_EXIT => TrayAction::Exit,
        _ => TrayAction::None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayRow {
    Status {
        text: String,
    },
    Separator,
    Check {
        id: &'static str,
        label: String,
        right: String,
        checked: bool,
    },
    Submenu {
        id: &'static str,
        label: String,
        right: String,
    },
    Action {
        id: &'static str,
        label: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayChoice {
    pub id: &'static str,
    pub label: &'static str,
    pub checked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayMenuModel {
    pub rows: Vec<TrayRow>,
    pub methods: Vec<TrayChoice>,
    pub encodings: Vec<TrayChoice>,
    pub games: Vec<String>,
    /// The game mode row for the app in front: its text and check mark.
    pub game_here: Option<(String, bool)>,
}

fn vi(settings: &Settings) -> bool {
    !matches!(settings.ui_language, UiLanguage::English)
}

fn t<'a>(settings: &Settings, vi: &'a str, en: &'a str) -> &'a str {
    if self::vi(settings) {
        vi
    } else {
        en
    }
}

fn method_label(method: InputMethod) -> &'static str {
    match method {
        InputMethod::Telex => "Telex",
        InputMethod::Vni => "VNI",
        InputMethod::SimpleTelex => "Simple Telex",
    }
}

fn encoding_label(encoding: Encoding) -> &'static str {
    match encoding {
        Encoding::Unicode => "Unicode",
        Encoding::Tcvn3 => "TCVN3",
        Encoding::VniWindows => "VNI Windows",
    }
}

/// [`tray_menu_model`] while `app` is in front.
pub fn tray_menu_model_for(settings: &Settings, app: Option<&FrontApp>) -> TrayMenuModel {
    TrayMenuModel {
        game_here: app.map(|app| {
            let label = format!("{} {}", t(settings, "Bật cho", "Turn on for"), app.title);
            (label, settings.is_game(app))
        }),
        ..tray_menu_model(settings)
    }
}

/// The twelve-row menu from the design. The first row is status and is
/// disabled in the native menu; `settings` is the native default item.
pub fn tray_menu_model(settings: &Settings) -> TrayMenuModel {
    let mixed = !settings.only_two_modes;
    let mut rows = vec![
        TrayRow::Status {
            text: format!(
                "{} · {}",
                tooltip_text(settings, None),
                method_label(settings.input_method)
            ),
        },
        TrayRow::Separator,
        TrayRow::Check {
            id: ID_MODE_VI,
            label: t(settings, "Tiếng Việt", "Vietnamese").to_string(),
            right: "V".into(),
            checked: settings.mode == Mode::Vietnamese,
        },
    ];
    if mixed {
        rows.push(TrayRow::Check {
            id: ID_MODE_MIXED,
            label: t(settings, "Anh-Việt", "Mixed").to_string(),
            right: "EV".into(),
            checked: settings.mode == Mode::Mixed,
        });
    }
    rows.extend([
        TrayRow::Check {
            id: ID_MODE_EN,
            label: t(settings, "Tiếng Anh", "English").to_string(),
            right: "E".into(),
            checked: settings.mode == Mode::English,
        },
        TrayRow::Separator,
        TrayRow::Submenu {
            id: "tray.method",
            label: t(settings, "Kiểu gõ", "Input method").to_string(),
            right: method_label(settings.input_method).into(),
        },
        TrayRow::Submenu {
            id: "tray.encoding",
            label: t(settings, "Bảng mã", "Character encoding").to_string(),
            right: encoding_label(settings.encoding).into(),
        },
        TrayRow::Submenu {
            id: "tray.game",
            label: t(settings, "Chế độ game", "Game mode").to_string(),
            right: String::new(),
        },
        TrayRow::Separator,
        TrayRow::Action {
            id: ID_SHORTCUT_LIST,
            label: t(settings, "Bảng gõ tắt…", "Shortcut list…").to_string(),
        },
        TrayRow::Action {
            id: ID_CONVERT,
            label: t(settings, "Công cụ chuyển mã…", "Convert text…").to_string(),
        },
        TrayRow::Action {
            id: ID_SETTINGS,
            label: t(settings, "Cài đặt…", "Settings…").to_string(),
        },
        TrayRow::Separator,
        TrayRow::Action {
            id: ID_UPDATE,
            label: t(settings, "Kiểm tra cập nhật…", "Check for updates…").to_string(),
        },
        TrayRow::Action {
            id: ID_EXIT,
            label: t(settings, "Thoát EasyKey", "Exit EasyKey").to_string(),
        },
    ]);

    TrayMenuModel {
        rows,
        methods: [
            (ID_METHOD_TELEX, "Telex", InputMethod::Telex),
            (ID_METHOD_VNI, "VNI", InputMethod::Vni),
            (ID_METHOD_SIMPLE, "Simple Telex", InputMethod::SimpleTelex),
        ]
        .into_iter()
        .map(|(id, label, method)| TrayChoice {
            id,
            label,
            checked: settings.input_method == method,
        })
        .collect(),
        encodings: [
            (ID_ENCODING_UNICODE, "Unicode", Encoding::Unicode),
            (ID_ENCODING_TCVN3, "TCVN3", Encoding::Tcvn3),
            (ID_ENCODING_VNI, "VNI Windows", Encoding::VniWindows),
        ]
        .into_iter()
        .map(|(id, label, encoding)| TrayChoice {
            id,
            label,
            checked: settings.encoding == encoding,
        })
        .collect(),
        games: settings.game_mode_apps.clone(),
        game_here: None,
    }
}

/// Position of the Settings row in the native popup, counting separators,
/// or None if the model is malformed.
pub fn settings_default_position(model: &TrayMenuModel) -> Option<u32> {
    model
        .rows
        .iter()
        .position(|row| {
            matches!(
                row,
                TrayRow::Action {
                    id: ID_SETTINGS,
                    ..
                }
            )
        })
        .map(|index| index as u32)
}

/// Render the tray letter icon. The letterforms are vector strokes drawn in
/// code, not copied font or 1.x artwork: a rounded accent tile with white
/// V, EV, or E strokes.
pub fn render_letter_icon(mode: Mode, accent: [u8; 3], size: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let n = size as f32;
    let radius = n * 0.22;
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let inside = rounded_rect_coverage(px, py, n, radius);
            if inside > 0.0 {
                let p = &mut rgba[(y * size + x) * 4..][..4];
                p[0] = accent[0];
                p[1] = accent[1];
                p[2] = accent[2];
                p[3] = (inside * 255.0).round() as u8;
            }
        }
    }

    let strokes: Vec<[(f32, f32); 2]> = match mode {
        Mode::Vietnamese => vec![[(0.30, 0.28), (0.50, 0.74)], [(0.50, 0.74), (0.72, 0.28)]],
        Mode::English => vec![
            [(0.32, 0.28), (0.32, 0.73)],
            [(0.32, 0.28), (0.69, 0.28)],
            [(0.32, 0.50), (0.62, 0.50)],
            [(0.32, 0.73), (0.71, 0.73)],
        ],
        Mode::Mixed => vec![
            // E at left, V at right. At tray sizes this remains a legible EV ligature.
            [(0.17, 0.30), (0.17, 0.71)],
            [(0.17, 0.30), (0.43, 0.30)],
            [(0.17, 0.50), (0.38, 0.50)],
            [(0.17, 0.71), (0.44, 0.71)],
            [(0.51, 0.30), (0.66, 0.71)],
            [(0.66, 0.71), (0.83, 0.30)],
        ],
    };
    let width = (n * if matches!(mode, Mode::Mixed) {
        0.075
    } else {
        0.095
    })
    .max(1.25);
    for segment in strokes {
        let a = (segment[0].0 * n, segment[0].1 * n);
        let b = (segment[1].0 * n, segment[1].1 * n);
        paint_line(&mut rgba, size, a, b, width);
    }
    rgba
}

fn rounded_rect_coverage(x: f32, y: f32, n: f32, radius: f32) -> f32 {
    // Supersampling in the caller would cost more than it earns at these
    // sizes; this one-sample coverage still gives a clean native tile because
    // Windows compositing uses the alpha edge.
    let qx = x - n / 2.0;
    let qy = y - n / 2.0;
    let bx = n / 2.0 - radius;
    let by = n / 2.0 - radius;
    let dx = qx.abs() - bx;
    let dy = qy.abs() - by;
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    let outside = (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - radius;
    if outside <= 0.0 {
        1.0
    } else {
        0.0
    }
}

fn paint_line(rgba: &mut [u8], size: usize, a: (f32, f32), b: (f32, f32), width: f32) {
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dx = b.0 - a.0;
            let dy = b.1 - a.1;
            let len2 = dx * dx + dy * dy;
            let t = (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0);
            let cx = a.0 + t * dx;
            let cy = a.1 + t * dy;
            let dist = ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt();
            let cover = (width / 2.0 + 0.7 - dist).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let p = &mut rgba[(y * size + x) * 4..][..4];
            let alpha = (cover * 255.0).round();
            for c in p.iter_mut().take(3) {
                *c = ((255.0 * cover) + *c as f32 * (1.0 - cover)).round() as u8;
            }
            p[3] = (p[3] as f32 + (255.0 - p[3] as f32) * (alpha / 255.0)).round() as u8;
        }
    }
}

/// Tray tooltip text. While the Legacy guard holds, the notice wins
/// over the mode label (every settings sync used to
/// overwrite the notice with "EasyKey · V").
pub fn tooltip_text(settings: &Settings, legacy_notice: Option<&str>) -> String {
    if let Some(notice) = legacy_notice {
        return notice.to_owned();
    }
    format!(
        "EasyKey · {}",
        match settings.mode {
            Mode::Vietnamese => "V",
            Mode::Mixed => "EV",
            Mode::English => "E",
        }
    )
}

#[cfg(windows)]
pub mod native {
    use super::*;
    use std::error::Error;
    use tray_icon::menu::{
        CheckMenuItem, ContextMenu, Menu, MenuItem, PredefinedMenuItem, Submenu,
    };
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetMenuDefaultItem, MF_BYPOSITION, SM_CXSMICON,
    };

    pub struct NativeTrayMenu {
        pub menu: Menu,
        pub mode_vi: CheckMenuItem,
        pub mode_mixed: CheckMenuItem,
        pub mode_en: CheckMenuItem,
        pub method_menu: Submenu,
        pub encoding_menu: Submenu,
        pub game_menu: Submenu,
        pub game_here: CheckMenuItem,
        pub methods: Vec<CheckMenuItem>,
        pub encodings: Vec<CheckMenuItem>,
        pub shortcut_list: MenuItem,
        pub convert: MenuItem,
        pub settings: MenuItem,
        pub update: MenuItem,
        pub exit: MenuItem,
    }

    fn text_with_right(label: &str, right: &str) -> String {
        if right.is_empty() {
            label.to_string()
        } else {
            format!("{label}\t{right}")
        }
    }

    impl NativeTrayMenu {
        pub fn build(model: &TrayMenuModel) -> Result<Self, Box<dyn Error>> {
            let menu = Menu::new();
            let mode_vi = CheckMenuItem::with_id(ID_MODE_VI, "", true, false, None);
            let mode_mixed = CheckMenuItem::with_id(ID_MODE_MIXED, "", true, false, None);
            let mode_en = CheckMenuItem::with_id(ID_MODE_EN, "", true, false, None);
            let method_menu = Submenu::with_id("tray.method", "", true);
            let encoding_menu = Submenu::with_id("tray.encoding", "", true);
            let game_menu = Submenu::with_id("tray.game", "", true);
            let shortcut_list = MenuItem::with_id(ID_SHORTCUT_LIST, "", true, None);
            let convert = MenuItem::with_id(ID_CONVERT, "", true, None);
            let settings = MenuItem::with_id(ID_SETTINGS, "", true, None);
            let update = MenuItem::with_id(ID_UPDATE, "", true, None);
            let exit = MenuItem::with_id(ID_EXIT, "", true, None);

            for row in &model.rows {
                match row {
                    TrayRow::Status { text } => {
                        menu.append(&MenuItem::new(text, false, None))?;
                    }
                    TrayRow::Separator => {
                        menu.append(&PredefinedMenuItem::separator())?;
                    }
                    TrayRow::Check { id, .. } => {
                        let item = match *id {
                            ID_MODE_VI => &mode_vi,
                            ID_MODE_MIXED => &mode_mixed,
                            ID_MODE_EN => &mode_en,
                            _ => continue,
                        };
                        menu.append(item)?;
                    }
                    TrayRow::Submenu { id, .. } => {
                        let item = match *id {
                            "tray.method" => &method_menu,
                            "tray.encoding" => &encoding_menu,
                            "tray.game" => &game_menu,
                            _ => continue,
                        };
                        menu.append(item)?;
                    }
                    TrayRow::Action { id, .. } => {
                        let item = match *id {
                            ID_SHORTCUT_LIST => &shortcut_list,
                            ID_CONVERT => &convert,
                            ID_SETTINGS => &settings,
                            ID_UPDATE => &update,
                            ID_EXIT => &exit,
                            _ => continue,
                        };
                        menu.append(item)?;
                    }
                }
            }

            let methods: Vec<_> = model
                .methods
                .iter()
                .map(|choice| {
                    CheckMenuItem::with_id(choice.id, choice.label, true, choice.checked, None)
                })
                .collect();
            for item in &methods {
                method_menu.append(item)?;
            }
            let encodings: Vec<_> = model
                .encodings
                .iter()
                .map(|choice| {
                    CheckMenuItem::with_id(choice.id, choice.label, true, choice.checked, None)
                })
                .collect();
            for item in &encodings {
                encoding_menu.append(item)?;
            }
            let game_here = CheckMenuItem::with_id(ID_GAME_HERE, "", true, false, None);
            game_menu.append(&game_here)?;
            if !model.games.is_empty() {
                game_menu.append(&PredefinedMenuItem::separator())?;
            }
            for game in &model.games {
                game_menu.append(&MenuItem::new(game, false, None))?;
            }

            let native = Self {
                menu,
                mode_vi,
                mode_mixed,
                mode_en,
                method_menu,
                encoding_menu,
                game_menu,
                game_here,
                methods,
                encodings,
                shortcut_list,
                convert,
                settings,
                update,
                exit,
            };
            native.sync(model);
            Ok(native)
        }

        pub fn sync(&self, model: &TrayMenuModel) {
            for row in &model.rows {
                match row {
                    TrayRow::Check {
                        id,
                        label,
                        right,
                        checked,
                    } => {
                        let item = match *id {
                            ID_MODE_VI => &self.mode_vi,
                            ID_MODE_MIXED => &self.mode_mixed,
                            ID_MODE_EN => &self.mode_en,
                            _ => continue,
                        };
                        item.set_text(text_with_right(label, right));
                        item.set_checked(*checked);
                    }
                    TrayRow::Submenu { id, label, right } => {
                        let item = match *id {
                            "tray.method" => &self.method_menu,
                            "tray.encoding" => &self.encoding_menu,
                            "tray.game" => &self.game_menu,
                            _ => continue,
                        };
                        item.set_text(text_with_right(label, right));
                    }
                    TrayRow::Action { id, label } => {
                        let item = match *id {
                            ID_SHORTCUT_LIST => &self.shortcut_list,
                            ID_CONVERT => &self.convert,
                            ID_SETTINGS => &self.settings,
                            ID_UPDATE => &self.update,
                            ID_EXIT => &self.exit,
                            _ => continue,
                        };
                        item.set_text(label);
                    }
                    _ => {}
                }
            }
            for (item, choice) in self.methods.iter().zip(&model.methods) {
                item.set_text(choice.label);
                item.set_checked(choice.checked);
            }
            for (item, choice) in self.encodings.iter().zip(&model.encodings) {
                item.set_text(choice.label);
                item.set_checked(choice.checked);
            }
            let (label, checked) = model.game_here.clone().unwrap_or(("—".into(), false));
            // "&" would underline the next letter.
            self.game_here.set_text(label.replace('&', "&&"));
            self.game_here.set_checked(checked);
            self.game_here.set_enabled(model.game_here.is_some());
        }

        /// Marks Settings as the native default (bold, double-click target).
        pub fn apply_default_item(&self, model: &TrayMenuModel) -> bool {
            let Some(position) = settings_default_position(model) else {
                return false;
            };
            // SAFETY: hpopupmenu is valid while self.menu is alive, and this
            // call only changes display state. The menu is not destroyed here.
            unsafe {
                SetMenuDefaultItem(
                    self.menu.hpopupmenu() as *mut core::ffi::c_void,
                    position,
                    MF_BYPOSITION,
                ) != 0
            }
        }
    }

    pub struct TrayController {
        pub tray: TrayIcon,
        pub native_menu: NativeTrayMenu,
        model: TrayMenuModel,
        dark: bool,
        icon_key: Option<(Mode, [u8; 3])>,
        legacy_notice: Option<&'static str>,
    }

    impl TrayController {
        pub fn build(settings: &Settings, dark: bool) -> Option<Self> {
            cino_ui::windows::set_menu_theme(dark);
            let model = tray_menu_model(settings);
            let native_menu = NativeTrayMenu::build(&model).ok()?;
            native_menu.apply_default_item(&model);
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
                model,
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

        pub fn sync(&mut self, settings: &Settings, app: Option<&FrontApp>, dark: bool) {
            if dark != self.dark {
                cino_ui::windows::set_menu_theme(dark);
                self.dark = dark;
            }
            let model = tray_menu_model_for(settings, app);
            if model.rows != self.model.rows || model.games != self.model.games {
                if let Ok(native) = NativeTrayMenu::build(&model) {
                    native.apply_default_item(&model);
                    self.tray.set_menu(Some(Box::new(native.menu.clone())));
                    self.native_menu = native;
                }
            } else {
                self.native_menu.sync(&model);
            }
            self.model = model;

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
    fn tray_status_tracks_real_mode_and_method() {
        let mut settings = Settings {
            mode: Mode::Vietnamese,
            input_method: InputMethod::Telex,
            ..Settings::default()
        };
        for (mode, expected) in [
            (Mode::Vietnamese, "EasyKey · V · Telex"),
            (Mode::English, "EasyKey · E · Telex"),
        ] {
            settings.mode = mode;
            assert_eq!(
                tray_menu_model(&settings).rows[0],
                TrayRow::Status {
                    text: expected.into()
                }
            );
        }
    }

    #[test]
    fn legacy_notice_survives_settings_sync() {
        let mut settings = Settings {
            mode: Mode::Vietnamese,
            ..Settings::default()
        };
        assert_eq!(tooltip_text(&settings, None), "EasyKey · V");
        let notice = crate::legacy_guard::LEGACY_RUNNING_NOTICE;
        assert_eq!(tooltip_text(&settings, Some(notice)), notice);
        settings.mode = Mode::English;
        assert_eq!(tooltip_text(&settings, Some(notice)), notice);
        assert_eq!(tooltip_text(&settings, None), "EasyKey · E");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_menu_matches_r2_order_and_count() {
        let model = tray_menu_model(&Settings::default());
        assert_eq!(model.rows.len(), 16, "12 items plus 4 separators");
        let ids: Vec<&str> = model
            .rows
            .iter()
            .filter_map(|row| match row {
                TrayRow::Check { id, .. }
                | TrayRow::Submenu { id, .. }
                | TrayRow::Action { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids,
            [
                ID_MODE_VI,
                ID_MODE_MIXED,
                ID_MODE_EN,
                "tray.method",
                "tray.encoding",
                "tray.game",
                ID_SHORTCUT_LIST,
                ID_CONVERT,
                ID_SETTINGS,
                ID_UPDATE,
                ID_EXIT,
            ]
        );
        assert!(matches!(model.rows[0], TrayRow::Status { .. }));
        assert_eq!(settings_default_position(&model), Some(12));
    }

    #[test]
    fn menu_model_translates_and_hides_mixed_in_two_mode_mode() {
        let settings = Settings {
            ui_language: UiLanguage::English,
            only_two_modes: true,
            mode: Mode::English,
            ..Settings::default()
        };
        let model = tray_menu_model(&settings);
        assert!(!model.rows.iter().any(|row| matches!(
            row,
            TrayRow::Check {
                id: ID_MODE_MIXED,
                ..
            }
        )));
        assert!(model.rows.iter().any(
            |row| matches!(row, TrayRow::Action { id: ID_EXIT, label } if label == "Exit EasyKey")
        ));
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
    fn native_menu_is_win32_and_settings_default_item_applies() {
        use tray_icon::menu::ContextMenu;

        let model = tray_menu_model(&Settings::default());
        let native = native::NativeTrayMenu::build(&model).unwrap();
        assert_ne!(native.menu.hpopupmenu(), 0);
        assert!(native.apply_default_item(&model));
    }
}
