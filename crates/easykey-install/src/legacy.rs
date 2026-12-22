//! Telling Legacy's files apart from ours, by path only.

/// Legacy install dir suffix under `%LOCALAPPDATA%`, backslash form.
/// Architecture.md section 5: `%LOCALAPPDATA%\Programs\EasyKey\`.
pub const LEGACY_PROGRAMS_SUFFIX: &str = r"programs\easykey\";

/// Normalize an image path for suffix matching: forward slashes
/// become backslashes, and ASCII case is folded. UNC/device prefixes
/// (`\\?\`) are stripped so all spellings compare equal.
pub fn normalize_image_path(path: &str) -> String {
    let mut normalized: String = path
        .chars()
        .map(|c| {
            if c == '/' {
                '\\'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    for prefix in ["\\\\?\\", "\\??\\"] {
        if let Some(stripped) = normalized.strip_prefix(prefix) {
            normalized = stripped.to_string();
            break;
        }
    }
    normalized
}

/// True when an image path is the Legacy executable: it lives
/// directly under `%LOCALAPPDATA%\Programs\EasyKey\`. The 2.0 image
/// (`EasyKey2`, versioned dirs) never matches: the suffix pins the
/// exact `easykey\` leaf, so `easykey2\...` and names like
/// `MyEasyKey\...` fall through.
pub fn is_legacy_image(path: &str) -> bool {
    let normalized = normalize_image_path(path);
    let Some((parent, file)) = normalized.rsplit_once('\\') else {
        return false;
    };
    if !parent.ends_with(LEGACY_PROGRAMS_SUFFIX.trim_end_matches('\\')) {
        return false;
    }
    file.ends_with(".exe") && !file.starts_with("easykey2")
}

/// The Run value fires the guard only when it points at the Legacy
/// install dir — a stale value naming an uninstalled path, or a
/// value naming 2.0, must not silence the keyboard. Run values carry
/// command lines (`"path\to\EasyKey.exe" --tray`), so the match runs
/// on the executable prefix: a quoted prefix, else everything through
/// the first `.exe`.
pub fn run_value_points_to_legacy(value: &str) -> bool {
    let value = value.trim();
    let exe_prefix = if let Some(quoted) = value.strip_prefix('"') {
        quoted.split('"').next().unwrap_or("").to_string()
    } else {
        let lower = value.to_ascii_lowercase();
        match lower.find(".exe") {
            Some(end) => value[..end + 4].to_string(),
            None => value.to_string(),
        }
    };
    is_legacy_image(exe_prefix.trim())
}

/// Run value names Legacy uses: `EasyKey` up to 1.5, `EasyKey Legacy`
/// from 1.6.0.
pub const LEGACY_RUN_VALUES: [&str; 2] = ["EasyKey", "EasyKey Legacy"];
