//! The shortcut list as a text file: one `ko:không` on each line, as other
//! Vietnamese keyboards write it.

use crate::settings::{Settings, ShortcutEntry};

const MAX_TRIGGER: usize = 256;
const MAX_REPLACEMENT: usize = 4096;

/// A pair as the list stores it, or `None` if it can never work: matching is
/// in lower case and by whole words.
pub fn entry(trigger: &str, replacement: &str) -> Option<ShortcutEntry> {
    let trigger = trigger.trim().to_lowercase();
    let replacement = replacement.trim().to_owned();
    let works = !trigger.is_empty()
        && trigger.len() <= MAX_TRIGGER
        && !trigger.chars().any(char::is_whitespace)
        && !replacement.is_empty()
        && replacement.len() <= MAX_REPLACEMENT;
    works.then_some(ShortcutEntry {
        trigger,
        replacement,
    })
}

/// UTF-8, or UTF-16 with its mark, as Notepad saves "Unicode".
fn decode(bytes: &[u8]) -> Option<String> {
    let wide = |read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| read([pair[0], pair[1]]))
            .collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, text @ ..] => String::from_utf8(text.to_vec()).ok(),
        text => String::from_utf8(text.to_vec()).ok(),
    }
}

/// The pairs of a file, or `None` if it is no such list. The first of two
/// lines for one short form counts. A line that starts with `;` is a note.
pub fn read(bytes: &[u8]) -> Option<Vec<ShortcutEntry>> {
    let text = decode(bytes)?;
    let mut entries: Vec<ShortcutEntry> = Vec::new();
    for line in text.lines().filter(|line| !line.starts_with(';')) {
        let Some((trigger, replacement)) = line.split_once('\t').or_else(|| line.split_once(':'))
        else {
            continue;
        };
        if let Some(new) = entry(trigger, replacement) {
            if entries.iter().all(|entry| entry.trigger != new.trigger) {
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
/// place. Returns how many came in. What is there wins over the file.
pub fn put(settings: &mut Settings, from: Vec<ShortcutEntry>, replace: bool) -> usize {
    if replace {
        settings.shortcuts.clear();
    }
    let before = settings.shortcuts.len();
    for new in from {
        let known = settings.shortcuts[..before]
            .iter()
            .any(|entry| entry.trigger == new.trigger);
        if !known {
            settings.shortcuts.push(new);
        }
    }
    settings.shortcuts.len() - before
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
    fn a_file_joins_the_list_or_takes_its_place() {
        let mut settings = Settings {
            shortcuts: vec![entry("ko", "không").unwrap()],
            ..Settings::default()
        };
        let file = || vec![entry("ko", "khác").unwrap(), entry("dc", "được").unwrap()];
        assert_eq!(put(&mut settings, file(), false), 1);
        assert_eq!(
            pairs(&settings.shortcuts),
            [("ko", "không"), ("dc", "được")]
        );
        assert_eq!(put(&mut settings, file(), true), 2);
        assert_eq!(pairs(&settings.shortcuts), [("ko", "khác"), ("dc", "được")]);
    }
}
