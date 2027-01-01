//! The shortcut list as a text file: one `ko:không` on each line, as other
//! Vietnamese keyboards write it.

use crate::convert;
use crate::settings::{
    check_settings_limits, valid_shortcut, Encoding, Settings, SettingsError, ShortcutEntry,
};
use std::collections::HashSet;

/// A pair as the list stores it, or `None` if it can never work: matching is
/// in lower case and by whole words.
pub fn entry(trigger: &str, replacement: &str) -> Option<ShortcutEntry> {
    let trigger = trigger.trim().to_lowercase();
    let replacement = replacement.trim().to_owned();
    let works = !replacement.is_empty() && valid_shortcut(&trigger, &replacement);
    works.then_some(ShortcutEntry {
        trigger,
        replacement,
    })
}

/// What Western Windows shows for the bytes 0x80 to 0x9F.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn western(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WINDOWS_1252[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

fn western_byte(c: char) -> Option<u8> {
    let special = WINDOWS_1252.iter().position(|special| *special == c);
    match special {
        Some(at) => Some(0x80 + at as u8),
        None => u8::try_from(c).ok(),
    }
}

/// `khÃ´ng` back to `không`: another program took UTF-8 for Western text and
/// saved what it saw. Anything else stays as it is.
fn repair(line: &str) -> Option<String> {
    let bytes: Vec<u8> = line.chars().map(western_byte).collect::<Option<_>>()?;
    String::from_utf8(bytes).ok()
}

/// A file from before Unicode, in TCVN3 or VNI.
fn old_encoding(bytes: &[u8]) -> Option<String> {
    let text: String = bytes.iter().map(|byte| western(*byte)).collect();
    match convert::detect(&text) {
        Encoding::Unicode => None,
        encoding => Some(convert::decode(&text, encoding)),
    }
}

/// UTF-8, UTF-16 with its mark, as Notepad saves "Unicode", or an old
/// Vietnamese encoding.
pub(crate) fn decode(bytes: &[u8]) -> Option<String> {
    let wide = |read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| read([pair[0], pair[1]]))
            .collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, text @ ..] => String::from_utf8(text.to_vec()).ok(),
        text => String::from_utf8(text.to_vec())
            .ok()
            .or_else(|| old_encoding(text)),
    }
}

/// The pairs of a file, or `None` if it is no such list. The first of two
/// lines for one short form counts. A line that starts with `;` is a note.
pub fn read(bytes: &[u8]) -> Option<Vec<ShortcutEntry>> {
    let text = decode(bytes)?;
    let mut entries: Vec<ShortcutEntry> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for line in text.lines().filter(|line| !line.starts_with(';')) {
        let line = repair(line).unwrap_or_else(|| line.to_owned());
        // Marks that stand apart from their letters join them.
        let line = convert::decode(&line, Encoding::Unicode);
        let Some((trigger, replacement)) = line.split_once('\t').or_else(|| line.split_once(':'))
        else {
            continue;
        };
        if let Some(new) = entry(trigger, replacement) {
            if seen.insert(new.trigger.clone()) {
                entries.push(new);
            }
        }
    }
    (!entries.is_empty()).then_some(entries)
}

pub fn write(entries: &[ShortcutEntry]) -> String {
    let mut text = String::from("; EasyKey\r\n");
    for entry in entries {
        // A colon would end the short form, so a tab does there.
        let sign = if entry.trigger.contains(':') {
            '\t'
        } else {
            ':'
        };
        text.extend([entry.trigger.as_str(), &sign.to_string()]);
        text.extend([entry.replacement.as_str(), "\r\n"]);
    }
    text
}

/// Put the pairs of a file in the list, next to what is there or in its
/// place. Returns how many came in, or an error if the result would exceed
/// the shared settings limits (leaving `settings` unchanged). What is there
/// wins over the file.
pub fn put(
    settings: &mut Settings,
    from: Vec<ShortcutEntry>,
    replace: bool,
) -> Result<usize, SettingsError> {
    let mut candidate = settings.clone();
    if replace {
        candidate.shortcuts.clear();
    }
    let before = candidate.shortcuts.len();
    let mut known: HashSet<String> = candidate
        .shortcuts
        .iter()
        .map(|entry| entry.trigger.clone())
        .collect();
    for new in from {
        if known.insert(new.trigger.clone()) {
            candidate.shortcuts.push(new);
        }
    }
    check_settings_limits(&candidate)?;
    let added = candidate.shortcuts.len() - before;
    settings.shortcuts = candidate.shortcuts;
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(entries: &[ShortcutEntry]) -> Vec<(&str, &str)> {
        entries
            .iter()
            .map(|entry| (entry.trigger.as_str(), entry.replacement.as_str()))
            .collect()
    }

    #[test]
    fn a_list_survives_the_file() {
        let list = [
            entry("ko", "không").unwrap(),
            entry("web", "https://cino.work").unwrap(),
            entry(":)", "🙂").unwrap(),
        ];
        assert_eq!(read(write(&list).as_bytes()).unwrap(), list);
    }

    #[test]
    fn files_of_other_programs_are_read() {
        let text =
            ";a note*** version=1 ***\r\nKO:không\r\nko:khác\r\nhai từ:x\r\n\r\nvn\tViệt Nam";
        let wanted = [("ko", "không"), ("vn", "Việt Nam")];
        assert_eq!(pairs(&read(text.as_bytes()).unwrap()), wanted);
        let marked = [b"\xEF\xBB\xBF", text.as_bytes()].concat();
        assert_eq!(pairs(&read(&marked).unwrap()), wanted);
        let wide: Vec<u8> = "\u{feff}"
            .encode_utf16()
            .chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(pairs(&read(&wide).unwrap()), wanted);
        assert_eq!(read(b"just a letter"), None);
        assert_eq!(read(b"\x00\xFF\x80:"), None);
    }

    #[test]
    fn marks_come_through_in_any_encoding() {
        let text = "ko:không\r\nvn:Việt Nam\r\nla:là\r\ndc:được\r\nhn:Hà Nội\r\n";
        let wanted = read(text.as_bytes()).unwrap();
        assert_eq!(wanted.len(), 5);
        let bytes = |text: &str| -> Vec<u8> {
            let bytes: Option<Vec<u8>> = text.chars().map(western_byte).collect();
            bytes.unwrap()
        };
        for encoding in [Encoding::Tcvn3, Encoding::VniWindows] {
            let file = bytes(&convert::encode(text, encoding));
            assert_eq!(read(&file).as_ref(), Some(&wanted), "{encoding:?}");
        }
        let apart =
            easykey_engine::convert_code_table(text, easykey_engine::CodeTable::UnicodeCombining);
        assert_ne!(apart, text);
        assert_eq!(read(apart.as_bytes()).as_ref(), Some(&wanted));
        // Saved by a program that took UTF-8 for Western text.
        let mangled: String = text.bytes().map(western).collect();
        assert!(mangled.starts_with("ko:khÃ´ng"));
        assert_eq!(read(mangled.as_bytes()).as_ref(), Some(&wanted));
        assert_eq!(
            pairs(&read("a:café\r\nb:naïve Ã".as_bytes()).unwrap()),
            [("a", "café"), ("b", "naïve Ã")]
        );
    }

    #[test]
    fn a_file_joins_the_list_or_takes_its_place() {
        let mut settings = Settings {
            shortcuts: vec![entry("ko", "không").unwrap()],
            ..Settings::default()
        };
        let file = || vec![entry("ko", "khác").unwrap(), entry("dc", "được").unwrap()];
        assert_eq!(put(&mut settings, file(), false).unwrap(), 1);
        assert_eq!(
            pairs(&settings.shortcuts),
            [("ko", "không"), ("dc", "được")]
        );
        assert_eq!(put(&mut settings, file(), true).unwrap(), 2);
        assert_eq!(pairs(&settings.shortcuts), [("ko", "khác"), ("dc", "được")]);
    }

    #[test]
    fn put_enforces_shared_count_and_size_limits_without_modifying_existing() {
        use crate::settings::{MAX_SETTINGS_BYTES, MAX_SHORTCUTS};

        let existing = vec![entry("ko", "không").unwrap()];
        let mut settings = Settings {
            shortcuts: existing.clone(),
            ..Settings::default()
        };

        // Too many shortcuts on add and on replace leave the existing list untouched.
        let many: Vec<ShortcutEntry> = (0..MAX_SHORTCUTS)
            .map(|i| entry(&format!("t{i}"), "x").unwrap())
            .collect();
        assert!(matches!(
            put(&mut settings, many.clone(), false),
            Err(SettingsError::TooManyShortcuts {
                count,
                max: MAX_SHORTCUTS,
            }) if count == MAX_SHORTCUTS + 1
        ));
        assert_eq!(settings.shortcuts, existing);

        // Replacing with exactly MAX_SHORTCUTS short entries fits.
        assert_eq!(put(&mut settings, many, true).unwrap(), MAX_SHORTCUTS);
        assert_eq!(settings.shortcuts.len(), MAX_SHORTCUTS);

        // One more entry exceeds MAX_SHORTCUTS.
        assert!(matches!(
            put(&mut settings, vec![entry("extra", "y").unwrap()], false),
            Err(SettingsError::TooManyShortcuts { .. })
        ));
        assert_eq!(settings.shortcuts.len(), MAX_SHORTCUTS);

        // Fewer than MAX_SHORTCUTS entries that exceed MAX_SETTINGS_BYTES are refused too.
        let mut sized = Settings {
            shortcuts: existing.clone(),
            ..Settings::default()
        };
        let big = "a".repeat(3000);
        let bulky: Vec<ShortcutEntry> = (0..200)
            .map(|i| entry(&format!("b{i}"), &big).unwrap())
            .collect();
        assert!(matches!(
            put(&mut sized, bulky.clone(), false),
            Err(SettingsError::TooLarge {
                max: MAX_SETTINGS_BYTES,
                ..
            })
        ));
        assert_eq!(sized.shortcuts, existing);
        assert!(matches!(
            put(&mut sized, bulky, true),
            Err(SettingsError::TooLarge {
                max: MAX_SETTINGS_BYTES,
                ..
            })
        ));
        assert_eq!(sized.shortcuts, existing);
    }
}
