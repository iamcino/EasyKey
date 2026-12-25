# Settings from EasyKey Legacy

Requirements: `R-MIG-*` in [`../requirements.md`](../requirements.md) §3A.
Code: `crates/easykey2/src/legacy_import.rs`.

## 1. Rules

- The person asks for it. It never runs by itself, and it can be done at
  any time after EasyKey is installed.
- Legacy writes a copy of its settings, from 1.6.8 on. EasyKey only reads
  that file and nothing else of Legacy.

## 2. The file

`%LOCALAPPDATA%\EasyKey Legacy\settings-export.json`, UTF-8, 16 MB at most:

```json
{
  "format": "easykey-settings",
  "version": 1,
  "input_method": "telex",
  "encoding": "unicode",
  "mode": "vietnamese",
  "free_mark": false,
  "shortcuts": [{ "from": "ko", "to": "không" }],
  "per_app_mode": true,
  "apps": [{ "app": "code.exe", "mode": "english", "encoding": "unicode" }]
}
```

| Key | Values |
|---|---|
| `input_method` | `telex`, `vni`, `simple_telex` |
| `encoding` | `unicode`, `unicode_combining`, `tcvn3`, `vni_windows` |
| `mode` | `vietnamese`, `mixed`, `english` |
| `free_mark`, `modern_marks`, `smart_typing`, `esc_restore`, `quick_typing`, `first_consonants`, `last_consonants`, `sentence_caps`, `shortcuts_enabled`, `shortcuts_in_english`, `match_shortcut_case`, `per_app_mode` | `true`, `false` |

Any key can be missing. A missing or unknown one leaves the setting of EasyKey
as it is. Another `format` or `version` is refused.

## 3. What happens

- **Settings** take the value of Legacy. With `per_app_mode` on, `encoding` and
  `mode` are those of the app that was in front, so only the list of apps is
  taken, not these two.
- **Shortcuts** are added. Where both have an entry, the one in EasyKey stays.
- **Apps** are added in the same way.
- A **preview** names every change first. Cancel, Esc and X change nothing.
- All of it is **one write** of the settings, with what is needed to undo it.
- **Undo** takes back what is still as the import left it.
- Importing again changes nothing. No shortcut, app name or value is logged.

## 4. What never carries

Start with Windows, run as administrator, updates, the switch keys, the game
list, and window positions: the installer asks for them, or they belong to one
program.
