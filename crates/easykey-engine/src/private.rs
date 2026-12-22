//! The user's own words (R-PDICT-*, docs/design/private-dictionary.md).
//!
//! The engine never sees the list itself, only keyed hashes of the words:
//! the TIP runs inside every app, and their crash dumps must not carry it
//! (R-PDICT-5).

use crate::split_tone;

/// What to do with one word at the word break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordRule {
    /// Always the keys as typed, in V and EV.
    Keep,
    /// Always the Vietnamese word, known syllable or not.
    Vi,
    /// The keys as typed in EV mode.
    En,
    /// Taken back once with Esc: English unless a Vietnamese word is just
    /// before it.
    Lean,
}

impl WordRule {
    pub fn as_wire(self) -> &'static str {
        match self {
            WordRule::Keep => "keep",
            WordRule::Vi => "vi",
            WordRule::En => "en",
            WordRule::Lean => "lean",
        }
    }

    pub fn parse_wire(text: &str) -> Option<Self> {
        match text {
            "keep" => Some(WordRule::Keep),
            "vi" => Some(WordRule::Vi),
            "en" => Some(WordRule::En),
            "lean" => Some(WordRule::Lean),
            _ => None,
        }
    }
}

/// Lookup table built by the shell and shared with every engine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrivateWords {
    key: [u64; 2],
    /// Sorted by hash, one entry per hash.
    entries: Vec<(u64, WordRule)>,
}

impl PrivateWords {
    /// From hashes that were made with the same key. The first entry of a
    /// word wins.
    pub fn from_hashes(key: [u64; 2], mut entries: Vec<(u64, WordRule)>) -> Self {
        entries.sort_by_key(|entry| entry.0);
        entries.dedup_by_key(|entry| entry.0);
        PrivateWords { key, entries }
    }

    pub fn from_words<'a>(
        key: [u64; 2],
        words: impl IntoIterator<Item = (&'a str, WordRule)>,
    ) -> Self {
        let entries = words
            .into_iter()
            .map(|(word, rule)| (word_hash(key, word), rule))
            .collect();
        Self::from_hashes(key, entries)
    }

    pub fn key(&self) -> [u64; 2] {
        self.key
    }

    pub fn entries(&self) -> &[(u64, WordRule)] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn get(&self, word: &str) -> Option<WordRule> {
        if self.entries.is_empty() {
            return None;
        }
        let hash = word_hash(self.key, word);
        self.entries
            .binary_search_by_key(&hash, |entry| entry.0)
            .ok()
            .map(|i| self.entries[i].1)
    }

    /// Rule for the keys of a word.
    pub(crate) fn for_keys(&self, keys: &str) -> Option<WordRule> {
        self.get(keys).filter(|rule| *rule != WordRule::Vi)
    }

    /// Is this composed word one that always stays Vietnamese?
    pub(crate) fn keeps_vietnamese(&self, word: &str) -> bool {
        self.get(word) == Some(WordRule::Vi)
    }
}

/// Hash of a word in lower case. The place of the tone mark does not
/// count, so `hoà` and `hòa` are one word.
pub fn word_hash(key: [u64; 2], word: &str) -> u64 {
    let mut hasher = SipHasher24::new(key);
    let mut tone = None;
    let mut buffer = [0u8; 4];
    for c in word.chars().flat_map(char::to_lowercase) {
        let c = match split_tone(c) {
            Some((base, t)) => {
                tone = Some(t);
                base
            }
            None => c,
        };
        hasher.write(c.encode_utf8(&mut buffer).as_bytes());
    }
    if let Some(tone) = tone {
        hasher.write(&[0, tone as u8]);
    }
    hasher.finish()
}

/// SipHash-2-4 (Aumasson and Bernstein, public domain).
struct SipHasher24 {
    v: [u64; 4],
    tail: u64,
    length: u64,
}

impl SipHasher24 {
    fn new(key: [u64; 2]) -> Self {
        SipHasher24 {
            v: [
                key[0] ^ 0x736f_6d65_7073_6575,
                key[1] ^ 0x646f_7261_6e64_6f6d,
                key[0] ^ 0x6c79_6765_6e65_7261,
                key[1] ^ 0x7465_6462_7974_6573,
            ],
            tail: 0,
            length: 0,
        }
    }

    fn round(&mut self) {
        let [a, b, c, d] = &mut self.v;
        *a = a.wrapping_add(*b);
        *c = c.wrapping_add(*d);
        *b = b.rotate_left(13) ^ *a;
        *d = d.rotate_left(16) ^ *c;
        *a = a.rotate_left(32);
        *c = c.wrapping_add(*b);
        *a = a.wrapping_add(*d);
        *b = b.rotate_left(17) ^ *c;
        *d = d.rotate_left(21) ^ *a;
        *c = c.rotate_left(32);
    }

    fn block(&mut self, m: u64) {
        self.v[3] ^= m;
        self.round();
        self.round();
        self.v[0] ^= m;
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.tail |= u64::from(byte) << (8 * (self.length % 8));
            self.length += 1;
            if self.length.is_multiple_of(8) {
                let m = std::mem::take(&mut self.tail);
                self.block(m);
            }
        }
    }

    fn finish(mut self) -> u64 {
        let last = self.tail | (self.length << 56);
        self.block(last);
        self.v[2] ^= 0xff;
        for _ in 0..4 {
            self.round();
        }
        self.v.iter().fold(0, |hash, v| hash ^ v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siphash_matches_the_published_vectors() {
        // Key 00..0f, messages of 0, 1, 8 and 15 bytes: 00 01 02 ...
        let key = [0x0706_0504_0302_0100, 0x0f0e_0d0c_0b0a_0908];
        for (length, expected) in [
            (0u8, 0x726f_db47_dd0e_0e31u64),
            (1, 0x74f8_39c5_93dc_67fd),
            (8, 0x93f5_f579_9a93_2462),
            (15, 0xa129_ca61_49be_45e5),
        ] {
            let mut hasher = SipHasher24::new(key);
            hasher.write(&(0..length).collect::<Vec<u8>>());
            assert_eq!(hasher.finish(), expected, "{length} bytes");
        }
    }

    #[test]
    fn a_word_is_one_word_in_any_case_and_tone_place() {
        let key = [1, 2];
        assert_eq!(word_hash(key, "Hoà"), word_hash(key, "hòa"));
        assert_ne!(word_hash(key, "hoà"), word_hash(key, "hoá"));
        assert_ne!(word_hash(key, "hoà"), word_hash([1, 3], "hoà"));
    }
}
