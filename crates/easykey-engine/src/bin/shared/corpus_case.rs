//! Shared corpus line-protocol parsing for the `ek-*` binaries.
//!
//! Source of truth, moved verbatim from `ek-replay.rs` on main
//! (corpus/README.md): one JSON case per stdin line carrying
//! `id`, `mode` and `keys`, plus the optional context fields
//! added (`lang_mode`, `free_mark` / `vFreeMark`,
//! `modern_marks`, password `field`, `vCodeTable`, `shortcuts`,
//! `shortcuts_in_english`). Both binaries must derive the same
//! `Context` for a row, so the bench times exactly what the
//! checker verifies.

use easykey_engine::{CodeTable, Context, Method, Mode};

/// One parsed corpus case: engine context plus the key stream.
pub struct Case {
    pub id: String,
    pub ctx: Context,
    pub shortcuts: Vec<(String, String)>,
    pub keys: Vec<String>,
}

fn parse_json_string(s: &str, start: usize) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut out = String::new();
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((out, i + 1)),
            b'\\' => {
                i += 1;
                match bytes.get(i) {
                    Some(b'n') => out.push('\n'),
                    Some(b't') => out.push('\t'),
                    Some(b'r') => out.push('\r'),
                    Some(b'"') => out.push('"'),
                    Some(b'\\') => out.push('\\'),
                    Some(b'/') => out.push('/'),
                    Some(b'u') => {
                        let hex = s.get(i + 1..i + 5)?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        out.push(char::from_u32(code)?);
                        i += 4;
                    }
                    _ => return None,
                }
                i += 1;
            }
            _ => {
                let ch_len = utf8_len(bytes[i]);
                out.push_str(s.get(i..i + ch_len)?);
                i += ch_len;
            }
        }
    }
    None
}

fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

/// Find `"field": "value"` and return the string value.
fn string_field(line: &str, field: &str) -> Option<String> {
    let needle = format!("\"{field}\"");
    let at = line.find(&needle)? + needle.len();
    let rest = &line[at..];
    let colon = rest.find(':')?;
    let rest = rest[colon + 1..].trim_start();
    let (value, _) = parse_json_string(rest, 0)?;
    Some(value)
}

/// Find `"keys": [ "a", "b", ... ]` and return the strings.
fn keys_field(line: &str) -> Option<Vec<String>> {
    let needle = "\"keys\"";
    let at = line.find(needle)? + needle.len();
    let rest = &line[at..];
    let open = rest.find('[')?;
    let mut rest = &rest[open + 1..];
    let mut keys = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.starts_with(']') {
            return Some(keys);
        }
        if rest.starts_with(',') {
            rest = &rest[1..];
            continue;
        }
        let (value, used) = parse_json_string(rest, 0)?;
        keys.push(value);
        rest = &rest[used..];
    }
}

/// `"field": true` anywhere in the payload (flat context flags).
fn bool_field(line: &str, field: &str) -> bool {
    let needle = format!("\"{field}\"");
    let Some(at) = line.find(&needle) else {
        return false;
    };
    let rest = &line[at + needle.len()..];
    let Some(colon) = rest.find(':') else {
        return false;
    };
    rest[colon + 1..].trim_start().starts_with("true")
}

/// Parse `"shortcuts": {"ko": "khong", ...}` string pairs.
fn shortcuts_field(line: &str) -> Vec<(String, String)> {
    let Some(at) = line.find("\"shortcuts\"") else {
        return Vec::new();
    };
    let rest = &line[at..];
    let Some(open) = rest.find('{') else {
        return Vec::new();
    };
    let mut rest = &rest[open + 1..];
    let mut pairs = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.starts_with('}') || rest.is_empty() {
            return pairs;
        }
        if rest.starts_with(',') {
            rest = &rest[1..];
            continue;
        }
        let Some((from, used)) = parse_json_string(rest, 0) else {
            return Vec::new();
        };
        rest = rest[used..].trim_start();
        if !rest.starts_with(':') {
            return Vec::new();
        }
        rest = rest[1..].trim_start();
        let Some((to, used)) = parse_json_string(rest, 0) else {
            return Vec::new();
        };
        rest = &rest[used..];
        pairs.push((from, to));
    }
}

/// Parse one corpus JSON line into its engine inputs. Returns `None`
/// for blank lines (same skip rule as `ek-replay` has always used;
/// malformed lines yield the default empty case, never an error).
pub fn parse_line(line: &str) -> Option<Case> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let id = string_field(line, "id").unwrap_or_default();
    let mode = string_field(line, "mode").unwrap_or_else(|| "telex".to_string());
    let keys = keys_field(line).unwrap_or_default();
    let method = match mode.as_str() {
        "vni" => Method::Vni,
        "simple" => Method::SimpleTelex,
        _ => Method::Telex,
    };
    // Optional corpus context (spec.md 3.4/3.5): lang_mode,
    // shortcuts table, shortcuts_in_english flag.
    let lang = match string_field(line, "lang_mode").as_deref() {
        Some("ev") => Mode::Ev,
        Some("e") => Mode::E,
        _ => Mode::V,
    };
    let ctx = Context {
        method,
        mode: lang,
        shortcuts_in_english: bool_field(line, "shortcuts_in_english"),
        // Free-mark (spec.md 3.3): probe rows carry the observed
        // Legacy setting `expect_state.vFreeMark` ("1" = ON); a
        // `context.free_mark` flag sets it explicitly.
        free_mark: bool_field(line, "free_mark")
            || string_field(line, "vFreeMark").as_deref() == Some("1"),
        // Modern marks: hidden setting, UNOBSERVED (C-MODERN).
        modern_marks: bool_field(line, "modern_marks"),
        // Password fields (spec.md 3.10): probe rows carry
        // expect_state.field == "password"; 2.0 fails safe to
        // raw, including the WinForms class 1.x composed.
        password: string_field(line, "field").as_deref() == Some("password"),
        // Code table (spec.md 3.7): expect_state.vCodeTable.
        code_table: string_field(line, "vCodeTable")
            .and_then(|v| CodeTable::from_legacy_value(&v))
            .unwrap_or_default(),
        // Rows for the bundled dictionaries (spec.md section 4) ask for
        // them; all others pin the syllable rules alone.
        dictionary: bool_field(line, "dictionary"),
        ..Context::default()
    };
    Some(Case {
        id,
        ctx,
        shortcuts: shortcuts_field(line),
        keys,
    })
}
