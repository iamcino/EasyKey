//! The user's own words (docs/design/private-dictionary.md): the list they
//! edit, and the words EasyKey remembers because they took them back with
//! Esc.
//!
//! Both are plain text files on this computer, read by the shell alone.
//! Nothing here logs a word: counts and line numbers only (R-PDICT-5).

use easykey_engine::private::{PrivateWords, WordRule};
use std::collections::{hash_map::RandomState, HashSet};
use std::hash::BuildHasher;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const LIST_FILE: &str = "private-dictionary.tsv";
const LIST_BACKUP: &str = "private-dictionary.bak";
const LIST_HEADER: &str = "# easykey2-private-dictionary v1\n# word<TAB>kind<TAB>note(optional)\n";
const LEARNED_FILE: &str = "learned-words.tsv";
const LEARNED_HEADER: &str = "# easykey2-learned-words v1\n# word<TAB>times taken back with Esc\n";
const MAX_WORDS: usize = 50_000;
const MAX_LEARNED: usize = 2_000;
const MAX_CHARS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub word: String,
    pub rule: WordRule,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WordsError {
    /// Empty, too long, or more than one word.
    NotAWord,
    AlreadyListed,
    Full,
    /// The file has a line that cannot be read. It is left alone until the
    /// user repairs it.
    BadLine(usize),
    Io(String),
}

impl From<io::Error> for WordsError {
    fn from(error: io::Error) -> Self {
        WordsError::Io(error.to_string())
    }
}

/// Lower case, one word of letters (`’` and `-` inside are fine). Text with
/// combining marks is refused: the engine writes precomposed letters, so
/// such an entry would never match.
fn normalized(word: &str) -> Option<String> {
    let word = word.trim().to_lowercase();
    let ok = (1..=MAX_CHARS).contains(&word.chars().count())
        && word.starts_with(char::is_alphabetic)
        && word.ends_with(char::is_alphabetic)
        && !word
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || ('\u{300}'..='\u{36f}').contains(&c));
    ok.then_some(word)
}

fn parse_list(text: &str) -> Result<Vec<Entry>, WordsError> {
    let mut entries: Vec<Entry> = Vec::new();
    for (index, line) in content_lines(text) {
        let mut fields = line.splitn(3, '\t');
        let word = fields.next().and_then(normalized);
        let rule = fields.next().map(str::trim).and_then(WordRule::parse_wire);
        let (Some(word), Some(rule)) = (word, rule.filter(|r| *r != WordRule::Lean)) else {
            return Err(WordsError::BadLine(index));
        };
        entries.push(Entry {
            word,
            rule,
            note: fields.next().unwrap_or("").trim().to_string(),
        });
    }
    if entries.len() > MAX_WORDS {
        return Err(WordsError::Full);
    }
    Ok(entries)
}

/// What a file with words holds.
#[derive(Debug, PartialEq, Eq)]
pub struct WordFile {
    pub entries: Vec<Entry>,
    /// Lines that are no word, left out.
    pub unread: usize,
}

/// A list saved by EasyKey, or just one word on each line: those with
/// Vietnamese letters are Vietnamese, the others stay as typed. The first of
/// two lines for one word counts. `None` if there is no word in it.
pub fn read_file(bytes: &[u8]) -> Option<WordFile> {
    let text = crate::shortcut_file::decode(bytes)?;
    // Marks that stand apart from their letters join them.
    let text = crate::convert::decode(&text, crate::settings::Encoding::Unicode);
    let mut known = HashSet::new();
    let mut file = WordFile {
        entries: Vec::new(),
        unread: 0,
    };
    for (_, line) in content_lines(&text) {
        let mut fields = line.splitn(3, '\t');
        let word = fields.next().and_then(normalized);
        let rule = match (&word, fields.next().map(str::trim)) {
            (Some(word), None | Some("")) if word.is_ascii() => Some(WordRule::Keep),
            (Some(_), None | Some("")) => Some(WordRule::Vi),
            (_, Some(kind)) => WordRule::parse_wire(kind).filter(|rule| *rule != WordRule::Lean),
            (None, None) => None,
        };
        let (Some(word), Some(rule)) = (word, rule) else {
            file.unread += 1;
            continue;
        };
        if known.insert(word.clone()) {
            file.entries.push(Entry {
                word,
                rule,
                note: fields.next().unwrap_or("").trim().to_string(),
            });
        }
    }
    (!file.entries.is_empty()).then_some(file)
}

/// The list as text, for a file and for the one EasyKey keeps.
pub fn write_file(entries: &[Entry]) -> String {
    let mut text = LIST_HEADER.to_string();
    for entry in entries {
        let line = format!("{}\t{}\t{}", entry.word, entry.rule.as_wire(), entry.note);
        text.push_str(line.trim_end());
        text.push('\n');
    }
    text
}

fn parse_learned(text: &str) -> Result<Vec<(String, u32)>, WordsError> {
    content_lines(text)
        .map(|(index, line)| {
            let (word, times) = line.split_once('\t').unwrap_or((line, "1"));
            normalized(word)
                .zip(times.trim().parse().ok())
                .ok_or(WordsError::BadLine(index))
        })
        .collect()
}

/// Lines that are not blank or comments, numbered from 1.
fn content_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line))
        .filter(|(_, line)| !line.trim().is_empty() && !line.starts_with('#'))
}

fn read(path: &Path) -> io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

/// Whole file or nothing: written beside the old one, flushed, then moved
/// over it.
fn write(path: &Path, backup: Option<&Path>, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("new");
    let mut file = std::fs::File::create(&new)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    if let Some(backup) = backup.filter(|_| path.exists()) {
        std::fs::copy(path, backup)?;
    }
    std::fs::rename(&new, path)
}

pub struct WordStore {
    /// `None`: kept in memory only.
    folder: Option<PathBuf>,
    /// New for every run, so the hashes inside other apps are worth nothing
    /// later.
    key: [u64; 2],
    entries: Vec<Entry>,
    learned: Vec<(String, u32)>,
    list_problem: Option<WordsError>,
    learned_problem: Option<WordsError>,
}

impl WordStore {
    /// `%LOCALAPPDATA%\EasyKey`: this computer only, never roamed.
    pub fn production() -> Self {
        let folder = std::env::var_os("LOCALAPPDATA")
            .filter(|_| cfg!(windows))
            .map(|local| Path::new(&local).join("EasyKey"));
        Self::at(folder)
    }

    pub fn in_memory() -> Self {
        Self::at(None)
    }

    pub fn at(folder: Option<PathBuf>) -> Self {
        let mut store = WordStore {
            folder,
            // The standard library seeds these from the system's random source.
            key: [
                RandomState::new().hash_one(0u8),
                RandomState::new().hash_one(1u8),
            ],
            entries: Vec::new(),
            learned: Vec::new(),
            list_problem: None,
            learned_problem: None,
        };
        store.reload();
        store
    }

    /// Read both files again: the user may edit them by hand. A file with a
    /// bad line changes nothing and is reported.
    pub fn reload(&mut self) {
        let Some(folder) = &self.folder else { return };
        let list = read(&folder.join(LIST_FILE))
            .map_err(WordsError::from)
            .and_then(|text| parse_list(&text));
        let learned = read(&folder.join(LEARNED_FILE))
            .map_err(WordsError::from)
            .and_then(|text| parse_learned(&text));
        self.list_problem = list.map(|entries| self.entries = entries).err();
        self.learned_problem = learned.map(|words| self.learned = words).err();
        for problem in [&self.list_problem, &self.learned_problem]
            .into_iter()
            .flatten()
        {
            tracing::warn!(?problem, "own words not read; keeping the last good list");
        }
    }

    pub fn problem(&self) -> Option<&WordsError> {
        self.list_problem.as_ref()
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn learned(&self) -> &[(String, u32)] {
        &self.learned
    }

    pub fn add(&mut self, word: &str, rule: WordRule) -> Result<(), WordsError> {
        let word = normalized(word).ok_or(WordsError::NotAWord)?;
        if self.entries.iter().any(|entry| entry.word == word) {
            return Err(WordsError::AlreadyListed);
        }
        if self.entries.len() >= MAX_WORDS {
            return Err(WordsError::Full);
        }
        let mut entries = self.entries.clone();
        entries.push(Entry {
            word,
            rule,
            note: String::new(),
        });
        self.save_list(entries)
    }

    /// Put the words of a file in the list, next to what is there or in its
    /// place. Returns how many came in. What is there wins over the file.
    pub fn put(&mut self, from: Vec<Entry>, replace: bool) -> Result<usize, WordsError> {
        let mut entries = if replace {
            Vec::new()
        } else {
            self.entries.clone()
        };
        let before = entries.len();
        let known: HashSet<String> = entries.iter().map(|entry| entry.word.clone()).collect();
        entries.extend(from.into_iter().filter(|new| !known.contains(&new.word)));
        if entries.len() > MAX_WORDS {
            return Err(WordsError::Full);
        }
        let added = entries.len() - before;
        self.save_list(entries)?;
        Ok(added)
    }

    pub fn remove(&mut self, word: &str) -> Result<(), WordsError> {
        let mut entries = self.entries.clone();
        entries.retain(|entry| entry.word != word);
        self.save_list(entries)
    }

    fn save_list(&mut self, entries: Vec<Entry>) -> Result<(), WordsError> {
        // Never write over a file the user still has to repair.
        if let Some(problem) = &self.list_problem {
            return Err(problem.clone());
        }
        if let Some(folder) = &self.folder {
            write(
                &folder.join(LIST_FILE),
                Some(&folder.join(LIST_BACKUP)),
                &write_file(&entries),
            )?;
        }
        self.entries = entries;
        Ok(())
    }

    /// A word was taken back with Esc.
    pub fn learn(&mut self, word: &str) -> Result<(), WordsError> {
        let word = normalized(word).ok_or(WordsError::NotAWord)?;
        let mut learned = self.learned.clone();
        match learned.iter_mut().find(|(known, _)| *known == word) {
            Some((_, times)) => *times = times.saturating_add(1),
            None => {
                if learned.len() >= MAX_LEARNED {
                    // Forget the oldest of the least used.
                    let least = learned.iter().map(|(_, times)| *times).min();
                    if let Some(at) = learned.iter().position(|(_, times)| Some(*times) == least) {
                        learned.remove(at);
                    }
                }
                learned.push((word, 1));
            }
        }
        self.save_learned(learned)
    }

    pub fn forget(&mut self, word: &str) -> Result<(), WordsError> {
        let mut learned = self.learned.clone();
        learned.retain(|(known, _)| known != word);
        self.save_learned(learned)
    }

    fn save_learned(&mut self, learned: Vec<(String, u32)>) -> Result<(), WordsError> {
        if let Some(problem) = &self.learned_problem {
            return Err(problem.clone());
        }
        if let Some(folder) = &self.folder {
            let path = folder.join(LEARNED_FILE);
            if learned.is_empty() {
                match std::fs::remove_file(path) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        return Err(error.into());
                    }
                    _ => {}
                }
            } else {
                let mut text = LEARNED_HEADER.to_string();
                for (word, times) in &learned {
                    text.push_str(&format!("{word}\t{times}\n"));
                }
                write(&path, None, &text)?;
            }
        }
        self.learned = learned;
        Ok(())
    }

    /// What the engines get. A word the user listed wins over a remembered
    /// one.
    pub fn snapshot(&self, listed: bool, learned: bool) -> Arc<PrivateWords> {
        let entries = self.entries.iter().filter(|_| listed);
        let learned = self.learned.iter().filter(|_| learned);
        Arc::new(PrivateWords::from_words(
            self.key,
            entries
                .map(|entry| (entry.word.as_str(), entry.rule))
                .chain(learned.map(|(word, _)| (word.as_str(), WordRule::Lean))),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("easykey2-words-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Folder(path)
        }

        fn store(&self) -> WordStore {
            WordStore::at(Some(self.0.clone()))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn nothing_is_written_until_a_word_is_added() {
        let folder = Folder::new("off");
        let store = folder.store();
        assert!(store.snapshot(true, true).is_empty());
        assert!(!folder.0.exists());
    }

    #[test]
    fn the_list_round_trips_with_a_backup() {
        let folder = Folder::new("list");
        let mut store = folder.store();
        store.add(" IPhone ", WordRule::Keep).unwrap();
        store.add("Đắk", WordRule::Vi).unwrap();
        assert_eq!(
            store.add("iphone", WordRule::Vi),
            Err(WordsError::AlreadyListed)
        );
        for bad in ["", "hai từ", "7up", "a\u{301}c", &"a".repeat(65)] {
            assert_eq!(store.add(bad, WordRule::Keep), Err(WordsError::NotAWord));
        }
        let text = std::fs::read_to_string(folder.0.join(LIST_FILE)).unwrap();
        assert!(text.ends_with("iphone\tkeep\nđắk\tvi\n"), "{text}");
        let backup = std::fs::read_to_string(folder.0.join(LIST_BACKUP)).unwrap();
        assert!(backup.ends_with("iphone\tkeep\n"), "{backup}");

        let again = folder.store();
        assert_eq!(again.entries(), store.entries());
        store.remove("iphone").unwrap();
        assert_eq!(folder.store().entries().len(), 1);
    }

    #[test]
    fn a_saved_file_can_be_loaded_on_another_computer() {
        let mut store = WordStore::in_memory();
        store.add("iphone", WordRule::Keep).unwrap();
        store.add("đắk", WordRule::Vi).unwrap();
        let saved = write_file(store.entries());
        let read = read_file(saved.as_bytes()).unwrap();
        assert_eq!((read.entries.as_slice(), read.unread), (store.entries(), 0));

        let folder = Folder::new("load");
        let mut other = folder.store();
        other.add("iphone", WordRule::Vi).unwrap();
        // What is there wins.
        assert_eq!(other.put(read.entries.clone(), false), Ok(1));
        assert_eq!(other.entries()[0].rule, WordRule::Vi);
        assert_eq!(other.put(read.entries, true), Ok(2));
        assert_eq!(folder.store().entries(), store.entries());
        let backup = std::fs::read_to_string(folder.0.join(LIST_BACKUP)).unwrap();
        assert!(backup.contains("iphone\tvi"), "{backup}");
    }

    #[test]
    fn a_plain_list_of_words_can_be_loaded_too() {
        let read = read_file("mask\r\nđắk\r\n\r\nhai từ\nMASK\nas\tkepp\n".as_bytes()).unwrap();
        let words: Vec<_> = read
            .entries
            .iter()
            .map(|entry| (entry.word.as_str(), entry.rule))
            .collect();
        assert_eq!(words, [("mask", WordRule::Keep), ("đắk", WordRule::Vi)]);
        assert_eq!(read.unread, 2);
        assert_eq!(read_file(b"# nothing\n"), None);
        assert_eq!(read_file(b"\x00\x01\x02"), None);
    }

    #[test]
    fn a_bad_line_keeps_the_last_good_list_and_the_file() {
        let folder = Folder::new("bad");
        let mut store = folder.store();
        store.add("mask", WordRule::Keep).unwrap();
        let path = folder.0.join(LIST_FILE);
        let broken = "# mine\n\nmask\tkeep\nmask kepp\n";
        std::fs::write(&path, broken).unwrap();
        store.reload();
        assert_eq!(store.problem(), Some(&WordsError::BadLine(4)));
        assert_eq!(store.entries().len(), 1);
        assert_eq!(
            store.add("test", WordRule::Keep),
            Err(WordsError::BadLine(4))
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        std::fs::write(&path, "mask\ten\tmy note\n").unwrap();
        store.reload();
        assert_eq!(store.problem(), None);
        assert_eq!(store.entries()[0].note, "my note");
        // A rule the user cannot choose.
        assert_eq!(parse_list("as\tlean"), Err(WordsError::BadLine(1)));
    }

    #[test]
    fn remembered_words_are_counted_and_can_be_forgotten() {
        let folder = Folder::new("learned");
        let mut store = folder.store();
        store.learn("as").unwrap();
        store.learn("as").unwrap();
        store.learn("banr").unwrap();
        assert_eq!(
            folder.store().learned(),
            [("as".to_string(), 2), ("banr".to_string(), 1)]
        );
        store.forget("as").unwrap();
        store.forget("banr").unwrap();
        assert!(!folder.0.join(LEARNED_FILE).exists());
    }

    #[test]
    fn the_least_used_word_makes_room() {
        let mut store = WordStore::in_memory();
        store.learned = (0..MAX_LEARNED).map(|i| (format!("w{i}x"), 2)).collect();
        store.learned[5].1 = 1;
        store.learn("new").unwrap();
        assert_eq!(store.learned.len(), MAX_LEARNED);
        assert!(!store.learned.iter().any(|(word, _)| word == "w5x"));
    }

    #[test]
    fn each_switch_adds_its_own_words() {
        let mut store = WordStore::in_memory();
        store.add("as", WordRule::Keep).unwrap();
        store.learn("as").unwrap();
        store.learn("banr").unwrap();
        assert_eq!(store.snapshot(false, false).entries().len(), 0);
        assert_eq!(store.snapshot(true, false).entries().len(), 1);
        let both = store.snapshot(true, true);
        assert_eq!(both.entries().len(), 2);
        assert!(both.entries().iter().any(|e| e.1 == WordRule::Keep));
    }
}
