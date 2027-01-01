//! Settings from EasyKey Legacy (`docs/design/settings-migration.md`).
//!
//! Legacy writes its settings to a file in a format that both agree on.
//! EasyKey only reads it, shows what would change, and changes that when the
//! person says so. All of it is one write of the settings, so there is no
//! half of an import, and it can be undone.

use crate::apps::AppChoice;
use crate::settings::{parse_settings_json, serialize_settings, Settings, ShortcutEntry};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// What an import changed, to take it back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Undo {
    /// The settings by name, before and after.
    changed: Map<String, Value>,
    shortcuts: Vec<ShortcutEntry>,
    apps: Vec<AppChoice>,
}

/// An import that nobody has asked for yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub settings: Settings,
    undo: Undo,
    /// Entries that EasyKey has too, with another text. Its own stay.
    kept_shortcuts: usize,
}

/// Names that mean the same in both.
const SWITCHES: [&str; 12] = [
    "free_mark",
    "modern_marks",
    "smart_typing",
    "esc_restore",
    "quick_typing",
    "first_consonants",
    "last_consonants",
    "sentence_caps",
    "shortcuts_enabled",
    "shortcuts_in_english",
    "match_shortcut_case",
    "per_app_mode",
];

fn mode(value: &Value) -> Option<&'static str> {
    match value.as_str()? {
        "vietnamese" => Some("v"),
        "mixed" => Some("ev"),
        "english" => Some("e"),
        _ => None,
    }
}

/// The encoding, and whether each tone is a character of its own.
fn encoding(value: &Value) -> Option<(&'static str, bool)> {
    match value.as_str()? {
        "unicode" => Some(("unicode", false)),
        "unicode_combining" => Some(("unicode", true)),
        "tcvn3" => Some(("tcvn3", false)),
        "vni_windows" => Some(("vni-windows", false)),
        _ => None,
    }
}

/// What the file of Legacy would change, or `None` if it is not one.
/// Something in it that EasyKey does not know stays as it is here.
pub fn plan(file: &str, now: &Settings) -> Option<Plan> {
    let file: Value = serde_json::from_str(file.trim_start_matches('\u{feff}')).ok()?;
    if file.get("format")? != "easykey-settings" || file.get("version")? != 1 {
        return None;
    }
    let mut wanted: Vec<(&str, Value)> = Vec::new();
    match file.get("input_method").and_then(Value::as_str) {
        Some(method @ ("telex" | "vni")) => wanted.push(("input_method", method.into())),
        Some("simple_telex") => wanted.push(("input_method", "simple-telex".into())),
        _ => {}
    }
    // Where each app has its own, these two are only those of the app that was
    // in front: TCVN3 for one old program must not become the encoding of all.
    let of_all = file.get("per_app_mode") != Some(&Value::Bool(true));
    let general = |name: &str| file.get(name).filter(|_| of_all);
    if let Some((encoding, combining)) = general("encoding").and_then(encoding) {
        wanted.push(("encoding", encoding.into()));
        wanted.push(("default_encoding", encoding.into()));
        wanted.push(("combining_marks", combining.into()));
    }
    if let Some(mode) = general("mode").and_then(mode) {
        wanted.push(("mode", mode.into()));
        wanted.push(("default_mode", mode.into()));
    }
    for name in SWITCHES {
        if let Some(on) = file.get(name).and_then(Value::as_bool) {
            wanted.push((name, on.into()));
        }
    }

    let rows = |name: &str| {
        file.get(name)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    let mut undo = Undo::default();
    let mut kept_shortcuts = 0;
    let mut known: std::collections::HashMap<String, String> = now
        .shortcuts
        .iter()
        .map(|entry| (entry.trigger.clone(), entry.replacement.clone()))
        .collect();
    for row in rows("shortcuts") {
        let text = |name| row.get(name).and_then(Value::as_str);
        let (Some(from), Some(to)) = (text("from"), text("to")) else {
            continue;
        };
        match known.get(from) {
            Some(own) => kept_shortcuts += usize::from(own != to),
            None => {
                known.insert(from.to_owned(), to.to_owned());
                undo.shortcuts.push(ShortcutEntry {
                    trigger: from.to_owned(),
                    replacement: to.to_owned(),
                });
            }
        }
    }
    let mut apps: HashSet<String> = now.app_choices.iter().map(|own| own.app.clone()).collect();
    for row in rows("apps") {
        let Some(app) = row.get("app").and_then(Value::as_str) else {
            continue;
        };
        let app = app.to_lowercase();
        let mode = row.get("mode").and_then(mode);
        let encoding = row.get("encoding").and_then(encoding);
        if (mode, encoding) != (None, None) && apps.insert(app.clone()) {
            undo.apps.push(AppChoice {
                app,
                mode: mode.and_then(crate::settings::Mode::parse_wire),
                encoding: encoding
                    .and_then(|(name, _)| crate::settings::Encoding::parse_wire(name)),
            });
        }
    }

    // Through the same checks as settings that are loaded.
    let mut next = now.clone();
    next.shortcuts.extend(undo.shortcuts.iter().cloned());
    // The oldest go when there are too many: these are older than its own.
    next.app_choices.splice(..0, undo.apps.iter().cloned());
    let mut next = as_map(&next)?;
    let before = as_map(now)?;
    for (name, value) in wanted {
        if before.get(name) != Some(&value) {
            let was = before.get(name).cloned().unwrap_or(Value::Null);
            undo.changed
                .insert(name.into(), [was, value.clone()].into());
            next.insert(name.into(), value);
        }
    }
    let loaded = parse_settings_json(&Value::Object(next).to_string());
    let mut settings = loaded.settings;
    let own = now.shortcuts.len();
    let shortcuts_overflowed = loaded
        .repairs
        .iter()
        .any(|repair| repair.field == "shortcuts" && repair.reason == "out-of-range");
    // Leave its own table untouched if the imported rows exceed the shared limits.
    if shortcuts_overflowed || settings.shortcuts.len() < own {
        settings.shortcuts = now.shortcuts.clone();
    }
    undo.shortcuts = settings.shortcuts[own..].to_vec();
    undo.apps.retain(|app| settings.app_choices.contains(app));
    settings.imported = Some(undo.clone());
    if !undo.shortcuts.is_empty() && crate::settings::check_settings_limits(&settings).is_err() {
        settings.shortcuts = now.shortcuts.clone();
        undo.shortcuts.clear();
        settings.imported = Some(undo.clone());
    }
    Some(Plan {
        settings,
        undo,
        kept_shortcuts,
    })
}

fn as_map(settings: &Settings) -> Option<Map<String, Value>> {
    match serde_json::from_str(&serialize_settings(settings).ok()?).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

/// The settings without the last import. What the person changed after it
/// stays.
pub fn undone(now: &Settings) -> Settings {
    let mut settings = now.clone();
    let Some(undo) = settings.imported.take() else {
        return settings;
    };
    let added: HashSet<(&str, &str)> = undo
        .shortcuts
        .iter()
        .map(|entry| (entry.trigger.as_str(), entry.replacement.as_str()))
        .collect();
    settings
        .shortcuts
        .retain(|entry| !added.contains(&(&entry.trigger, &entry.replacement)));
    settings.app_choices.retain(|app| !undo.apps.contains(app));
    let Some(mut map) = as_map(&settings) else {
        return settings;
    };
    for (name, change) in &undo.changed {
        if map.get(name) == change.get(1) {
            if let Some(was) = change.get(0) {
                map.insert(name.clone(), was.clone());
            }
        }
    }
    parse_settings_json(&Value::Object(map).to_string()).settings
}

impl Plan {
    /// Both programs are set the same.
    pub fn is_empty(&self) -> bool {
        self.undo == Undo::default()
    }

    /// What will change, one line for each thing.
    pub fn preview(&self, english: bool) -> String {
        let t = |vi: &'static str, en: &'static str| if english { en } else { vi };
        let changed = |name| self.undo.changed.contains_key(name);
        let settings = &self.settings;
        let mut lines = Vec::new();
        if changed("input_method") {
            use crate::settings::InputMethod::*;
            let method = match settings.input_method {
                Telex => "Telex",
                Vni => "VNI",
                SimpleTelex => "Simple Telex",
            };
            lines.push(format!("{}: {method}", t("Kiểu gõ", "Input method")));
        }
        if changed("encoding") || changed("combining_marks") {
            use crate::settings::Encoding::*;
            let encoding = match settings.encoding {
                Unicode if settings.combining_marks => t("Unicode tổ hợp", "Combining Unicode"),
                Unicode => "Unicode",
                Tcvn3 => "TCVN3",
                VniWindows => "VNI Windows",
            };
            lines.push(format!("{}: {encoding}", t("Bảng mã", "Encoding")));
        }
        if changed("mode") || changed("default_mode") {
            use crate::settings::Mode::*;
            let mode = match settings.default_mode {
                Vietnamese => t("Tiếng Việt", "Vietnamese"),
                Mixed => t("Anh-Việt", "Mixed"),
                English => t("Tiếng Anh", "English"),
            };
            lines.push(format!("{}: {mode}", t("Chế độ", "Mode")));
        }
        let names = [
            t("Đặt dấu tự do", "Free mark placement"),
            t("Đặt dấu kiểu mới", "Modern mark placement"),
            t("Gõ thông minh", "Smart typing"),
            t("Esc trả lại phím vừa gõ", "Esc puts back the keys typed"),
            t("Gõ nhanh phụ âm", "Quick consonants"),
            t("Phụ âm đầu nhanh", "Quick first consonants"),
            t("Phụ âm cuối nhanh", "Quick last consonants"),
            t("Viết hoa đầu câu", "Capital at the start of a sentence"),
            t("Gõ tắt", "Shortcuts"),
            t("Gõ tắt cả ở chế độ E", "Shortcuts in English mode"),
            t("Gõ tắt theo chữ hoa", "Match capitals in shortcuts"),
            t("Nhớ chế độ theo ứng dụng", "Remember the mode of each app"),
        ];
        for (key, name) in SWITCHES.into_iter().zip(names) {
            if let Some(change) = self.undo.changed.get(key) {
                let on = change.get(1) == Some(&Value::Bool(true));
                let state = if on {
                    t("bật", "on")
                } else {
                    t("tắt", "off")
                };
                lines.push(format!("{name}: {state}"));
            }
        }
        let count = |many: usize, vi: &str, one: &str, more: &str| {
            let name = if !english {
                vi
            } else if many == 1 {
                one
            } else {
                more
            };
            format!("{many} {name}")
        };
        if !self.undo.shortcuts.is_empty() {
            let added = count(
                self.undo.shortcuts.len(),
                "mục gõ tắt",
                "shortcut",
                "shortcuts",
            );
            lines.push(format!("{} {added}", t("Thêm", "Add")));
        }
        if self.kept_shortcuts > 0 {
            let kept = count(self.kept_shortcuts, "mục gõ tắt", "shortcut", "shortcuts");
            lines.push(match english {
                true => format!("{kept} in both: the one of EasyKey stays"),
                false => format!("{kept} có ở cả hai bên: giữ của EasyKey"),
            });
        }
        if !self.undo.apps.is_empty() {
            let apps = count(self.undo.apps.len(), "ứng dụng", "app", "apps");
            lines.push(format!("{} {apps}", t("Lựa chọn riêng cho", "Choices for")));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Encoding, InputMethod, Mode};

    const FILE: &str = r#"{
        "format": "easykey-settings", "version": 1, "app_version": "1.6.8",
        "input_method": "vni", "encoding": "unicode_combining", "mode": "mixed",
        "free_mark": true, "smart_typing": "yes", "esc_restore": true, "new_thing": 5,
        "shortcuts": [
            {"from": "ko", "to": "không"},
            {"from": "vn", "to": "Việt \"Nam\"\nđẹp"},
            {"from": "a b", "to": "x"},
            {"from": "dc"}
        ],
        "apps": [
            {"app": "Code.exe", "mode": "english"},
            {"app": "word.exe", "mode": "klingon"}
        ]
    }"#;

    fn mine() -> Settings {
        Settings {
            shortcuts: vec![ShortcutEntry {
                trigger: "ko".into(),
                replacement: "không có".into(),
            }],
            sounds: false,
            ..Settings::default()
        }
    }

    #[test]
    fn what_is_known_arrives_and_the_rest_stays() {
        let plan = plan(FILE, &mine()).unwrap();
        let settings = &plan.settings;
        assert_eq!(settings.input_method, InputMethod::Vni);
        assert_eq!(settings.encoding, Encoding::Unicode);
        assert!(settings.combining_marks && settings.free_mark);
        assert!(settings.smart_typing && !settings.sounds);
        assert_eq!(settings.mode, Mode::Mixed);
        let shortcuts: Vec<_> = settings.shortcuts.iter().map(|s| &*s.replacement).collect();
        assert_eq!(shortcuts, ["không có", "Việt \"Nam\"\nđẹp"]);
        assert_eq!(settings.app_choices.len(), 1);
        assert_eq!(settings.app_choices[0].app, "code.exe");
        assert_eq!(
            plan.preview(false),
            "Kiểu gõ: VNI\nBảng mã: Unicode tổ hợp\nChế độ: Anh-Việt\nĐặt dấu tự do: bật\n\
             Thêm 1 mục gõ tắt\n1 mục gõ tắt có ở cả hai bên: giữ của EasyKey\n\
             Lựa chọn riêng cho 1 ứng dụng"
        );
    }

    #[test]
    fn a_second_import_changes_nothing() {
        let first = plan(FILE, &mine()).unwrap();
        assert!(!first.is_empty());
        assert!(plan(FILE, &first.settings).unwrap().is_empty());
    }

    #[test]
    fn undo_restores_all_but_what_was_changed_since() {
        let imported = plan(FILE, &mine()).unwrap().settings;
        // Also after a restart.
        let saved = serialize_settings(&imported).unwrap();
        let imported = parse_settings_json(&saved).settings;
        assert_eq!(undone(&imported), mine());

        let mut later = imported;
        later.free_mark = false;
        later.input_method = InputMethod::SimpleTelex;
        later.shortcuts[1].replacement = "Việt Nam".into();
        let undone = undone(&later);
        assert_eq!(undone.input_method, InputMethod::SimpleTelex);
        assert_eq!(undone.shortcuts.len(), 2);
        assert_eq!(undone.mode, Mode::Vietnamese);
    }

    #[test]
    fn another_file_is_refused() {
        for file in [
            "",
            "[]",
            r#"{"format": "x", "version": 1}"#,
            r#"{"format": "easykey-settings", "version": 2}"#,
        ] {
            assert_eq!(plan(file, &mine()), None);
        }
    }

    #[test]
    fn the_app_in_front_does_not_decide_for_all() {
        let file = FILE.replace("\"free_mark\"", "\"per_app_mode\": true, \"free_mark\"");
        let settings = plan(&file, &mine()).unwrap().settings;
        assert_eq!(settings.mode, mine().mode);
        assert!(!settings.combining_marks && settings.free_mark);
        assert_eq!(settings.app_choices.len(), 1);
    }

    #[test]
    fn a_table_that_is_too_long_leaves_its_own() {
        let rows: Vec<Value> = (0..10_001)
            .map(|i| serde_json::json!({"from": format!("t{i}"), "to": "x"}))
            .collect();
        let file = serde_json::json!({
            "format": "easykey-settings", "version": 1, "shortcuts": rows,
        });
        let plan = plan(&file.to_string(), &mine()).unwrap();
        assert_eq!(plan.settings.shortcuts, mine().shortcuts);
        assert!(plan.is_empty());
    }
}
