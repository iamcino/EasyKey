//! Telling Legacy's program apart from ours, by file name and folder.

use crate::names::is_version_folder;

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

/// True when an image path is the Legacy executable. Legacy is one file
/// that runs from any folder, so its name tells: `EasyKey.exe`, or what a
/// browser makes of a second download, `EasyKey (1).exe`. Ours is called
/// `EasyKey.exe` too, but only in the folder of a version of ours.
pub fn is_legacy_image(path: &str) -> bool {
    let normalized = normalize_image_path(path);
    if is_our_shell(&normalized) {
        return false;
    }
    let file = normalized.rsplit('\\').next().unwrap_or_default();
    let Some(rest) = file
        .strip_suffix(".exe")
        .and_then(|stem| stem.strip_prefix("easykey"))
    else {
        return false;
    };
    !rest.starts_with(|c: char| c == '2' || c.is_alphabetic()) && !rest.starts_with("-setup")
}

/// `...\EasyKey\<version>\EasyKey.exe`, from 2.0 on.
fn is_our_shell(normalized: &str) -> bool {
    let mut parts = normalized.rsplit('\\');
    let (file, version, folder) = (parts.next(), parts.next(), parts.next());
    file == Some("easykey.exe")
        && folder == Some("easykey")
        && version.is_some_and(|version| {
            let major = version
                .split('.')
                .next()
                .and_then(|n| n.parse::<u32>().ok());
            is_version_folder(version) && major.is_some_and(|major| major >= 2)
        })
}

/// Does this Run value start Legacy, and not 2.0? Run values carry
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
