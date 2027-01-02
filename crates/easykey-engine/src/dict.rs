//! Bundled dictionaries (spec.md section 4, R-DICT-*).
//!
//! The three data files are compiled in: read-only pages of the module,
//! shared by every process that loads it, with nothing to open, map or
//! fetch at runtime. Each file is sorted by UTF-8 bytes, one entry per
//! line, so a lookup is a binary search that allocates nothing.
//! `tools/build_dict.py` writes them.

use crate::Tone;

static VI_SYLLABLES: &str = include_str!("../data/vi-syllables.txt");
static EN_WORDS: &str = include_str!("../data/en-words.txt");
/// `keys \t reading \t language in V \t language in EV`.
static PAIRS: &str = include_str!("../data/en-vi-pairs.tsv");

/// Where the word lists are, for a program that keeps them in memory: a word
/// that nobody typed yet is otherwise read from the disk while its key waits.
pub fn word_lists() -> [&'static [u8]; 3] {
    [VI_SYLLABLES, EN_WORDS, PAIRS].map(str::as_bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Vi,
    En,
}

/// The line of `data` whose first tab-separated field is `key`.
fn find_line<'a>(data: &'a str, key: &str) -> Option<&'a str> {
    let bytes = data.as_bytes();
    let (mut low, mut high) = (0, bytes.len());
    while low < high {
        // Widen the middle to the whole line around it.
        let mid = low + (high - low) / 2;
        let start = bytes[low..mid]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(low, |i| low + i + 1);
        let end = bytes[mid..high]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(high, |i| mid + i);
        let line = &data[start..end];
        let field = line.split('\t').next().unwrap_or(line);
        match field.as_bytes().cmp(key.as_bytes()) {
            std::cmp::Ordering::Equal => return Some(line),
            std::cmp::Ordering::Less => low = end + 1,
            std::cmp::Ordering::Greater => high = start,
        }
    }
    None
}

/// Is this lower-case word in the English list?
pub fn is_english(word: &str) -> bool {
    !word.is_empty() && find_line(EN_WORDS, word).is_some()
}

/// What stands after the apostrophe of `didn't`, `we're`, `what's`.
pub fn is_contraction_end(keys: &str) -> bool {
    matches!(keys, "d" | "ll" | "m" | "re" | "s" | "t" | "ve")
}

/// Is this lower-case word a Vietnamese syllable, wherever its tone mark
/// is placed (`hoà` and `hòa`)?
pub fn is_vietnamese(word: &str) -> bool {
    // Longest syllable: `nghiêng`, 8 bytes; 24 leaves room and keeps the
    // key on the stack.
    let mut key = [0u8; 24];
    let mut len = 0;
    let mut tone = None;
    for c in word.chars() {
        let c = match crate::split_tone(c) {
            Some((base, t)) => {
                if tone.replace(t).is_some() {
                    return false;
                }
                base
            }
            None => c,
        };
        if len + c.len_utf8() > key.len() {
            return false;
        }
        len += c.encode_utf8(&mut key[len..]).len();
    }
    let Ok(base) = std::str::from_utf8(&key[..len]) else {
        return false;
    };
    if base.is_empty() || find_line(VI_SYLLABLES, base).is_none() {
        return false;
    }
    // A stop final carries only sắc or nặng; `k` ends place names (`Đăk`).
    let stop = base.ends_with(['c', 'p', 't']) || base.ends_with("ch");
    !stop || matches!(tone, Some(Tone::Acute | Tone::Dot))
}

/// A name from the Central Highlands: a syllable that ends in `k` where
/// Vietnamese has `c`, with a mark that tells it from a foreign word (`Đak`,
/// `Pék`, `Rốk`). It starts with a consonant. Like every stop final it carries only sắc or nặng.
pub fn is_place_name(word: &str) -> bool {
    let Some(start) = word.strip_suffix('k') else {
        return false;
    };
    let toned = |tone: Tone| {
        start
            .chars()
            .any(|c| crate::split_tone(c).is_some_and(|t| t.1 == tone))
    };
    if [Tone::Grave, Tone::Hook, Tone::Tilde]
        .into_iter()
        .any(toned)
    {
        return false;
    }
    let plain: String = start
        .chars()
        .map(|c| crate::split_tone(c).map_or(c, |(base, _)| base))
        .chain(['c'])
        .collect();
    let consonant = !plain.starts_with(|c| "aăâeêioôơuưy".contains(c));
    consonant && !word.is_ascii() && find_line(VI_SYLLABLES, &plain).is_some()
}

/// Pairs that EV mode reads as Vietnamese on their own, but whose
/// Vietnamese reading hardly ever stands before an English word. When an
/// English word follows, the pair was English too: `as far`. Words such as
/// `sẽ`, `cả` or `tên` are not here, because `sẽ check` and `tên file` are
/// ordinary Vietnamese sentences. Sorted.
static ENGLISH_BEFORE_ENGLISH: &[&str] = &[
    "as", "beef", "bees", "beets", "bets", "bins", "boar", "boas", "choir", "coats", "coax",
    "docs", "doom", "dots", "gangs", "gaps", "goof", "gown", "gowns", "gums", "gus", "guts",
    "hair", "hens", "hips", "hoax", "hoes", "hoops", "hops", "kits", "laps", "lawns", "lays",
    "liar", "loops", "loots", "mans", "moans", "moms", "mums", "oats", "ops", "pair", "pins",
    "pips", "poets", "pups", "queer", "quits", "rams", "reef", "reps", "rips", "roar", "sans",
    "sis", "soaps", "soar", "suns", "thus", "traps", "trims", "vets", "vex", "vow", "vows",
];

pub fn is_english_before_english(keys: &str) -> bool {
    ENGLISH_BEFORE_ENGLISH.binary_search(&keys).is_ok()
}

/// Pairs read as English on their own, whose Vietnamese reading is the
/// likely one when a Vietnamese word follows: `its khi` is `ít khi`. Words
/// that Vietnamese sentences borrow (`mix`, `list`, `bus`, `box`, `test`)
/// are not here: `list này` stays. Sorted.
static VIETNAMESE_BEFORE_VIETNAMESE: &[&str] = &[
    "beer", "bits", "boo", "caps", "chair", "chaos", "chef", "chest", "cows", "cuts", "gays",
    "has", "his", "hits", "how", "its", "last", "lots", "lungs", "lust", "mar", "mist", "must",
    "nest", "noon", "nor", "own", "rats", "rays", "roof", "roots", "tar", "this", "tits", "toes",
    "too", "tops", "ups", "vary",
];

pub fn is_vietnamese_before_vietnamese(keys: &str) -> bool {
    VIETNAMESE_BEFORE_VIETNAMESE.binary_search(&keys).is_ok()
        || matches!(keys, "did" | "theme" | "there" | "these")
}

/// `theme này` is about a theme, while `theme vào` is `thêm vào`.
pub fn is_borrowed_before(keys: &str, next: &str) -> bool {
    const ABOUT_A_THEME: &[&str] = &[
        "bị", "bạn", "cũ", "của", "gốc", "hiện", "khác", "kia", "kính", "là", "mặc", "nào", "này",
        "noel", "nền", "sáng", "sứ", "tối", "tết", "đang", "đen", "đó", "đấy", "đẹp", "ấy",
    ];
    keys == "theme" && ABOUT_A_THEME.contains(&next)
}

/// Words of chats that look like no language, or like English, and yet tell
/// that the sentence is Vietnamese: `em thêm`, `ko thêm`.
pub fn is_vietnamese_cue(before: &str) -> bool {
    matches!(before, "dc" | "em" | "k" | "ko" | "đc")
}

/// Words before `theme` that make it the look of a program.
pub fn is_about_a_theme(before: &str) -> bool {
    matches!(
        before,
        "css" | "custom" | "dark" | "default" | "diện" | "light" | "my" | "new" | "this" | "đổi"
    )
}

/// English words that Vietnamese sentences use, and that `thêm` follows far
/// more often than `theme` does where Vietnamese is typed: `add thêm`,
/// `test thêm`. Not `dark`, `change` or `default`.
pub fn takes_more(before: &str) -> bool {
    const TAKE_MORE: &[&str] = &[
        "add", "app", "ask", "backup", "book", "build", "buy", "call", "chat", "check", "code",
        "comment", "copy", "file", "fix", "follow", "help", "import", "invite", "join", "like",
        "list", "log", "mail", "mix", "note", "order", "paste", "ping", "post", "print", "review",
        "save", "scan", "search", "send", "set", "share", "ship", "support", "tag", "team", "test",
        "train", "try", "up", "update", "upload", "user", "view",
    ];
    TAKE_MORE.contains(&before)
}

/// English words with a doubled tone key that are far more common than the
/// word with one: `loss` is not meant as `los`.
pub fn is_doubled(keys: &str) -> bool {
    matches!(
        keys,
        "hajj" | "less" | "loss" | "mass" | "mess" | "pass" | "piss" | "puss"
    )
}

/// A word, and the words before it that make it the other reading.
type Exceptions = &'static [(&'static str, &'static [&'static str])];

fn is_listed(list: Exceptions, keys: &str, before: &str) -> bool {
    list.binary_search_by_key(&keys, |entry| entry.0)
        .is_ok_and(|at| !list[at].1.contains(&before))
}

/// English words that Vietnamese sentences borrow, and whose Vietnamese
/// reading is rare or no word at all: `bài test`. The words after each make it
/// Vietnamese all the same: `bánh tét`, `hai lít`. Sorted.
static BORROWED: Exceptions = &[
    ("air", &["cửa", "vượt", "đày"]),
    ("asap", &["xã"]),
    ("bias", &[]),
    ("boast", &[]),
    ("boats", &[]),
    ("boom", &[]),
    ("boost", &[]),
    ("bore", &[]),
    ("born", &[]),
    ("box", &["bõ", "cho", "chẳng"]),
    ("burn", &[]),
    ("bury", &[]),
    (
        "bus",
        &[
            "bé", "bỏ", "bụ", "cho", "chưa", "con", "cứ", "em", "không", "mẹ", "ti", "trẻ", "vừa",
            "đang", "được", "đòi",
        ],
    ),
    ("busy", &[]),
    ("buys", &[]),
    ("charm", &[]),
    ("cheer", &[]),
    ("chose", &[]),
    ("chosen", &[]),
    ("coast", &[]),
    ("coats", &[]),
    ("core", &[]),
    ("corn", &[]),
    ("cors", &[]),
    ("cost", &[]),
    ("darn", &[]),
    ("dawn", &[]),
    ("days", &["dơ", "áy"]),
    ("deer", &[]),
    ("docs", &["nói", "tán"]),
    ("does", &[]),
    ("doom", &[]),
    ("door", &[]),
    ("dorm", &[]),
    ("dose", &[]),
    ("down", &[]),
    ("downs", &[]),
    ("dust", &["nhút"]),
    ("er", &[]),
    ("ex", &[]),
    ("gas", &[]),
    ("goats", &[]),
    ("goes", &[]),
    ("gore", &[]),
    ("gown", &[]),
    ("guns", &[]),
    ("guys", &[]),
    ("harm", &[]),
    ("her", &[]),
    ("horn", &[]),
    ("host", &["ca", "chim", "líu", "tiếng"]),
    ("how", &["hơ", "ngồi"]),
    ("is", &[]),
    ("keen", &[]),
    ("keeps", &[]),
    ("kits", &[]),
    ("lets", &["cù", "leo", "tái", "xanh"]),
    ("lisa", &[]),
    (
        "list",
        &[
            "ba", "bảy", "bốn", "chín", "hai", "mươi", "mười", "mấy", "mỗi", "một", "nghìn", "năm",
            "nửa", "sáu", "trăm", "tám", "vài",
        ],
    ),
    ("loans", &[]),
    ("lois", &[]),
    ("lore", &[]),
    ("lose", &[]),
    ("lost", &["lót", "tã"]),
    ("maps", &[]),
    ("more", &[]),
    ("most", &["mót"]),
    ("nora", &[]),
    ("norm", &[]),
    ("nose", &[]),
    (
        "now",
        &["buộc", "chiếc", "cài", "cái", "hình", "thắt", "đeo"],
    ),
    ("of", &[]),
    ("or", &[]),
    ("ore", &[]),
    ("pair", &[]),
    ("par", &[]),
    ("past", &[]),
    ("pawn", &[]),
    ("pays", &[]),
    ("peer", &[]),
    ("pens", &[]),
    ("per", &[]),
    ("pest", &[]),
    ("pets", &[]),
    ("poems", &[]),
    ("poets", &[]),
    ("poor", &[]),
    ("pops", &[]),
    ("porn", &[]),
    ("pose", &[]),
    ("post", &[]),
    ("pots", &[]),
    ("puts", &[]),
    ("queens", &[]),
    ("reps", &[]),
    ("roast", &[]),
    ("room", &["nổi", "phấn"]),
    ("rooms", &[]),
    ("rosa", &[]),
    ("rose", &[]),
    ("rows", &[]),
    ("sax", &["suồng"]),
    ("says", &[]),
    ("see", &["sum", "sê"]),
    ("seem", &[]),
    ("seems", &[]),
    ("seen", &["con", "loài", "nhông", "ốc"]),
    ("sees", &[]),
    ("sims", &[]),
    ("sofa", &[]),
    ("sons", &["đái"]),
    ("soon", &[]),
    ("sore", &[]),
    ("sums", &[]),
    ("taxi", &[]),
    ("teens", &[]),
    ("tens", &[]),
    ("term", &[]),
    ("test", &["bánh"]),
    ("thats", &[]),
    ("those", &[]),
    ("tips", &[]),
    ("tons", &[]),
    ("tore", &[]),
    ("torn", &[]),
    ("town", &[]),
    ("trees", &[]),
    ("trips", &[]),
    ("troops", &[]),
    ("turn", &[]),
    ("usa", &["lá", "lúa", "vàng"]),
    ("vest", &["nạo", "tàu", "vơ"]),
    ("visa", &[]),
    ("war", &[]),
    ("was", &[]),
    ("wax", &[]),
];

pub fn is_borrowed(keys: &str, before: &str) -> bool {
    is_listed(BORROWED, keys, before)
}

/// English words that are a common Vietnamese one with a mark key typed late:
/// `có there` is `có thể`. Not after the words listed with each: `đổi theme`.
/// Every other English word stays as typed. Sorted.
static LATE_VIETNAMESE: Exceptions = &[
    ("ana", &[]),
    ("bongo", &[]),
    ("bongos", &[]),
    ("cocos", &[]),
    ("congo", &[]),
    ("dad", &[]),
    ("dads", &[]),
    ("dana", &[]),
    ("deed", &[]),
    ("deeds", &[]),
    ("did", &[]),
    ("dodo", &[]),
    ("dodos", &[]),
    ("dud", &[]),
    ("duds", &[]),
    ("hausa", &[]),
    ("homo", &[]),
    ("lama", &[]),
    ("lamas", &[]),
    ("lana", &[]),
    ("laura", &[]),
    ("locos", &[]),
    ("maya", &["người"]),
    ("mayas", &[]),
    ("menes", &[]),
    ("mono", &[]),
    ("moro", &[]),
    ("ono", &[]),
    ("rene", &[]),
    ("sana", &[]),
    ("theme", &["bộ", "chọn", "chủ", "cái", "dùng", "một", "đổi"]),
    ("there", &[]),
    ("these", &[]),
];

/// Those of them that are Vietnamese in V mode with no word before them too:
/// `thêm`, `thế` and `thể` are among the most common words there are.
pub fn is_vietnamese_first(keys: &str) -> bool {
    matches!(keys, "dad" | "dads" | "did" | "theme" | "there" | "these")
}

pub fn is_late_vietnamese(keys: &str, before: &str) -> bool {
    is_listed(LATE_VIETNAMESE, keys, before)
}

/// Reviewed choice for a key sequence that reads both ways, used when no
/// word before it settles the language.
pub fn pair_choice(keys: &str, mixed: bool) -> Option<Lang> {
    let field = find_line(PAIRS, keys)?
        .split('\t')
        .nth(if mixed { 3 } else { 2 })?;
    match field {
        "en" => Some(Lang::En),
        "vi" => Some(Lang::Vi),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_found_and_files_are_sorted() {
        for data in [VI_SYLLABLES, EN_WORDS, PAIRS] {
            assert!(!data.contains('\r'), "checked out with CRLF");
            let mut previous = "";
            for line in data.lines() {
                let key = line.split('\t').next().unwrap();
                assert!(previous.as_bytes() < key.as_bytes(), "{previous} {key}");
                assert_eq!(find_line(data, key), Some(line));
                previous = key;
            }
        }
        for absent in ["", "a0", "zzzz", "tes", "ư0"] {
            assert_eq!(find_line(EN_WORDS, absent), None, "{absent}");
        }
    }

    #[test]
    fn common_st_words_stay_english_on_their_own() {
        for keys in ["last", "list", "lost", "lust", "mist", "must", "rest"] {
            for mixed in [false, true] {
                assert_eq!(pair_choice(keys, mixed), Some(Lang::En), "{keys}");
            }
        }
    }

    #[test]
    fn revisable_words_are_sorted_pairs() {
        for list in [ENGLISH_BEFORE_ENGLISH, VIETNAMESE_BEFORE_VIETNAMESE] {
            assert!(list.windows(2).all(|w| w[0] < w[1]));
            for word in list {
                assert!(pair_choice(word, true).is_some(), "{word}");
            }
        }
    }

    #[test]
    fn borrowed_words_are_sorted_english() {
        assert!(BORROWED.windows(2).all(|w| w[0].0 < w[1].0));
        for (word, _) in BORROWED {
            assert!(is_english(word), "{word}");
        }
    }

    #[test]
    fn vietnamese_syllables() {
        for word in [
            "tiếng", "việt", "nghiêng", "hoà", "hòa", "quý", "quí", "gì", "giếng", "đắk", "ừm",
            "ạ", "tuýp", "quỳnh",
        ] {
            assert!(is_vietnamese(word), "{word}");
        }
        for word in ["mák", "tiêt", "bòt", "ngà̀", "cế", "test", "áe", "hello", ""] {
            assert!(!is_vietnamese(word), "{word}");
        }
    }

    #[test]
    fn pairs_agree_with_both_dictionaries() {
        for line in PAIRS.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(fields.len(), 4, "{line}");
            assert!(is_english(fields[0]), "{line}");
            assert!(is_vietnamese(fields[1]), "{line}");
            for choice in &fields[2..] {
                assert!(matches!(*choice, "vi" | "en"), "{line}");
            }
        }
    }
}
