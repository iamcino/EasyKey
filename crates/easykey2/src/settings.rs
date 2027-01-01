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
pub const SETTINGS_BACKUP_VALUE_NAME: &str = "SettingsJson.bak";

pub const MAX_SHORTCUTS: usize = 10_000;
pub const MAX_SHORTCUT_TRIGGER_BYTES: usize = 256;
pub const MAX_SHORTCUT_REPLACEMENT_BYTES: usize = 4096;
/// Maximum stored size of `SettingsJson` as a UTF-16 `REG_SZ` value (1 MiB).
pub const MAX_SETTINGS_BYTES: usize = 1024 * 1024;
/// Upper bound when copying an unreadable stored value into the backup.
#[cfg(windows)]
const MAX_BACKUP_BYTES: usize = 16 * 1024 * 1024;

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
    TooManyShortcuts { count: usize, max: usize },
    TooLarge { bytes: usize, max: usize },
    LoadFailed,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => write!(f, "settings json: {err}"),
            Self::Io(err) => write!(f, "settings io: {err}"),
            Self::Registry { operation, code } => {
                write!(f, "registry {operation} failed: win32 {code}")
            }
            Self::TooManyShortcuts { count, max } => {
                write!(f, "too many shortcuts: {count} (max {max})")
            }
            Self::TooLarge { bytes, max } => {
                write!(f, "settings too large: {bytes} bytes (max {max})")
            }
            Self::LoadFailed => {
                write!(f, "refusing to overwrite settings after a failed load")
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

/// Byte size of `text` when stored as a NUL-terminated UTF-16 `REG_SZ` value.
pub fn encoded_settings_bytes(text: &str) -> usize {
    (text.encode_utf16().count() + 1) * 2
}

/// Whether one shortcut entry satisfies the shared field limits.
pub fn valid_shortcut(trigger: &str, replacement: &str) -> bool {
    !trigger.is_empty()
        && trigger.len() <= MAX_SHORTCUT_TRIGGER_BYTES
        && replacement.len() <= MAX_SHORTCUT_REPLACEMENT_BYTES
        && !trigger.chars().any(char::is_whitespace)
}

/// Enforce the shared shortcut and storage-size limits before saving,
/// returning the serialized JSON blob when within bounds.
pub fn check_settings_limits(settings: &Settings) -> Result<String, SettingsError> {
    if settings.shortcuts.len() > MAX_SHORTCUTS {
        return Err(SettingsError::TooManyShortcuts {
            count: settings.shortcuts.len(),
            max: MAX_SHORTCUTS,
        });
    }
    let text = serialize_settings(settings)?;
    let bytes = encoded_settings_bytes(&text);
    if bytes > MAX_SETTINGS_BYTES {
        return Err(SettingsError::TooLarge {
            bytes,
            max: MAX_SETTINGS_BYTES,
        });
    }
    Ok(text)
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
    let mut out = Vec::with_capacity(rows.len().min(MAX_SHORTCUTS));
    let mut dropped = false;
    let mut truncated = false;
    for row in rows {
        if out.len() >= MAX_SHORTCUTS {
            truncated = true;
            break;
        }
        let valid = row.as_object().and_then(|entry| {
            let trigger = entry.get("trigger")?.as_str()?;
            let replacement = entry.get("replacement")?.as_str()?;
            if valid_shortcut(trigger, replacement) {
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
    if truncated {
        repair(key, "out-of-range", repairs);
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
    let mut settings = Settings {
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
    // Keep the longest shortcut prefix that still fits in MAX_SETTINGS_BYTES
    // when re-serialized with default fields populated.
    if !settings.shortcuts.is_empty()
        && text.len().saturating_mul(2).saturating_add(4096) > MAX_SETTINGS_BYTES
        && matches!(
            check_settings_limits(&settings),
            Err(SettingsError::TooLarge { .. })
        )
    {
        let mut lo = 0usize;
        let mut hi = settings.shortcuts.len();
        let all = settings.shortcuts.clone();
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            settings.shortcuts.clear();
            settings.shortcuts.extend_from_slice(&all[..mid]);
            if check_settings_limits(&settings).is_ok() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        settings.shortcuts.clear();
        settings.shortcuts.extend_from_slice(&all[..lo]);
        if !repairs
            .iter()
            .any(|r| r.field == "shortcuts" && r.reason == "out-of-range")
        {
            repair("shortcuts", "out-of-range", &mut repairs);
        }
    }
    LoadedSettings { settings, repairs }
}

pub fn serialize_settings(settings: &Settings) -> Result<String, SettingsError> {
    let mut normalized = settings.clone();
    normalized.schema_version = SETTINGS_SCHEMA_VERSION;
    serde_json::to_string(&normalized).map_err(SettingsError::Json)
}

/// Whether an existing backup string should be kept instead of replaced by
/// `candidate`. Protects a good backup from being overwritten by empty or
/// default-only values, or by an unreadable blob when the backup is clean.
fn should_keep_existing_str_backup(existing: Option<&str>, candidate: &str) -> bool {
    let Some(existing) = existing.filter(|text| !text.is_empty()) else {
        return false;
    };
    if candidate.is_empty() {
        return true;
    }
    if encoded_settings_bytes(candidate) <= MAX_SETTINGS_BYTES {
        let parsed = parse_settings_json(candidate);
        if parsed.repairs.is_empty() && parsed.settings == Settings::default() {
            return true;
        }
    }
    if encoded_settings_bytes(existing) <= MAX_SETTINGS_BYTES {
        let existing_parsed = parse_settings_json(existing);
        let existing_good =
            existing_parsed.repairs.is_empty() && existing_parsed.settings != Settings::default();
        if existing_good {
            let candidate_unreadable = encoded_settings_bytes(candidate) > MAX_SETTINGS_BYTES
                || serde_json::from_str::<Value>(candidate)
                    .ok()
                    .and_then(|v| v.as_object().map(|_| ()))
                    .is_none();
            if candidate_unreadable {
                return true;
            }
        }
    }
    false
}

#[derive(Default)]
struct MemoryState {
    blob: Option<String>,
    backup: Option<String>,
    fail_load: bool,
    load_failed: bool,
    backup_before_overwrite: bool,
}

/// In-memory store used by unit tests and by the IPC loopback stub.
pub struct MemorySettingsStore {
    state: Mutex<MemoryState>,
}

impl MemorySettingsStore {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(MemoryState::default()),
        }
    }

    pub fn seed_raw(&self, raw: &str) {
        let mut state = self.state.lock().expect("memory settings poisoned");
        state.blob = Some(raw.to_string());
    }

    pub fn raw(&self) -> Option<String> {
        self.state
            .lock()
            .expect("memory settings poisoned")
            .blob
            .clone()
    }

    pub fn backup_raw(&self) -> Option<String> {
        self.state
            .lock()
            .expect("memory settings poisoned")
            .backup
            .clone()
    }

    pub fn seed_backup(&self, raw: &str) {
        let mut state = self.state.lock().expect("memory settings poisoned");
        state.backup = Some(raw.to_string());
    }

    pub fn set_fail_load(&self, fail: bool) {
        let mut state = self.state.lock().expect("memory settings poisoned");
        state.fail_load = fail;
    }
}

impl Default for MemorySettingsStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsStore for MemorySettingsStore {
    fn load(&self) -> Result<LoadedSettings, SettingsError> {
        let mut state = self.state.lock().expect("memory settings poisoned");
        if state.fail_load {
            state.load_failed = true;
            return Err(SettingsError::Registry {
                operation: "read-value",
                code: 5,
            });
        }
        state.load_failed = false;
        let loaded = match state.blob.as_deref() {
            None => LoadedSettings {
                settings: Settings::default(),
                repairs: Vec::new(),
            },
            Some("") => LoadedSettings {
                settings: Settings::default(),
                repairs: vec![SettingsRepair {
                    field: SETTINGS_VALUE_NAME,
                    reason: "wrong-type",
                }],
            },
            Some(raw) if encoded_settings_bytes(raw) > MAX_SETTINGS_BYTES => LoadedSettings {
                settings: Settings::default(),
                repairs: vec![SettingsRepair {
                    field: SETTINGS_VALUE_NAME,
                    reason: "out-of-range",
                }],
            },
            Some(raw) => parse_settings_json(raw),
        };
        state.backup_before_overwrite = !loaded.repairs.is_empty();
        Ok(loaded)
    }

    fn save(&self, settings: &Settings) -> Result<(), SettingsError> {
        let mut state = self.state.lock().expect("memory settings poisoned");
        if state.load_failed {
            return Err(SettingsError::LoadFailed);
        }
        let raw = check_settings_limits(settings)?;
        if state.backup_before_overwrite {
            if let Some(current) = state.blob.as_deref() {
                if !should_keep_existing_str_backup(state.backup.as_deref(), current) {
                    state.backup = Some(current.to_string());
                }
            }
        }
        state.blob = Some(raw);
        state.backup_before_overwrite = false;
        Ok(())
    }
}

#[cfg(windows)]
pub mod registry {
    use super::*;
    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::System::Registry::*;

    #[derive(Default)]
    struct StoreState {
        load_failed: bool,
        backup_before_overwrite: bool,
    }

    struct RawRegValue {
        kind: u32,
        bytes: Vec<u8>,
    }

    impl RawRegValue {
        fn as_reg_sz(&self) -> Option<String> {
            if self.kind != REG_SZ || self.bytes.len() > MAX_SETTINGS_BYTES {
                return None;
            }
            let mut units: Vec<u16> = self
                .bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            if units.last() == Some(&0) {
                units.pop();
            }
            Some(String::from_utf16_lossy(&units))
        }
    }

    fn should_keep_existing_reg_backup(
        existing: Option<&RawRegValue>,
        candidate: &RawRegValue,
    ) -> bool {
        let Some(existing) = existing.filter(|v| !v.bytes.is_empty()) else {
            return false;
        };
        if candidate.bytes.is_empty() {
            return true;
        }
        match (existing.as_reg_sz(), candidate.as_reg_sz()) {
            (Some(existing_str), Some(candidate_str)) => {
                should_keep_existing_str_backup(Some(&existing_str), &candidate_str)
            }
            (Some(existing_str), None) => {
                let parsed = parse_settings_json(&existing_str);
                parsed.repairs.is_empty() && parsed.settings != Settings::default()
            }
            _ => false,
        }
    }

    pub struct RegistrySettingsStore {
        subkey: String,
        state: Mutex<StoreState>,
    }

    impl RegistrySettingsStore {
        pub fn production() -> Self {
            Self {
                subkey: SETTINGS_REGISTRY_ROOT.to_string(),
                state: Mutex::new(StoreState::default()),
            }
        }

        pub fn at(subkey: impl Into<String>) -> Self {
            Self {
                subkey: subkey.into(),
                state: Mutex::new(StoreState::default()),
            }
        }

        fn wide(text: &str) -> Vec<u16> {
            text.encode_utf16().chain(std::iter::once(0)).collect()
        }

        pub(super) fn record_load_error(&self) {
            self.state
                .lock()
                .expect("registry settings poisoned")
                .load_failed = true;
        }

        fn record_load_ok(&self, needs_backup: bool) {
            let mut state = self.state.lock().expect("registry settings poisoned");
            state.load_failed = false;
            state.backup_before_overwrite = needs_backup;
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

        fn read_raw_value(
            key: HKEY,
            name: &str,
            max_bytes: usize,
        ) -> Result<Option<RawRegValue>, SettingsError> {
            let value = Self::wide(name);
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
                return Ok(None);
            }
            if size_status != 0 {
                return Err(SettingsError::Registry {
                    operation: "query-size",
                    code: size_status as u32,
                });
            }
            if bytes as usize > max_bytes {
                return Err(SettingsError::TooLarge {
                    bytes: bytes as usize,
                    max: max_bytes,
                });
            }
            if bytes == 0 {
                return Ok(Some(RawRegValue {
                    kind,
                    bytes: Vec::new(),
                }));
            }
            let mut buf = vec![0u8; bytes as usize];
            let mut actual = bytes;
            let read_status = unsafe {
                RegQueryValueExW(
                    key,
                    value.as_ptr(),
                    std::ptr::null_mut(),
                    &mut kind,
                    buf.as_mut_ptr(),
                    &mut actual,
                )
            };
            if read_status != 0 {
                return Err(SettingsError::Registry {
                    operation: "read-value",
                    code: read_status as u32,
                });
            }
            buf.truncate(actual as usize);
            Ok(Some(RawRegValue { kind, bytes: buf }))
        }

        fn write_raw_value(
            key: HKEY,
            name: &str,
            kind: u32,
            bytes: &[u8],
        ) -> Result<(), SettingsError> {
            let value = Self::wide(name);
            let status = unsafe {
                RegSetValueExW(
                    key,
                    value.as_ptr(),
                    0,
                    kind,
                    bytes.as_ptr(),
                    bytes.len() as u32,
                )
            };
            if status != 0 {
                return Err(SettingsError::Registry {
                    operation: "write-value",
                    code: status as u32,
                });
            }
            Ok(())
        }

        fn backup_current_value(key: HKEY) -> Result<(), SettingsError> {
            let Some(current) = Self::read_raw_value(key, SETTINGS_VALUE_NAME, MAX_BACKUP_BYTES)?
            else {
                return Ok(());
            };
            let existing_backup =
                Self::read_raw_value(key, SETTINGS_BACKUP_VALUE_NAME, MAX_BACKUP_BYTES)
                    .ok()
                    .flatten();
            if should_keep_existing_reg_backup(existing_backup.as_ref(), &current) {
                return Ok(());
            }
            Self::write_raw_value(
                key,
                SETTINGS_BACKUP_VALUE_NAME,
                current.kind,
                &current.bytes,
            )
        }

        pub fn delete_test_tree(&self) {
            let subkey = Self::wide(&self.subkey);
            unsafe {
                let _ = RegDeleteKeyW(HKEY_CURRENT_USER, subkey.as_ptr());
            }
        }

        #[cfg(test)]
        pub(crate) fn seed_raw_for_test(&self, name: &str, kind: u32, bytes: &[u8]) {
            let key = self.open(true).expect("open test registry key");
            assert!(!key.is_null());
            let res = Self::write_raw_value(key, name, kind, bytes);
            unsafe { RegCloseKey(key) };
            res.expect("write test registry value");
        }

        #[cfg(test)]
        pub(crate) fn read_raw_for_test(&self, name: &str) -> Option<(u32, Vec<u8>)> {
            let key = self.open(false).expect("open test registry key");
            if key.is_null() {
                return None;
            }
            let res = Self::read_raw_value(key, name, MAX_BACKUP_BYTES)
                .expect("read test registry value");
            unsafe { RegCloseKey(key) };
            res.map(|v| (v.kind, v.bytes))
        }
    }

    impl SettingsStore for RegistrySettingsStore {
        fn load(&self) -> Result<LoadedSettings, SettingsError> {
            let key = match self.open(false) {
                Ok(key) => key,
                Err(err) => {
                    self.record_load_error();
                    return Err(err);
                }
            };
            if key.is_null() {
                self.record_load_ok(false);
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
                self.record_load_ok(false);
                return Ok(LoadedSettings {
                    settings: Settings::default(),
                    repairs: Vec::new(),
                });
            }
            if size_status != 0 {
                unsafe { RegCloseKey(key) };
                self.record_load_error();
                return Err(SettingsError::Registry {
                    operation: "query-size",
                    code: size_status as u32,
                });
            }
            if kind != REG_SZ || bytes == 0 || bytes as usize > MAX_SETTINGS_BYTES {
                unsafe { RegCloseKey(key) };
                let reason = if bytes as usize > MAX_SETTINGS_BYTES {
                    "out-of-range"
                } else {
                    "wrong-type"
                };
                self.record_load_ok(true);
                return Ok(LoadedSettings {
                    settings: Settings::default(),
                    repairs: vec![SettingsRepair {
                        field: SETTINGS_VALUE_NAME,
                        reason,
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
                self.record_load_error();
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
            let loaded = parse_settings_json(&text);
            self.record_load_ok(!loaded.repairs.is_empty());
            Ok(loaded)
        }

        fn save(&self, settings: &Settings) -> Result<(), SettingsError> {
            let (load_failed, backup_needed) = {
                let state = self.state.lock().expect("registry settings poisoned");
                (state.load_failed, state.backup_before_overwrite)
            };
            if load_failed {
                return Err(SettingsError::LoadFailed);
            }
            let text = check_settings_limits(settings)?;
            let key = self.open(true)?;
            if key.is_null() {
                return Err(SettingsError::Registry {
                    operation: "create-key",
                    code: 0,
                });
            }
            if backup_needed {
                if let Err(err) = Self::backup_current_value(key) {
                    unsafe { RegCloseKey(key) };
                    return Err(err);
                }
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
            self.state
                .lock()
                .expect("registry settings poisoned")
                .backup_before_overwrite = false;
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

    #[test]
    fn oversized_shortcuts_on_load_keeps_first_rows_up_to_limit() {
        let rows: Vec<Value> = (0..(MAX_SHORTCUTS + 5))
            .map(|i| serde_json::json!({"trigger": format!("t{i}"), "replacement": "x"}))
            .collect();
        let raw = serde_json::json!({
            "schema_version": 1,
            "mode": "ev",
            "shortcuts": rows,
        })
        .to_string();
        let loaded = parse_settings_json(&raw);
        assert_eq!(loaded.settings.mode, Mode::Mixed);
        assert_eq!(loaded.settings.shortcuts.len(), MAX_SHORTCUTS);
        assert_eq!(loaded.settings.shortcuts[0].trigger, "t0");
        assert_eq!(
            loaded.settings.shortcuts[MAX_SHORTCUTS - 1].trigger,
            format!("t{}", MAX_SHORTCUTS - 1)
        );
        assert!(loaded
            .repairs
            .iter()
            .any(|r| r.field == "shortcuts" && r.reason == "out-of-range"));
    }

    #[test]
    fn sparse_json_near_size_limit_trims_trailing_shortcuts_to_stay_saveable() {
        let filler = "a".repeat(2000);
        let mut rows = Vec::new();
        loop {
            let i = rows.len();
            rows.push(serde_json::json!({"trigger": format!("t{i}"), "replacement": &filler}));
            let candidate = serde_json::json!({ "shortcuts": rows }).to_string();
            if encoded_settings_bytes(&candidate) > MAX_SETTINGS_BYTES - 5000 {
                break;
            }
        }
        let small = "b".repeat(100);
        let mut raw = serde_json::json!({ "shortcuts": rows }).to_string();
        loop {
            let i = rows.len();
            rows.push(serde_json::json!({"trigger": format!("t{i}"), "replacement": &small}));
            let candidate = serde_json::json!({ "shortcuts": rows }).to_string();
            if encoded_settings_bytes(&candidate) > MAX_SETTINGS_BYTES {
                rows.pop();
                break;
            }
            raw = candidate;
        }
        assert!(encoded_settings_bytes(&raw) <= MAX_SETTINGS_BYTES);
        assert!(encoded_settings_bytes(&raw) > MAX_SETTINGS_BYTES - 1000);
        let loaded = parse_settings_json(&raw);
        assert!(!loaded.settings.shortcuts.is_empty());
        assert!(loaded.settings.shortcuts.len() < rows.len());
        assert_eq!(loaded.settings.shortcuts[0].trigger, "t0");
        assert!(check_settings_limits(&loaded.settings).is_ok());
        assert!(loaded
            .repairs
            .iter()
            .any(|r| r.field == "shortcuts" && r.reason == "out-of-range"));
    }

    #[test]
    fn save_enforces_shortcut_count_and_utf16_byte_limits() {
        let store = MemorySettingsStore::new();
        let initial = Settings {
            mode: Mode::Mixed,
            ..Settings::default()
        };
        store.save(&initial).unwrap();

        let mut too_many = initial.clone();
        too_many.shortcuts = (0..(MAX_SHORTCUTS + 1))
            .map(|i| ShortcutEntry {
                trigger: format!("t{i}"),
                replacement: "x".into(),
            })
            .collect();
        assert!(matches!(
            store.save(&too_many),
            Err(SettingsError::TooManyShortcuts {
                count,
                max: MAX_SHORTCUTS,
            }) if count == MAX_SHORTCUTS + 1
        ));
        assert_eq!(store.load().unwrap().settings, initial);

        // Fewer than MAX_SHORTCUTS rows, but UTF-16 REG_SZ size exceeds 1 MiB.
        let mut too_large = initial.clone();
        let big = "a".repeat(3000);
        too_large.shortcuts = (0..200)
            .map(|i| ShortcutEntry {
                trigger: format!("k{i}"),
                replacement: big.clone(),
            })
            .collect();
        assert!(too_large.shortcuts.len() < MAX_SHORTCUTS);
        assert!(matches!(
            store.save(&too_large),
            Err(SettingsError::TooLarge {
                max: MAX_SETTINGS_BYTES,
                ..
            })
        ));
        assert_eq!(store.load().unwrap().settings, initial);
    }

    #[test]
    fn unreadable_and_repaired_values_are_backed_up_once_without_clobbering_with_defaults() {
        // Invalid JSON is backed up on first overwrite, not replaced by later saves.
        let store = MemorySettingsStore::new();
        let broken = "{not json user-shortcuts";
        store.seed_raw(broken);
        let loaded = store.load().unwrap();
        assert_eq!(loaded.settings, Settings::default());
        assert!(!loaded.repairs.is_empty());
        assert_eq!(store.backup_raw(), None);

        let first = Settings {
            mode: Mode::Mixed,
            ..Settings::default()
        };
        store.save(&first).unwrap();
        assert_eq!(store.backup_raw().as_deref(), Some(broken));

        let second = Settings::default();
        store.save(&second).unwrap();
        assert_eq!(store.backup_raw().as_deref(), Some(broken));

        // Even after a reload of the clean defaults, a later save keeps the backup.
        let reloaded = store.load().unwrap();
        assert!(reloaded.repairs.is_empty());
        store.save(&Settings::default()).unwrap();
        assert_eq!(store.backup_raw().as_deref(), Some(broken));

        // Oversized (> 1 MiB) stored value is backed up intact before first overwrite.
        let big_store = MemorySettingsStore::new();
        let oversized = format!(
            r#"{{"pad":"{}"}}"#,
            "x".repeat(MAX_SETTINGS_BYTES / 2 + 100)
        );
        assert!(encoded_settings_bytes(&oversized) > MAX_SETTINGS_BYTES);
        big_store.seed_raw(&oversized);
        let loaded = big_store.load().unwrap();
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.repairs[0].reason, "out-of-range");
        big_store.save(&Settings::default()).unwrap();
        assert_eq!(big_store.backup_raw().as_deref(), Some(oversized.as_str()));
        big_store.save(&first).unwrap();
        assert_eq!(big_store.backup_raw().as_deref(), Some(oversized.as_str()));

        // A repaired value (> 10,000 shortcuts) is backed up raw before first overwrite.
        let repaired_store = MemorySettingsStore::new();
        let rows: Vec<Value> = (0..(MAX_SHORTCUTS + 2))
            .map(|i| serde_json::json!({"trigger": format!("t{i}"), "replacement": "x"}))
            .collect();
        let raw_many = serde_json::json!({"shortcuts": rows}).to_string();
        repaired_store.seed_raw(&raw_many);
        let loaded = repaired_store.load().unwrap();
        assert_eq!(loaded.settings.shortcuts.len(), MAX_SHORTCUTS);
        repaired_store.save(&loaded.settings).unwrap();
        assert_eq!(
            repaired_store.backup_raw().as_deref(),
            Some(raw_many.as_str())
        );

        // An existing clean non-default backup is not replaced by empty/corrupt/default data.
        let preserved = MemorySettingsStore::new();
        let good = serialize_settings(&first).unwrap();
        preserved.seed_backup(&good);
        preserved.seed_raw("{corrupt");
        let _ = preserved.load().unwrap();
        preserved.save(&Settings::default()).unwrap();
        assert_eq!(preserved.backup_raw().as_deref(), Some(good.as_str()));
    }

    #[test]
    fn failed_load_refuses_to_overwrite_stored_value() {
        let store = MemorySettingsStore::new();
        let saved = Settings {
            mode: Mode::English,
            input_method: InputMethod::Vni,
            shortcuts: vec![ShortcutEntry {
                trigger: "ko".into(),
                replacement: "không".into(),
            }],
            ..Settings::default()
        };
        store.save(&saved).unwrap();
        store.set_fail_load(true);
        assert!(store.load().is_err());

        // Even once the store becomes readable again, saving fallback defaults is refused.
        store.set_fail_load(false);
        assert!(matches!(
            store.save(&Settings::default()),
            Err(SettingsError::LoadFailed)
        ));

        // A successful load restores normal saving and proves the original value survived.
        let loaded = store.load().unwrap();
        assert_eq!(loaded.settings, saved);
        store.save(&loaded.settings).unwrap();
    }

    #[test]
    fn data_saved_by_2_2_1_loads_without_repairs() {
        let v221 = r#"{
            "schema_version":1,
            "mode":"ev",
            "input_method":"vni",
            "encoding":"unicode",
            "default_mode":"v",
            "default_encoding":"unicode",
            "app_choices":[{"app":"code.exe","mode":"e","encoding":"unicode"}],
            "combining_marks":false,
            "free_mark":true,
            "shortcuts":[{"trigger":"ko","replacement":"không"},{"trigger":"vn","replacement":"Việt Nam"}],
            "shortcuts_enabled":true,
            "match_shortcut_case":true,
            "shortcuts_in_english":false,
            "quick_typing":false,
            "first_consonants":false,
            "last_consonants":false,
            "sentence_caps":true,
            "smart_typing":true,
            "esc_restore":true,
            "correct_previous":true,
            "private_words":true,
            "learn_corrections":false,
            "per_app_mode":true,
            "switch_notice":true,
            "sounds":true,
            "ui_language":"vi",
            "color_mode":"dark",
            "material":"ink",
            "classic":true,
            "season":"tet",
            "start_with_windows":true,
            "run_as_admin":false,
            "warn_other_ime":true,
            "choose_keyboard":true,
            "tray_icon":true,
            "auto_update":true,
            "install_updates":false,
            "modern_marks":true,
            "only_two_modes":false,
            "switch_keys":"Ctrl+Shift",
            "convert_keys":"Ctrl+Alt+U",
            "game_mode_apps":["League of Legends.exe"],
            "off_apps":["KeePassXC.exe"],
            "onboarding_completed":true
        }"#;
        let loaded = parse_settings_json(v221);
        assert!(loaded.repairs.is_empty(), "{:?}", loaded.repairs);
        assert_eq!(loaded.settings.mode, Mode::Mixed);
        assert_eq!(loaded.settings.input_method, InputMethod::Vni);
        assert_eq!(loaded.settings.default_mode, Mode::Vietnamese);
        assert_eq!(loaded.settings.app_choices.len(), 1);
        assert_eq!(loaded.settings.shortcuts.len(), 2);
        assert_eq!(loaded.settings.material, MaterialKind::Ink);
        assert!(loaded.settings.classic);
        assert_eq!(loaded.settings.season, Season::Tet);
        assert_eq!(loaded.settings.switch_keys, "Ctrl+Shift");
        assert_eq!(loaded.settings.convert_keys, "Ctrl+Alt+U");
        assert!(loaded.settings.onboarding_completed);

        let store = MemorySettingsStore::new();
        store.save(&loaded.settings).unwrap();
        assert_eq!(store.load().unwrap().settings, loaded.settings);
    }

    #[cfg(windows)]
    struct IsolatedRegistryKey(registry::RegistrySettingsStore);

    #[cfg(windows)]
    impl IsolatedRegistryKey {
        fn new(name: &str) -> Self {
            // Separate sibling key under HKCU\Software so HKCU\Software\EasyKey2 is never touched.
            let subkey = format!(r"Software\EasyKey2-Test-{}-{name}", std::process::id());
            let store = registry::RegistrySettingsStore::at(subkey);
            store.delete_test_tree();
            Self(store)
        }
    }

    #[cfg(windows)]
    impl Drop for IsolatedRegistryKey {
        fn drop(&mut self) {
            self.0.delete_test_tree();
        }
    }

    #[cfg(windows)]
    #[test]
    fn registry_backs_up_unreadable_and_oversized_once_and_enforces_save_limits() {
        use windows_sys::Win32::System::Registry::{REG_DWORD, REG_SZ};

        let utf16_bytes = |text: &str| -> Vec<u8> {
            text.encode_utf16()
                .chain(std::iter::once(0))
                .flat_map(u16::to_le_bytes)
                .collect()
        };

        // 1. Invalid JSON backed up once, not overwritten by second save or reload.
        {
            let key = IsolatedRegistryKey::new("invalid-json");
            let broken = utf16_bytes("{broken user data");
            key.0
                .seed_raw_for_test(SETTINGS_VALUE_NAME, REG_SZ, &broken);
            let loaded = key.0.load().unwrap();
            assert_eq!(loaded.settings, Settings::default());
            assert!(!loaded.repairs.is_empty());
            assert!(key
                .0
                .read_raw_for_test(SETTINGS_BACKUP_VALUE_NAME)
                .is_none());

            let first = Settings {
                mode: Mode::Mixed,
                ..Settings::default()
            };
            key.0.save(&first).unwrap();
            assert_eq!(
                key.0.read_raw_for_test(SETTINGS_BACKUP_VALUE_NAME),
                Some((REG_SZ, broken.clone()))
            );
            key.0.save(&Settings::default()).unwrap();
            assert_eq!(
                key.0.read_raw_for_test(SETTINGS_BACKUP_VALUE_NAME),
                Some((REG_SZ, broken.clone()))
            );
            let reloaded = key.0.load().unwrap();
            assert!(reloaded.repairs.is_empty());
            key.0.save(&Settings::default()).unwrap();
            assert_eq!(
                key.0.read_raw_for_test(SETTINGS_BACKUP_VALUE_NAME),
                Some((REG_SZ, broken))
            );
        }

        // 2. Oversized (> 1 MiB) REG_SZ backed up raw on first overwrite.
        {
            let key = IsolatedRegistryKey::new("oversized");
            let huge = format!(
                r#"{{"pad":"{}"}}"#,
                "x".repeat(MAX_SETTINGS_BYTES / 2 + 128)
            );
            let huge_bytes = utf16_bytes(&huge);
            assert!(huge_bytes.len() > MAX_SETTINGS_BYTES);
            key.0
                .seed_raw_for_test(SETTINGS_VALUE_NAME, REG_SZ, &huge_bytes);
            let loaded = key.0.load().unwrap();
            assert_eq!(loaded.settings, Settings::default());
            assert_eq!(loaded.repairs[0].reason, "out-of-range");
            key.0.save(&Settings::default()).unwrap();
            assert_eq!(
                key.0.read_raw_for_test(SETTINGS_BACKUP_VALUE_NAME),
                Some((REG_SZ, huge_bytes))
            );
        }

        // 3. Wrong registry value type (REG_DWORD) backed up raw with its original type.
        {
            let key = IsolatedRegistryKey::new("wrong-type");
            let dword = 42u32.to_le_bytes().to_vec();
            key.0
                .seed_raw_for_test(SETTINGS_VALUE_NAME, REG_DWORD, &dword);
            let loaded = key.0.load().unwrap();
            assert_eq!(loaded.settings, Settings::default());
            key.0.save(&Settings::default()).unwrap();
            assert_eq!(
                key.0.read_raw_for_test(SETTINGS_BACKUP_VALUE_NAME),
                Some((REG_DWORD, dword))
            );
        }

        // 4. Save refuses > MAX_SHORTCUTS and > MAX_SETTINGS_BYTES without touching stored value.
        {
            let key = IsolatedRegistryKey::new("save-limits");
            let initial = Settings {
                mode: Mode::English,
                ..Settings::default()
            };
            key.0.save(&initial).unwrap();

            let mut too_many = initial.clone();
            too_many.shortcuts = (0..(MAX_SHORTCUTS + 1))
                .map(|i| ShortcutEntry {
                    trigger: format!("t{i}"),
                    replacement: "x".into(),
                })
                .collect();
            assert!(matches!(
                key.0.save(&too_many),
                Err(SettingsError::TooManyShortcuts { .. })
            ));
            assert_eq!(key.0.load().unwrap().settings, initial);

            let mut too_large = initial.clone();
            let big = "a".repeat(3000);
            too_large.shortcuts = (0..200)
                .map(|i| ShortcutEntry {
                    trigger: format!("k{i}"),
                    replacement: big.clone(),
                })
                .collect();
            assert!(matches!(
                key.0.save(&too_large),
                Err(SettingsError::TooLarge { .. })
            ));
            assert_eq!(key.0.load().unwrap().settings, initial);
        }

        // 5. After a failed load, RegistrySettingsStore refuses to overwrite stored settings.
        {
            let key = IsolatedRegistryKey::new("load-failed");
            let initial = Settings {
                mode: Mode::Mixed,
                shortcuts: vec![ShortcutEntry {
                    trigger: "ko".into(),
                    replacement: "không".into(),
                }],
                ..Settings::default()
            };
            key.0.save(&initial).unwrap();
            key.0.record_load_error();
            assert!(matches!(
                key.0.save(&Settings::default()),
                Err(SettingsError::LoadFailed)
            ));
            let loaded = key.0.load().unwrap();
            assert_eq!(loaded.settings, initial);
            key.0.save(&loaded.settings).unwrap();
        }
    }
}
