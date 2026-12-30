//! Typed settings storage for the EasyKey 2.0 shell.
//!
//! The registry value is one JSON blob so a value write is the atomic unit.
//! The shell is the single writer; TIPs receive snapshots over IPC rather
//! than opening the root themselves.

use crate::apps::{AppChoice, MAX_APP_CHOICES};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fmt;
use std::sync::Mutex;

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;
pub const SETTINGS_REGISTRY_ROOT: &str = r"Software\EasyKey2";
pub const SETTINGS_VALUE_NAME: &str = "SettingsJson";

macro_rules! setting_enum {
    ($name:ident, $default:expr, $($variant:ident => $wire:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $wire)] $variant),+
        }

        impl $name {
            pub fn parse_wire(text: &str) -> Option<Self> {
                match text {
                    $($wire => Some(Self::$variant),)+
                    _ => None,
                }
            }

            pub fn as_wire(self) -> &'static str {
                match self {
                    $(Self::$variant => $wire),+
                }
            }
        }

        impl Default for $name {
            fn default() -> Self {
                $default
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_wire())
            }
        }
    };
}

setting_enum!(Mode, Mode::Vietnamese,
    Vietnamese => "v",
    Mixed => "ev",
    English => "e",
);
setting_enum!(Season, Season::None,
    None => "none",
    Christmas => "christmas",
    Tet => "tet",
);

impl Season {
    fn is_none(&self) -> bool {
        *self == Season::None
    }
}

setting_enum!(InputMethod, InputMethod::Telex,
    Telex => "telex",
    Vni => "vni",
    SimpleTelex => "simple-telex",
);
setting_enum!(Encoding, Encoding::Unicode,
    Unicode => "unicode",
    Tcvn3 => "tcvn3",
    VniWindows => "vni-windows",
);
setting_enum!(UiLanguage, UiLanguage::Windows,
    Windows => "windows",
    Vietnamese => "vi",
    English => "en",
);
setting_enum!(MaterialKind, MaterialKind::Porcelain,
    Porcelain => "porcelain",
    Glass => "glass",
    Paper => "paper",
    Ink => "ink",
    Cinder => "cinder",
);
setting_enum!(ColorMode, ColorMode::Windows,
    Windows => "windows",
    Light => "light",
    Dark => "dark",
);
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutEntry {
    pub trigger: String,
    pub replacement: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Settings {
    pub schema_version: u32,
    pub mode: Mode,
    pub input_method: InputMethod,
    pub encoding: Encoding,
    pub default_mode: Mode,
    pub default_encoding: Encoding,
    pub app_choices: Vec<AppChoice>,
    /// Unicode with the tone as a character of its own.
    pub combining_marks: bool,
    pub free_mark: bool,
    pub shortcuts: Vec<ShortcutEntry>,
    pub shortcuts_enabled: bool,
    pub match_shortcut_case: bool,
    pub shortcuts_in_english: bool,
    pub quick_typing: bool,
    pub first_consonants: bool,
    pub last_consonants: bool,
    pub sentence_caps: bool,
    pub smart_typing: bool,
    pub esc_restore: bool,
    pub correct_previous: bool,
    pub private_words: bool,
    pub learn_corrections: bool,
    pub per_app_mode: bool,
    pub switch_notice: bool,
    pub sounds: bool,
    pub ui_language: UiLanguage,
    pub color_mode: ColorMode,
    /// What the windows are made of.
    pub material: MaterialKind,
    /// The clean look, in place of the material and the season.
    pub classic: bool,
    /// This one in place of the material, in its days.
    #[serde(skip_serializing_if = "Season::is_none")]
    pub season: Season,
    pub start_with_windows: bool,
    pub run_as_admin: bool,
    pub warn_other_ime: bool,
    /// Choose EasyKey among the keyboards of Windows (`keyboard.rs`).
    pub choose_keyboard: bool,
    /// The icon beside the clock. Without it EasyKey opens from the Start menu.
    pub tray_icon: bool,
    pub auto_update: bool,
    /// Install what the check finds, without a click.
    pub install_updates: bool,
    pub modern_marks: bool,
    pub only_two_modes: bool,
    pub switch_keys: String,
    /// Turns the copied text into Unicode. Empty: no keys.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub convert_keys: String,
    pub game_mode_apps: Vec<String>,
    /// Apps EasyKey leaves alone.
    pub off_apps: Vec<String>,
    pub onboarding_completed: bool,
    /// The last import from EasyKey Legacy, while it can be undone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported: Option<crate::legacy_import::Undo>,
}

impl Settings {
    /// Auto is the language of Windows: Vietnamese there, English for every
    /// other one.
    pub fn in_english(&self) -> bool {
        match self.ui_language {
            UiLanguage::Vietnamese => false,
            UiLanguage::English => true,
            #[cfg(windows)]
            UiLanguage::Windows => !cino_ui::windows::windows_is_vietnamese(),
            #[cfg(not(windows))]
            UiLanguage::Windows => false,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            mode: Mode::Vietnamese,
            input_method: InputMethod::Telex,
            encoding: Encoding::Unicode,
            default_mode: Mode::Vietnamese,
            default_encoding: Encoding::Unicode,
            app_choices: Vec::new(),
            combining_marks: false,
            free_mark: false,
            shortcuts: Vec::new(),
            shortcuts_enabled: true,
            match_shortcut_case: false,
            shortcuts_in_english: false,
            quick_typing: false,
            first_consonants: false,
            last_consonants: false,
            sentence_caps: false,
            smart_typing: true,
            esc_restore: true,
            correct_previous: true,
            private_words: false,
            learn_corrections: false,
            per_app_mode: true,
            switch_notice: true,
            sounds: false,
            ui_language: UiLanguage::Windows,
            color_mode: ColorMode::Windows,
            material: MaterialKind::Porcelain,
            classic: false,
            season: Season::None,
            start_with_windows: true,
            run_as_admin: false,
            warn_other_ime: true,
            choose_keyboard: true,
            tray_icon: true,
            auto_update: true,
            install_updates: false,
            modern_marks: false,
            only_two_modes: false,
            switch_keys: "Alt+Z".into(),
            convert_keys: String::new(),
            game_mode_apps: ["League of Legends.exe", "TFTClient-Win64-Shipping.exe"]
                .map(String::from)
                .to_vec(),
            // They type names and passwords into other apps by themselves.
            off_apps: [
                "KeePass.exe",
                "KeePassXC.exe",
                "Bitwarden.exe",
                "1Password.exe",
            ]
            .map(String::from)
            .to_vec(),
            onboarding_completed: false,
            imported: None,
        }
    }
}

/// One repair applied while loading. `field` is a schema key; the stored
/// content is deliberately never copied into this record or into logs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsRepair {
    pub field: &'static str,
    pub reason: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoadedSettings {
    pub settings: Settings,
    pub repairs: Vec<SettingsRepair>,
}

#[derive(Debug)]
pub enum SettingsError {
    Json(serde_json::Error),
    Io(std::io::Error),
    Registry { operation: &'static str, code: u32 },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => write!(f, "settings json: {err}"),
            Self::Io(err) => write!(f, "settings io: {err}"),
            Self::Registry { operation, code } => {
                write!(f, "registry {operation} failed: win32 {code}")
            }
        }
    }
}

impl std::error::Error for SettingsError {}

impl From<serde_json::Error> for SettingsError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

impl From<std::io::Error> for SettingsError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

pub trait SettingsStore {
    fn load(&self) -> Result<LoadedSettings, SettingsError>;
    fn save(&self, settings: &Settings) -> Result<(), SettingsError>;
}

fn repair(field: &'static str, reason: &'static str, repairs: &mut Vec<SettingsRepair>) {
    repairs.push(SettingsRepair { field, reason });
}

fn obj_bool(
    obj: &Map<String, Value>,
    key: &'static str,
    default: bool,
    repairs: &mut Vec<SettingsRepair>,
) -> bool {
    match obj.get(key) {
        None => default,
        Some(Value::Bool(value)) => *value,
        Some(_) => {
            repair(key, "wrong-type", repairs);
            default
        }
    }
}

fn obj_string(
    obj: &Map<String, Value>,
    key: &'static str,
    default: &str,
    repairs: &mut Vec<SettingsRepair>,
) -> String {
    match obj.get(key) {
        None => default.to_string(),
        Some(Value::String(value)) if !value.is_empty() && value.len() <= 256 => value.clone(),
        Some(Value::String(_)) => {
            repair(key, "out-of-range", repairs);
            default.to_string()
        }
        Some(_) => {
            repair(key, "wrong-type", repairs);
            default.to_string()
        }
    }
}

fn obj_enum<T>(
    obj: &Map<String, Value>,
    key: &'static str,
    default: T,
    parse: fn(&str) -> Option<T>,
    repairs: &mut Vec<SettingsRepair>,
) -> T {
    match obj.get(key) {
        None => default,
        Some(Value::String(value)) => match parse(value) {
            Some(parsed) => parsed,
            None => {
                repair(key, "out-of-range", repairs);
                default
            }
        },
        Some(_) => {
            repair(key, "wrong-type", repairs);
            default
        }
    }
}

fn obj_shortcuts(
    obj: &Map<String, Value>,
    key: &'static str,
    repairs: &mut Vec<SettingsRepair>,
) -> Vec<ShortcutEntry> {
    let Some(value) = obj.get(key) else {
        return Vec::new();
    };
    let Some(rows) = value.as_array() else {
        repair(key, "wrong-type", repairs);
        return Vec::new();
    };
    if rows.len() > 10_000 {
        repair(key, "out-of-range", repairs);
        return Vec::new();
    }
    let mut out = Vec::with_capacity(rows.len());
    let mut dropped = false;
    for row in rows {
        let valid = row.as_object().and_then(|entry| {
            let trigger = entry.get("trigger")?.as_str()?;
            let replacement = entry.get("replacement")?.as_str()?;
            if !trigger.is_empty()
                && trigger.len() <= 256
                && replacement.len() <= 4096
                && !trigger.chars().any(char::is_whitespace)
            {
                Some(ShortcutEntry {
                    trigger: trigger.to_string(),
                    replacement: replacement.to_string(),
                })
            } else {
                None
            }
        });
        if let Some(entry) = valid {
            out.push(entry);
        } else {
            dropped = true;
        }
    }
    if dropped {
        repair(key, "invalid-entry", repairs);
    }
    out
}

fn obj_app_choices(
    obj: &Map<String, Value>,
    key: &'static str,
    repairs: &mut Vec<SettingsRepair>,
) -> Vec<AppChoice> {
    let Some(value) = obj.get(key) else {
        return Vec::new();
    };
    let Some(rows) = value.as_array() else {
        repair(key, "wrong-type", repairs);
        return Vec::new();
    };
    let mut out: Vec<AppChoice> = rows
        .iter()
        .filter_map(|row| serde_json::from_value(row.clone()).ok())
        .filter(|choice: &AppChoice| !choice.app.is_empty() && choice.app.len() <= 260)
        .collect();
    if out.len() != rows.len() {
        repair(key, "invalid-entry", repairs);
    }
    out.drain(..out.len().saturating_sub(MAX_APP_CHOICES));
    out
}

fn obj_string_list(
    obj: &Map<String, Value>,
    key: &'static str,
    default: Vec<String>,
    repairs: &mut Vec<SettingsRepair>,
) -> Vec<String> {
    let Some(value) = obj.get(key) else {
        return default;
    };
    let Some(rows) = value.as_array() else {
        repair(key, "wrong-type", repairs);
        return default;
    };
    let mut out = Vec::new();
    let mut dropped = false;
    for row in rows {
        match row.as_str() {
            Some(text) if !text.is_empty() && text.len() <= 260 => out.push(text.to_string()),
            _ => dropped = true,
        }
    }
    if dropped {
        repair(key, "invalid-entry", repairs);
    }
    out
}

/// Parse the persisted blob leniently, one typed field at a time. A bad
/// field never discards valid neighboring settings.
pub fn parse_settings_json(text: &str) -> LoadedSettings {
    let defaults = Settings::default();
    let mut repairs = Vec::new();
    let parsed = serde_json::from_str::<Value>(text);
    let Ok(value) = parsed else {
        repair("settings-json", "invalid-json", &mut repairs);
        return LoadedSettings {
            settings: defaults,
            repairs,
        };
    };
    let Some(obj) = value.as_object() else {
        repair("settings-json", "wrong-type", &mut repairs);
        return LoadedSettings {
            settings: defaults,
            repairs,
        };
    };
    if obj.contains_key("schema_version") {
        match obj.get("schema_version").and_then(Value::as_u64) {
            Some(1) => {}
            Some(_) => repair("schema_version", "out-of-range", &mut repairs),
            None => repair("schema_version", "wrong-type", &mut repairs),
        }
    }
    // Up to 2.0.4 there was one season.
    let old_season = if obj_bool(obj, "christmas", false, &mut repairs) {
        Season::Christmas
    } else {
        Season::None
    };
    let mode = obj_enum(obj, "mode", defaults.mode, Mode::parse_wire, &mut repairs);
    let encoding = obj_enum(
        obj,
        "encoding",
        defaults.encoding,
        Encoding::parse_wire,
        &mut repairs,
    );
    let settings = Settings {
        schema_version: SETTINGS_SCHEMA_VERSION,
        mode,
        encoding,
        default_mode: obj_enum(obj, "default_mode", mode, Mode::parse_wire, &mut repairs),
        default_encoding: obj_enum(
            obj,
            "default_encoding",
            encoding,
            Encoding::parse_wire,
            &mut repairs,
        ),
        app_choices: obj_app_choices(obj, "app_choices", &mut repairs),
        input_method: obj_enum(
            obj,
            "input_method",
            defaults.input_method,
            InputMethod::parse_wire,
            &mut repairs,
        ),
        combining_marks: obj_bool(
            obj,
            "combining_marks",
            defaults.combining_marks,
            &mut repairs,
        ),
        free_mark: obj_bool(obj, "free_mark", defaults.free_mark, &mut repairs),
        shortcuts: obj_shortcuts(obj, "shortcuts", &mut repairs),
        shortcuts_enabled: obj_bool(
            obj,
            "shortcuts_enabled",
            defaults.shortcuts_enabled,
            &mut repairs,
        ),
        match_shortcut_case: obj_bool(
            obj,
            "match_shortcut_case",
            defaults.match_shortcut_case,
            &mut repairs,
        ),
        shortcuts_in_english: obj_bool(
            obj,
            "shortcuts_in_english",
            defaults.shortcuts_in_english,
            &mut repairs,
        ),
        quick_typing: obj_bool(obj, "quick_typing", defaults.quick_typing, &mut repairs),
        first_consonants: obj_bool(
            obj,
            "first_consonants",
            defaults.first_consonants,
            &mut repairs,
        ),
        last_consonants: obj_bool(
            obj,
            "last_consonants",
            defaults.last_consonants,
            &mut repairs,
        ),
        sentence_caps: obj_bool(obj, "sentence_caps", defaults.sentence_caps, &mut repairs),
        smart_typing: obj_bool(obj, "smart_typing", defaults.smart_typing, &mut repairs),
        esc_restore: obj_bool(obj, "esc_restore", defaults.esc_restore, &mut repairs),
        correct_previous: obj_bool(
            obj,
            "correct_previous",
            defaults.correct_previous,
            &mut repairs,
        ),
        private_words: obj_bool(obj, "private_words", defaults.private_words, &mut repairs),
        learn_corrections: obj_bool(
            obj,
            "learn_corrections",
            defaults.learn_corrections,
            &mut repairs,
        ),
        per_app_mode: obj_bool(obj, "per_app_mode", defaults.per_app_mode, &mut repairs),
        switch_notice: obj_bool(obj, "switch_notice", defaults.switch_notice, &mut repairs),
        sounds: obj_bool(obj, "sounds", defaults.sounds, &mut repairs),
        ui_language: obj_enum(
            obj,
            "ui_language",
            defaults.ui_language,
            UiLanguage::parse_wire,
            &mut repairs,
        ),
        color_mode: obj_enum(
            obj,
            "color_mode",
            defaults.color_mode,
            ColorMode::parse_wire,
            &mut repairs,
        ),
        material: obj_enum(
            obj,
            "material",
            defaults.material,
            MaterialKind::parse_wire,
            &mut repairs,
        ),
        classic: obj_bool(obj, "classic", defaults.classic, &mut repairs),
        season: obj_enum(obj, "season", old_season, Season::parse_wire, &mut repairs),
        start_with_windows: obj_bool(
            obj,
            "start_with_windows",
            defaults.start_with_windows,
            &mut repairs,
        ),
        run_as_admin: obj_bool(obj, "run_as_admin", defaults.run_as_admin, &mut repairs),
        warn_other_ime: obj_bool(obj, "warn_other_ime", defaults.warn_other_ime, &mut repairs),
        choose_keyboard: obj_bool(
            obj,
            "choose_keyboard",
            defaults.choose_keyboard,
            &mut repairs,
        ),
        tray_icon: obj_bool(obj, "tray_icon", defaults.tray_icon, &mut repairs),
        auto_update: obj_bool(obj, "auto_update", defaults.auto_update, &mut repairs),
        install_updates: obj_bool(
            obj,
            "install_updates",
            defaults.install_updates,
            &mut repairs,
        ),
        modern_marks: obj_bool(obj, "modern_marks", defaults.modern_marks, &mut repairs),
        only_two_modes: obj_bool(obj, "only_two_modes", defaults.only_two_modes, &mut repairs),
        switch_keys: obj_string(obj, "switch_keys", &defaults.switch_keys, &mut repairs),
        convert_keys: obj_string(obj, "convert_keys", &defaults.convert_keys, &mut repairs),
        game_mode_apps: obj_string_list(
            obj,
            "game_mode_apps",
            defaults.game_mode_apps,
            &mut repairs,
        ),
        off_apps: obj_string_list(obj, "off_apps", defaults.off_apps, &mut repairs),
        onboarding_completed: obj_bool(
            obj,
            "onboarding_completed",
            defaults.onboarding_completed,
            &mut repairs,
        ),
        imported: obj
            .get("imported")
            .and_then(|undo| serde_json::from_value(undo.clone()).ok()),
    };
    LoadedSettings { settings, repairs }
}

pub fn serialize_settings(settings: &Settings) -> Result<String, SettingsError> {
    let mut normalized = settings.clone();
    normalized.schema_version = SETTINGS_SCHEMA_VERSION;
    serde_json::to_string(&normalized).map_err(SettingsError::Json)
}

/// In-memory store used by unit tests and by the IPC loopback stub.
pub struct MemorySettingsStore {
    blob: Mutex<Option<String>>,
}

impl MemorySettingsStore {
    pub fn new() -> Self {
        Self {
            blob: Mutex::new(None),
        }
    }

    pub fn seed_raw(&self, raw: &str) {
        *self.blob.lock().expect("memory settings poisoned") = Some(raw.to_string());
    }
}

impl Default for MemorySettingsStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsStore for MemorySettingsStore {
    fn load(&self) -> Result<LoadedSettings, SettingsError> {
        let blob = self.blob.lock().expect("memory settings poisoned").clone();
        Ok(match blob {
            Some(raw) => parse_settings_json(&raw),
            None => LoadedSettings {
                settings: Settings::default(),
                repairs: Vec::new(),
            },
        })
    }

    fn save(&self, settings: &Settings) -> Result<(), SettingsError> {
        let raw = serialize_settings(settings)?;
        *self.blob.lock().expect("memory settings poisoned") = Some(raw);
        Ok(())
    }
}

#[cfg(windows)]
pub mod registry {
    use super::*;
    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::System::Registry::*;

    pub struct RegistrySettingsStore {
        subkey: String,
    }

    impl RegistrySettingsStore {
        pub fn production() -> Self {
            Self {
                subkey: SETTINGS_REGISTRY_ROOT.to_string(),
            }
        }

        pub fn at(subkey: impl Into<String>) -> Self {
            Self {
                subkey: subkey.into(),
            }
        }

        fn wide(text: &str) -> Vec<u16> {
            text.encode_utf16().chain(std::iter::once(0)).collect()
        }

        fn open(&self, write: bool) -> Result<HKEY, SettingsError> {
            let subkey = Self::wide(&self.subkey);
            let mut key: HKEY = std::ptr::null_mut();
            let access = if write {
                KEY_READ | KEY_WRITE
            } else {
                KEY_READ
            };
            let status = if write {
                unsafe { RegCreateKeyW(HKEY_CURRENT_USER, subkey.as_ptr(), &mut key) }
            } else {
                unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, access, &mut key) }
            };
            if status == ERROR_FILE_NOT_FOUND && !write {
                return Ok(std::ptr::null_mut());
            }
            if status != 0 {
                return Err(SettingsError::Registry {
                    operation: if write { "create-key" } else { "open-key" },
                    code: status as u32,
                });
            }
            Ok(key)
        }

        pub fn delete_test_tree(&self) {
            let subkey = Self::wide(&self.subkey);
            unsafe {
                let _ = RegDeleteKeyW(HKEY_CURRENT_USER, subkey.as_ptr());
            }
        }
    }

    impl SettingsStore for RegistrySettingsStore {
        fn load(&self) -> Result<LoadedSettings, SettingsError> {
            let key = self.open(false)?;
            if key.is_null() {
                return Ok(LoadedSettings {
                    settings: Settings::default(),
                    repairs: Vec::new(),
                });
            }
            let value = Self::wide(SETTINGS_VALUE_NAME);
            let mut kind = 0u32;
            let mut bytes = 0u32;
            let size_status = unsafe {
                RegQueryValueExW(
                    key,
                    value.as_ptr(),
                    std::ptr::null_mut(),
                    &mut kind,
                    std::ptr::null_mut(),
                    &mut bytes,
                )
            };
            if size_status == ERROR_FILE_NOT_FOUND {
                unsafe { RegCloseKey(key) };
                return Ok(LoadedSettings {
                    settings: Settings::default(),
                    repairs: Vec::new(),
                });
            }
            if size_status != 0 {
                unsafe { RegCloseKey(key) };
                return Err(SettingsError::Registry {
                    operation: "query-size",
                    code: size_status as u32,
                });
            }
            if kind != REG_SZ || bytes == 0 || bytes > 1024 * 1024 {
                unsafe { RegCloseKey(key) };
                return Ok(LoadedSettings {
                    settings: Settings::default(),
                    repairs: vec![SettingsRepair {
                        field: SETTINGS_VALUE_NAME,
                        reason: "wrong-type",
                    }],
                });
            }
            let mut raw = vec![0u16; (bytes as usize).div_ceil(2)];
            let mut actual = bytes;
            let read_status = unsafe {
                RegQueryValueExW(
                    key,
                    value.as_ptr(),
                    std::ptr::null_mut(),
                    &mut kind,
                    raw.as_mut_ptr() as *mut u8,
                    &mut actual,
                )
            };
            unsafe { RegCloseKey(key) };
            if read_status != 0 {
                return Err(SettingsError::Registry {
                    operation: "read-value",
                    code: read_status as u32,
                });
            }
            let units = actual as usize / 2;
            raw.truncate(units);
            if raw.last() == Some(&0) {
                raw.pop();
            }
            let text = String::from_utf16_lossy(&raw);
            Ok(parse_settings_json(&text))
        }

        fn save(&self, settings: &Settings) -> Result<(), SettingsError> {
            let text = serialize_settings(settings)?;
            let key = self.open(true)?;
            if key.is_null() {
                return Err(SettingsError::Registry {
                    operation: "create-key",
                    code: 0,
                });
            }
            let value = Self::wide(SETTINGS_VALUE_NAME);
            let wide = Self::wide(&text);
            let status = unsafe {
                RegSetValueExW(
                    key,
                    value.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr() as *const u8,
                    (wide.len() * 2) as u32,
                )
            };
            unsafe { RegCloseKey(key) };
            if status != 0 {
                return Err(SettingsError::Registry {
                    operation: "write-value",
                    code: status as u32,
                });
            }
            Ok(())
        }
    }
}

pub fn log_repairs(repairs: &[SettingsRepair]) {
    for item in repairs {
        tracing::warn!(
            field = item.field,
            reason = item.reason,
            "settings value repaired to default"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_spec_baseline() {
        let s = Settings::default();
        assert_eq!(s.mode, Mode::Vietnamese);
        assert_eq!(s.input_method, InputMethod::Telex);
        assert_eq!(s.encoding, Encoding::Unicode);
        assert!(!s.free_mark);
        assert!(s.shortcuts.is_empty());
        assert!(s.smart_typing);
        assert!(s.esc_restore);
        assert!(s.per_app_mode);
        assert!(s.auto_update);
        assert!(!s.install_updates);
        assert!(s.start_with_windows);
        assert!(s.warn_other_ime);
        assert!(s.choose_keyboard);
        assert!(s.tray_icon);
        assert!(!s.modern_marks);
        assert!(!s.only_two_modes);
        assert!(!s.shortcuts_in_english);
    }

    #[test]
    fn christmas_of_an_older_version_stays_chosen() {
        let season = |json: &str| parse_settings_json(json).settings.season;
        assert_eq!(season(r#"{"christmas": true}"#), Season::Christmas);
        assert_eq!(season(r#"{"christmas": false}"#), Season::None);
        assert_eq!(season(r#"{"season": "tet"}"#), Season::Tet);
    }

    #[test]
    fn memory_store_round_trips_typed_settings() {
        let store = MemorySettingsStore::new();
        let mut settings = Settings {
            mode: Mode::Mixed,
            input_method: InputMethod::Vni,
            smart_typing: false,
            ..Settings::default()
        };
        settings.shortcuts.push(ShortcutEntry {
            trigger: "ko".into(),
            replacement: "không".into(),
        });
        store.save(&settings).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.settings, settings);
        assert!(loaded.repairs.is_empty());
    }

    #[test]
    fn invalid_json_falls_back_to_defaults_without_content() {
        let loaded = parse_settings_json("{not json user-secret");
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.repairs.len(), 1);
        assert_eq!(loaded.repairs[0].field, "settings-json");
        let rendered = format!("{:?}", loaded.repairs);
        assert!(!rendered.contains("user-secret"));
    }

    #[test]
    fn one_bad_field_does_not_discard_valid_neighbors() {
        let raw = r#"{
            "schema_version": 1,
            "mode": "not-a-mode",
            "material": "no-such-material",
            "input_method": "vni",
            "smart_typing": false,
            "switch_notice": false
        }"#;
        let loaded = parse_settings_json(raw);
        assert_eq!(loaded.settings.mode, Mode::Vietnamese);
        assert_eq!(loaded.settings.input_method, InputMethod::Vni);
        assert!(!loaded.settings.smart_typing);
        assert!(!loaded.settings.switch_notice);
        assert!(loaded.repairs.iter().any(|r| r.field == "mode"));
        assert!(loaded.repairs.iter().any(|r| r.field == "material"));
    }

    #[cfg(windows)]
    #[test]
    fn registry_store_round_trips_and_cleans_up() {
        let unique = format!(
            r"Software\EasyKey2\Test-{}-{}",
            std::process::id(),
            "roundtrip"
        );
        let store = registry::RegistrySettingsStore::at(&unique);
        store.delete_test_tree();
        let settings = Settings {
            mode: Mode::English,
            esc_restore: false,
            ..Settings::default()
        };
        store.save(&settings).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.settings, settings);
        assert!(loaded.repairs.is_empty());
        store.delete_test_tree();
        let missing = store.load().unwrap();
        assert_eq!(missing.settings, Settings::default());
    }
}
