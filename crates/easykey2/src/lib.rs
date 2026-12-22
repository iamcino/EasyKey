pub mod hook;
#[cfg(windows)]
pub mod hook_win;
pub mod ipc;
pub mod legacy_guard;
pub mod password;
#[cfg(windows)]
pub mod password_win;
pub mod selector;
pub mod settings;
pub mod tray;
#[cfg(windows)]
pub mod update_win;

slint::include_modules!();

use crate::ipc::{IpcClient, ShellIpc};
use crate::settings::{
    AccentPreset, ColorMode, Encoding, InputMethod, Mode, Settings, SettingsStore, UiLanguage,
};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;

pub struct ShellState<S: SettingsStore> {
    pub settings: Rc<RefCell<Settings>>,
    pub store: Rc<S>,
    pub ipc: Rc<ShellIpc>,
}

impl<S: SettingsStore> ShellState<S> {
    pub fn load(store: Rc<S>) -> Self {
        let loaded = store.load().unwrap_or_else(|err| {
            tracing::warn!(error = %err, "settings load failed; using defaults");
            crate::settings::LoadedSettings {
                settings: Settings::default(),
                repairs: Vec::new(),
            }
        });
        crate::settings::log_repairs(&loaded.repairs);
        let ipc = ShellIpc::new(loaded.settings.clone());
        Self {
            settings: Rc::new(RefCell::new(loaded.settings)),
            store,
            ipc: Rc::new(ipc),
        }
    }

    pub fn save_and_publish(&self) {
        let settings = self.settings.borrow().clone();
        if let Err(err) = self.store.save(&settings) {
            tracing::error!(error = %err, "settings save failed");
            return;
        }
        if let Err(err) = self.ipc.publish_settings(settings) {
            tracing::error!(error = ?err, "settings IPC publish failed");
        }
    }
}

fn shared_string_model(
    items: impl IntoIterator<Item = String>,
) -> slint::ModelRc<slint::SharedString> {
    let rows = items
        .into_iter()
        .map(slint::SharedString::from)
        .collect::<Vec<_>>();
    slint::ModelRc::new(slint::VecModel::from(rows))
}

fn shortcut_display(trigger: &str, replacement: &str) -> String {
    format!("{trigger} › {replacement}")
}

fn localized(settings: &Settings, vi: &str, en: &str) -> String {
    if matches!(settings.ui_language, UiLanguage::English) {
        en.to_owned()
    } else {
        vi.to_owned()
    }
}

fn count_text(count: usize, vi: bool, vi_unit: &str, en_unit: &str) -> String {
    if vi {
        format!("{count} {vi_unit}")
    } else if count == 1 {
        format!("{count} {en_unit}")
    } else {
        format!("{count} {en_unit}s")
    }
}

fn encoding_label(encoding: Encoding) -> &'static str {
    match encoding {
        Encoding::Unicode => "Unicode",
        Encoding::Tcvn3 => "TCVN3",
        Encoding::VniWindows => "VNI Windows",
    }
}

fn preset_accent(preset: AccentPreset) -> Option<&'static str> {
    match preset {
        AccentPreset::Windows => None,
        AccentPreset::Indigo => Some("#4F46E5"),
        AccentPreset::Lavender => Some("#7C3AED"),
        AccentPreset::Teal => Some("#0F766E"),
        AccentPreset::Lime => Some("#4D7C0F"),
        AccentPreset::Coral => Some("#C2410C"),
        AccentPreset::Pink => Some("#BE185D"),
        AccentPreset::Mocha => Some("#8B5E4A"),
        AccentPreset::Custom => None,
    }
}

fn accent_hex(settings: &Settings, dark: bool) -> String {
    if settings.accent_preset == AccentPreset::Custom {
        return if dark {
            settings.accent_dark.clone()
        } else {
            settings.accent_light.clone()
        };
    }
    if let Some(hex) = preset_accent(settings.accent_preset) {
        return hex.to_owned();
    }
    windows_accent_hex().unwrap_or_else(|| {
        if dark {
            "#0078D4".to_owned()
        } else {
            "#005FB8".to_owned()
        }
    })
}

#[derive(Clone, Copy, PartialEq)]
struct RgbColor {
    r: u8,
    g: u8,
    b: u8,
}

fn parse_rgb_hex(text: &str) -> Option<RgbColor> {
    let bytes = text.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' || !bytes[1..].iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let channel = |offset: usize| u8::from_str_radix(&text[offset..offset + 2], 16).ok();
    Some(RgbColor {
        r: channel(1)?,
        g: channel(3)?,
        b: channel(5)?,
    })
}

fn rgb_hex(color: RgbColor) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

fn linear_channel(value: u8) -> f64 {
    let value = f64::from(value) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(color: RgbColor) -> f64 {
    0.2126 * linear_channel(color.r)
        + 0.7152 * linear_channel(color.g)
        + 0.0722 * linear_channel(color.b)
}

fn contrast_ratio(a: RgbColor, b: RgbColor) -> f64 {
    let la = luminance(a);
    let lb = luminance(b);
    let lighter = la.max(lb);
    let darker = la.min(lb);
    (lighter + 0.05) / (darker + 0.05)
}

fn mix_rgb(from: RgbColor, to: RgbColor, amount: f64) -> RgbColor {
    let channel =
        |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * amount).round() as u8;
    RgbColor {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
    }
}

const WHITE: RgbColor = RgbColor {
    r: 255,
    g: 255,
    b: 255,
};
const BLACK: RgbColor = RgbColor { r: 0, g: 0, b: 0 };
const LIGHT_CARD: RgbColor = RgbColor {
    r: 255,
    g: 255,
    b: 255,
};
const DARK_CARD: RgbColor = RgbColor {
    r: 43,
    g: 43,
    b: 43,
};

fn accent_meets_contrast(color: RgbColor, dark_surface: bool) -> bool {
    let card = if dark_surface { DARK_CARD } else { LIGHT_CARD };
    contrast_ratio(color, WHITE) >= 4.5 && contrast_ratio(color, card) >= 3.0
}

fn validate_custom_accent(text: &str, dark_surface: bool) -> Result<String, &'static str> {
    let Some(color) = parse_rgb_hex(text) else {
        return Err("parse");
    };
    if !accent_meets_contrast(color, dark_surface) {
        return Err("contrast");
    }
    Ok(rgb_hex(color))
}

fn derive_dark_accent(light_text: &str) -> String {
    let Some(light) = parse_rgb_hex(light_text) else {
        return "#0078D4".to_owned();
    };
    if accent_meets_contrast(light, true) {
        return rgb_hex(light);
    }
    for step in 1..=100 {
        let amount = f64::from(step) / 100.0;
        for target in [WHITE, BLACK] {
            let candidate = mix_rgb(light, target, amount);
            if accent_meets_contrast(candidate, true) {
                return rgb_hex(candidate);
            }
        }
    }
    "#0078D4".to_owned()
}

pub fn apply_settings_to_window(ui: &SettingsWindow, settings: &Settings) {
    ui.set_mode(match settings.mode {
        Mode::Vietnamese => 0,
        Mode::Mixed => 1,
        Mode::English => 2,
    });
    ui.set_input_method(match settings.input_method {
        InputMethod::Telex => 0,
        InputMethod::Vni => 1,
        InputMethod::SimpleTelex => 2,
    });

    ui.set_smart_typing(settings.smart_typing);
    ui.set_esc_restore(settings.esc_restore);
    ui.set_raw_password(settings.raw_password);
    ui.set_shortcuts_enabled(settings.shortcuts_enabled);
    ui.set_match_shortcut_case(settings.match_shortcut_case);
    ui.set_shortcuts_in_english(settings.shortcuts_in_english);
    ui.set_quick_typing(settings.quick_typing);
    ui.set_first_consonants(settings.first_consonants);
    ui.set_last_consonants(settings.last_consonants);
    ui.set_sentence_caps(settings.sentence_caps);
    ui.set_per_app_mode(settings.per_app_mode);
    ui.set_clipboard_fallback(settings.clipboard_fallback);
    ui.set_switch_notice(settings.switch_notice);
    ui.set_switch_beep(settings.switch_beep);
    ui.set_accent_auto_dark(settings.accent_auto_dark);
    ui.set_start_with_windows(settings.start_with_windows);
    ui.set_desktop_shortcut(settings.desktop_shortcut);
    ui.set_run_as_admin(settings.run_as_admin);
    ui.set_warn_other_ime(settings.warn_other_ime);
    ui.set_auto_update(settings.auto_update);
    ui.set_modern_marks(settings.modern_marks);
    ui.set_free_mark(settings.free_mark);
    ui.set_only_two_modes(settings.only_two_modes);
    ui.set_method_keys(settings.method_keys);
    ui.set_encoding_per_app(settings.per_app_encoding);

    ui.set_ui_language(match settings.ui_language {
        UiLanguage::Windows => 0,
        UiLanguage::Vietnamese => 1,
        UiLanguage::English => 2,
    });
    ui.set_color_mode(match settings.color_mode {
        ColorMode::Windows => 0,
        ColorMode::Light => 1,
        ColorMode::Dark => 2,
    });
    ui.set_accent_preset(match settings.accent_preset {
        AccentPreset::Windows => 0,
        AccentPreset::Indigo => 1,
        AccentPreset::Lavender => 2,
        AccentPreset::Teal => 3,
        AccentPreset::Lime => 4,
        AccentPreset::Coral => 5,
        AccentPreset::Pink => 6,
        AccentPreset::Mocha => 7,
        AccentPreset::Custom => 8,
    });
    if ui.get_accent_error().is_empty() {
        ui.set_accent_light(settings.accent_light.clone().into());
        ui.set_accent_dark(settings.accent_dark.clone().into());
    }

    let english = matches!(settings.ui_language, UiLanguage::English);
    let vi = !english;
    ui.set_shortcut_count(count_text(settings.shortcuts.len(), vi, "mục", "entry").into());
    ui.set_game_count(count_text(settings.game_mode_apps.len(), vi, "game", "game").into());
    ui.set_shortcut_items(shared_string_model(
        settings
            .shortcuts
            .iter()
            .map(|entry| shortcut_display(&entry.trigger, &entry.replacement)),
    ));
    ui.set_game_items(shared_string_model(settings.game_mode_apps.iter().cloned()));
    ui.set_encoding_value(encoding_label(settings.encoding).into());
    ui.set_status_badge(
        match settings.mode {
            Mode::Vietnamese => "V",
            Mode::Mixed => "EV",
            Mode::English => "E",
        }
        .into(),
    );
    ui.set_status_mode(
        match (settings.mode, vi) {
            (Mode::Vietnamese, true) => "Tiếng Việt",
            (Mode::Vietnamese, false) => "Vietnamese",
            (Mode::Mixed, true) => "Anh-Việt",
            (Mode::Mixed, false) => "Mixed",
            (Mode::English, true) => "Tiếng Anh",
            (Mode::English, false) => "English",
        }
        .into(),
    );
    let method = match settings.input_method {
        InputMethod::Telex => "Telex",
        InputMethod::Vni => "VNI",
        InputMethod::SimpleTelex => "Simple Telex",
    };
    ui.set_status_method(format!("{method} · {}", encoding_label(settings.encoding)).into());

    let theme = ui.global::<Theme>();
    #[cfg(windows)]
    theme.set_text_scale(cino_ui::windows::text_scale_factor());
    ui.global::<Lang>().set_english(english);
    theme.set_dark(match settings.color_mode {
        ColorMode::Dark => true,
        ColorMode::Light => false,
        ColorMode::Windows => windows_dark_mode().unwrap_or(true),
    });
    if let Some(accent) = cino_ui::color::parse_slint(&accent_hex(settings, theme.get_dark())) {
        theme.set_accent(accent);
    }
    theme.set_family(0);
}

#[cfg(windows)]
pub fn windows_dark_mode() -> Option<bool> {
    // Windows stores the app light-theme choice as a DWORD. Absence means dark.
    use windows_sys::Win32::System::Registry::*;
    let subkey: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut key: HKEY = std::ptr::null_mut();
    let open = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut key) };
    if open != 0 {
        return None;
    }
    let mut kind = 0u32;
    let mut data = 0u32;
    let mut bytes = std::mem::size_of::<u32>() as u32;
    let read = unsafe {
        RegQueryValueExW(
            key,
            value.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            &mut data as *mut u32 as *mut u8,
            &mut bytes,
        )
    };
    unsafe { RegCloseKey(key) };
    if read != 0 || kind != REG_DWORD {
        None
    } else {
        Some(data == 0)
    }
}

#[cfg(not(windows))]
pub fn windows_dark_mode() -> Option<bool> {
    None
}

#[cfg(windows)]
pub fn windows_accent_hex() -> Option<String> {
    use windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor;
    let mut argb = 0u32;
    let mut opaque = 0;
    let hr = unsafe { DwmGetColorizationColor(&mut argb, &mut opaque) };
    if hr < 0 {
        None
    } else {
        Some(format!("#{:06X}", argb & 0x00FF_FFFF))
    }
}

#[cfg(not(windows))]
pub fn windows_accent_hex() -> Option<String> {
    None
}

#[cfg(windows)]
pub fn windows_reduced_motion() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
    };
    let mut enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut enabled as *mut i32 as *mut core::ffi::c_void,
            0,
        )
    };
    if ok == 0 {
        false
    } else {
        enabled == 0
    }
}

#[cfg(not(windows))]
pub fn windows_reduced_motion() -> bool {
    false
}

pub fn apply_windows_motion_preference<C: ComponentHandle>(ui: &C) -> bool
where
    for<'a> Motion<'a>: slint::Global<'a, C>,
{
    let reduced = windows_reduced_motion();
    ui.global::<Motion>().set_reduced(reduced);
    reduced
}

pub fn sync_motion_preference_if_changed<C: ComponentHandle>(
    ui: &C,
    last: &mut bool,
    reduced: bool,
) -> bool
where
    for<'a> Motion<'a>: slint::Global<'a, C>,
{
    if *last == reduced {
        return false;
    }
    *last = reduced;
    ui.global::<Motion>().set_reduced(reduced);
    true
}

pub fn watch_windows_motion_preference<C: ComponentHandle + 'static>(ui: &C) -> slint::Timer
where
    for<'a> Motion<'a>: slint::Global<'a, C>,
{
    let weak = ui.as_weak();
    let mut last = windows_reduced_motion();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(500),
        move || {
            let reduced = windows_reduced_motion();
            if let Some(ui) = weak.upgrade() {
                sync_motion_preference_if_changed(&ui, &mut last, reduced);
            } else {
                last = reduced;
            }
        },
    );
    timer
}

pub fn wire_settings_window<S: SettingsStore + 'static>(
    ui: &SettingsWindow,
    shell: Rc<ShellState<S>>,
) {
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_bool_setting_changed(move |key, value| {
            {
                let mut settings = shell.settings.borrow_mut();
                match key.as_str() {
                    "smart_typing" => settings.smart_typing = value,
                    "esc_restore" => settings.esc_restore = value,
                    "raw_password" => settings.raw_password = value,
                    "shortcuts_enabled" => settings.shortcuts_enabled = value,
                    "match_shortcut_case" => settings.match_shortcut_case = value,
                    "shortcuts_in_english" => settings.shortcuts_in_english = value,
                    "quick_typing" => settings.quick_typing = value,
                    "first_consonants" => settings.first_consonants = value,
                    "last_consonants" => settings.last_consonants = value,
                    "sentence_caps" => settings.sentence_caps = value,
                    "per_app_mode" => settings.per_app_mode = value,
                    "clipboard_fallback" => settings.clipboard_fallback = value,
                    "switch_notice" => settings.switch_notice = value,
                    "switch_beep" => settings.switch_beep = value,
                    "accent_auto_dark" => {
                        settings.accent_auto_dark = value;
                        if value {
                            settings.accent_dark = derive_dark_accent(&settings.accent_light);
                        }
                    }
                    "start_with_windows" => settings.start_with_windows = value,
                    "desktop_shortcut" => settings.desktop_shortcut = value,
                    "run_as_admin" => settings.run_as_admin = value,
                    "warn_other_ime" => settings.warn_other_ime = value,
                    "auto_update" => settings.auto_update = value,
                    "modern_marks" => settings.modern_marks = value,
                    "free_mark" => settings.free_mark = value,
                    "only_two_modes" => settings.only_two_modes = value,
                    "method_keys" => settings.method_keys = value,
                    "per_app_encoding" => settings.per_app_encoding = value,
                    _ => {
                        tracing::warn!(key = %key, "unknown boolean setting key");
                        return;
                    }
                }
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                if key.as_str() == "accent_auto_dark" {
                    ui.set_accent_error("".into());
                }
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_int_setting_changed(move |key, value| {
            {
                let mut settings = shell.settings.borrow_mut();
                match key.as_str() {
                    "mode" => {
                        settings.mode = match value {
                            1 => Mode::Mixed,
                            2 => Mode::English,
                            _ => Mode::Vietnamese,
                        };
                    }
                    "input_method" => {
                        settings.input_method = match value {
                            1 => InputMethod::Vni,
                            2 => InputMethod::SimpleTelex,
                            _ => InputMethod::Telex,
                        };
                    }
                    "ui_language" => {
                        settings.ui_language = match value {
                            1 => UiLanguage::Vietnamese,
                            2 => UiLanguage::English,
                            _ => UiLanguage::Windows,
                        };
                    }
                    "color_mode" => {
                        settings.color_mode = match value {
                            1 => ColorMode::Light,
                            2 => ColorMode::Dark,
                            _ => ColorMode::Windows,
                        };
                    }
                    "accent_preset" => {
                        settings.accent_preset = match value {
                            1 => AccentPreset::Indigo,
                            2 => AccentPreset::Lavender,
                            3 => AccentPreset::Teal,
                            4 => AccentPreset::Lime,
                            5 => AccentPreset::Coral,
                            6 => AccentPreset::Pink,
                            7 => AccentPreset::Mocha,
                            8 => AccentPreset::Custom,
                            _ => AccentPreset::Windows,
                        };
                    }
                    _ => {
                        tracing::warn!(key = %key, "unknown integer setting key");
                        return;
                    }
                }
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                if key.as_str() == "accent_preset" {
                    ui.set_accent_error("".into());
                }
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_string_setting_changed(move |key, value| {
            if key.as_str() != "accent_light" && key.as_str() != "accent_dark" {
                tracing::warn!(key = %key, "unknown string setting key");
                return;
            }
            let dark_surface = key.as_str() == "accent_dark";
            let normalized = match validate_custom_accent(value.as_str(), dark_surface) {
                Ok(normalized) => normalized,
                Err(kind) => {
                    if let Some(ui) = weak.upgrade() {
                        let message = if kind == "parse" {
                            localized(
                                &shell.settings.borrow(),
                                "Màu cần có dạng #RRGGBB, ví dụ #005FB8. Chữ đã nhập vẫn được giữ để sửa.",
                                "Use a #RRGGBB color, for example #005FB8. The typed text is kept so you can fix it.",
                            )
                        } else {
                            localized(
                                &shell.settings.borrow(),
                                "Màu này chưa đủ tương phản với chữ trắng hoặc nền thẻ. Chọn màu đậm hơn; chữ đã nhập vẫn được giữ.",
                                "This color does not contrast enough with white text or the card. Choose a darker color; the typed text is kept.",
                            )
                        };
                        ui.set_accent_error(message.into());
                    }
                    return;
                }
            };
            {
                let mut settings = shell.settings.borrow_mut();
                match key.as_str() {
                    "accent_light" => {
                        settings.accent_light = normalized;
                        settings.accent_preset = AccentPreset::Custom;
                        if settings.accent_auto_dark {
                            settings.accent_dark = derive_dark_accent(&settings.accent_light);
                        }
                    }
                    "accent_dark" => {
                        settings.accent_dark = normalized;
                        settings.accent_preset = AccentPreset::Custom;
                    }
                    _ => unreachable!(),
                }
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                ui.set_accent_error("".into());
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_encoding_clicked(move || {
            {
                let mut settings = shell.settings.borrow_mut();
                settings.encoding = match settings.encoding {
                    Encoding::Unicode => Encoding::Tcvn3,
                    Encoding::Tcvn3 => Encoding::VniWindows,
                    Encoding::VniWindows => Encoding::Unicode,
                };
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_shortcut_add(move |raw| {
            let text = raw.trim();
            let Some((trigger, replacement)) = text.split_once('›') else {
                if let Some(ui) = weak.upgrade() {
                    let message = localized(
                        &shell.settings.borrow(),
                        "Nhập theo dạng trigger › replacement, ví dụ ko › không.",
                        "Enter trigger › replacement, for example ko › không.",
                    );
                    ui.set_shortcut_error(message.into());
                }
                return;
            };
            let trigger = trigger.trim().to_owned();
            let replacement = replacement.trim().to_owned();
            let invalid = trigger.is_empty()
                || trigger.len() > 256
                || replacement.is_empty()
                || replacement.len() > 4096
                || trigger.chars().any(char::is_whitespace)
                || trigger != trigger.to_lowercase();
            if invalid {
                if let Some(ui) = weak.upgrade() {
                    let message = localized(
                        &shell.settings.borrow(),
                        "Trigger phải là một từ viết thường, không có khoảng trắng; replacement không được trống.",
                        "The trigger must be one lowercase word with no spaces; the replacement cannot be empty.",
                    );
                    ui.set_shortcut_error(message.into());
                }
                return;
            }
            if shell
                .settings
                .borrow()
                .shortcuts
                .iter()
                .any(|entry| entry.trigger == trigger)
            {
                if let Some(ui) = weak.upgrade() {
                    let message = localized(
                        &shell.settings.borrow(),
                        "Trigger này đã có trong bảng gõ tắt.",
                        "This trigger is already in the shortcut list.",
                    );
                    ui.set_shortcut_error(message.into());
                }
                return;
            }
            let display = shortcut_display(&trigger, &replacement);
            shell
                .settings
                .borrow_mut()
                .shortcuts
                .push(crate::settings::ShortcutEntry { trigger, replacement });
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.set_shortcut_error("".into());
                ui.set_shortcut_highlight(display.into());
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_shortcut_remove(move |raw| {
            let removed = {
                let mut settings = shell.settings.borrow_mut();
                settings
                    .shortcuts
                    .iter()
                    .position(|entry| {
                        shortcut_display(&entry.trigger, &entry.replacement) == raw.as_str()
                    })
                    .map(|index| settings.shortcuts.remove(index))
                    .is_some()
            };
            if !removed {
                return;
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.set_shortcut_error("".into());
                if ui.get_shortcut_highlight() == raw {
                    ui.set_shortcut_highlight("".into());
                }
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_game_add(move |raw| {
            let game = raw.trim().to_owned();
            let invalid = game.is_empty() || game.len() > 260;
            if invalid {
                if let Some(ui) = weak.upgrade() {
                    let message = localized(
                        &shell.settings.borrow(),
                        "Nhập tên hoặc đường dẫn exe của game.",
                        "Enter a game exe name or path.",
                    );
                    ui.set_game_error(message.into());
                }
                return;
            }
            if shell
                .settings
                .borrow()
                .game_mode_apps
                .iter()
                .any(|entry| entry.eq_ignore_ascii_case(&game))
            {
                if let Some(ui) = weak.upgrade() {
                    let message = localized(
                        &shell.settings.borrow(),
                        "Game này đã có trong danh sách.",
                        "This game is already in the list.",
                    );
                    ui.set_game_error(message.into());
                }
                return;
            }
            shell
                .settings
                .borrow_mut()
                .game_mode_apps
                .push(game.clone());
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.set_game_error("".into());
                ui.set_game_highlight(game.into());
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_game_remove(move |raw| {
            let removed = {
                let mut settings = shell.settings.borrow_mut();
                settings
                    .game_mode_apps
                    .iter()
                    .position(|entry| entry == raw.as_str())
                    .map(|index| settings.game_mode_apps.remove(index))
                    .is_some()
            };
            if !removed {
                return;
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.set_game_error("".into());
                if ui.get_game_highlight() == raw {
                    ui.set_game_highlight("".into());
                }
                ui.invoke_settings_applied();
            }
        });
    }
    ui.on_open_spelling(|| {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("cmd")
                .args(["/c", "start", "", "ms-settings:spellchecking"])
                .spawn();
        }
    });
    ui.set_app_version(env!("CARGO_PKG_VERSION").into());
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_reset_settings(move || {
            {
                let mut settings = shell.settings.borrow_mut();
                let shortcuts = settings.shortcuts.clone();
                *settings = Settings::default();
                settings.shortcuts = shortcuts;
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                ui.set_accent_error("".into());
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
            }
        });
    }
}

pub fn apply_theme_to_component<C: ComponentHandle>(ui: &C, settings: &Settings)
where
    for<'a> Lang<'a>: slint::Global<'a, C>,
    for<'a> Theme<'a>: slint::Global<'a, C>,
{
    ui.global::<Lang>()
        .set_english(matches!(settings.ui_language, UiLanguage::English));
    let theme = ui.global::<Theme>();
    #[cfg(windows)]
    theme.set_text_scale(cino_ui::windows::text_scale_factor());
    theme.set_dark(match settings.color_mode {
        ColorMode::Dark => true,
        ColorMode::Light => false,
        ColorMode::Windows => windows_dark_mode().unwrap_or(true),
    });
    if let Some(accent) = cino_ui::color::parse_slint(&accent_hex(settings, theme.get_dark())) {
        theme.set_accent(accent);
    }
    theme.set_family(0);
}

pub fn apply_settings_to_onboarding(ui: &OnboardingWindow, settings: &Settings) {
    ui.set_input_method(match settings.input_method {
        InputMethod::Telex => 0,
        InputMethod::Vni => 1,
        InputMethod::SimpleTelex => 2,
    });
    ui.set_ui_language(match settings.ui_language {
        UiLanguage::English => 1,
        _ => 0,
    });
    ui.global::<Lang>()
        .set_english(matches!(settings.ui_language, UiLanguage::English));
    let theme = ui.global::<Theme>();
    #[cfg(windows)]
    theme.set_text_scale(cino_ui::windows::text_scale_factor());
    theme.set_dark(match settings.color_mode {
        ColorMode::Dark => true,
        ColorMode::Light => false,
        ColorMode::Windows => windows_dark_mode().unwrap_or(true),
    });
    let accent_text = if theme.get_dark() {
        &settings.accent_dark
    } else {
        &settings.accent_light
    };
    if let Some(accent) = cino_ui::color::parse_slint(accent_text) {
        theme.set_accent(accent);
    }
    theme.set_family(0);
}

#[cfg(windows)]
pub fn frame_config_for_theme(
    radius: f32,
    minimize: bool,
    resizable: bool,
) -> cino_ui::windows::FrameConfig {
    cino_ui::windows::FrameConfig {
        radius: radius as i32,
        corners: cino_ui::windows::CornerMode::Auto,
        minimize,
        maximize: false,
        resizable,
        ..Default::default()
    }
}

#[cfg(windows)]
pub fn bind_frame_for<C: ComponentHandle + 'static>(
    ui: &C,
    minimize: bool,
    resizable: bool,
    set_frame: impl Fn(&C, WindowFrame) + 'static,
) -> slint::Timer
where
    for<'a> Theme<'a>: slint::Global<'a, C>,
{
    let config = frame_config_for_theme(ui.global::<Theme>().get_r_window(), minimize, resizable);
    cino_ui::windows::bind_frame(ui, config, move |ui, config, state| {
        set_frame(
            ui,
            WindowFrame {
                native: state.native,
                active: state.active,
                maximized: state.maximized,
                resizable: config.resizable,
                minimize: config.minimize,
                maximize: config.maximize,
                radius: config.radius as f32,
                caption_height: config.caption_height as f32,
                button_width: config.button_width as f32,
                button_height: config.button_height as f32,
                hover_hit: state.hover_hit,
                pressed_hit: state.pressed_hit,
                smooth: state.smooth,
            },
        );
    })
}

#[cfg(windows)]
pub fn bind_native_frame(ui: &SettingsWindow) -> slint::Timer {
    let config = cino_ui::windows::FrameConfig {
        radius: ui.global::<Theme>().get_r_window() as i32,
        corners: cino_ui::windows::CornerMode::Auto,
        minimize: true,
        maximize: false,
        ..Default::default()
    };
    cino_ui::windows::bind_frame(ui, config, |ui, config, state| {
        ui.set_frame(WindowFrame {
            native: state.native,
            active: state.active,
            maximized: state.maximized,
            resizable: config.resizable,
            minimize: config.minimize,
            maximize: config.maximize,
            radius: config.radius as f32,
            caption_height: config.caption_height as f32,
            button_width: config.button_width as f32,
            button_height: config.button_height as f32,
            hover_hit: state.hover_hit,
            pressed_hit: state.pressed_hit,
            smooth: state.smooth,
        });
    })
}

#[cfg(windows)]
pub fn bind_onboarding_native_frame(ui: &OnboardingWindow) -> slint::Timer {
    let config = frame_config_for_theme(ui.global::<Theme>().get_r_window(), false, false);
    cino_ui::windows::bind_frame(ui, config, |ui, config, state| {
        ui.set_frame(WindowFrame {
            native: state.native,
            active: state.active,
            maximized: state.maximized,
            resizable: config.resizable,
            minimize: config.minimize,
            maximize: config.maximize,
            radius: config.radius as f32,
            caption_height: config.caption_height as f32,
            button_width: config.button_width as f32,
            button_height: config.button_height as f32,
            hover_hit: state.hover_hit,
            pressed_hit: state.pressed_hit,
            smooth: state.smooth,
        });
    })
}

pub fn wire_window_chrome(ui: &SettingsWindow) {
    let weak = ui.as_weak();
    ui.on_drag_window(move || {
        if let Some(ui) = weak.upgrade() {
            cino_ui::window::drag(ui.window());
        }
    });
    let weak = ui.as_weak();
    ui.on_resize_window(move |edge| {
        if let Some(ui) = weak.upgrade() {
            cino_ui::window::resize(ui.window(), edge);
        }
    });
    let weak = ui.as_weak();
    ui.on_minimize_window(move || {
        if let Some(ui) = weak.upgrade() {
            cino_ui::window::minimize(ui.window());
        }
    });
}
