//! Abbreviated consonants (spec.md 3.4.1), three settings that are off by
//! default: doubled consonants (`cca` for `cha`, `lonn` for `long`), one
//! key for a first consonant (`fa` for `pha`) and one key for a last
//! consonant (`dag` for `dang`).
//!
//! The full form counts only if it is a real Vietnamese syllable, and an
//! English word (`dog`, `book`, `inn`) is left alone unless it carries a
//! tone key. That test needs the whole word, so it waits for the word
//! break; only a doubled first consonant, which starts no word in either
//! language, is written out while the word is typed.

use crate::{compose_keys, dict, is_vowel, split_tone, tone_of, vni_tone, Context, Method};

/// Listed English words that hardly anyone types, unlike what they stand
/// for here (`fa` for `pha`).
const RARE_ENGLISH: &[&str] = &["ag", "fa", "tog"];

pub(crate) fn is_rare(keys: &str) -> bool {
    RARE_ENGLISH.contains(&keys)
}

pub(crate) fn on(ctx: &Context) -> bool {
    ctx.quick_typing || ctx.first_consonants || ctx.last_consonants
}

/// The composed word if `raw` abbreviates a Vietnamese syllable.
pub(crate) fn expand(raw: &[char], ctx: &Context, at_break: bool) -> Option<String> {
    if !on(ctx) || raw.len() < 2 || !raw[0].is_ascii_alphabetic() {
        return None;
    }
    let first = first_consonant(raw, ctx);
    if !at_break {
        let doubled = raw[0].eq_ignore_ascii_case(&raw[1]);
        let vowel = raw
            .get(2)
            .is_some_and(|c| is_vowel(c.to_ascii_lowercase()) || c.eq_ignore_ascii_case(&'w'));
        return first
            .filter(|_| doubled && vowel)
            .map(|keys| compose_keys(&keys, ctx, false));
    }
    let keys: String = raw.iter().collect::<String>().to_ascii_lowercase();
    let english = dict::is_english(&keys) && !is_rare(&keys);
    let read = |keys: &[char]| {
        let word = compose_keys(keys, ctx, true);
        let lower = word.to_lowercase();
        let toned = lower.chars().any(|c| split_tone(c).is_some());
        (dict::is_vietnamese(&lower) && (toned || !english)).then_some(word)
    };
    let start = first.as_deref().unwrap_or(raw);
    last_consonant(start, ctx)
        .iter()
        .find_map(|keys| read(keys))
        .or_else(|| first.as_deref().and_then(read))
        .or_else(|| {
            first.as_ref()?;
            last_consonant(raw, ctx).iter().find_map(|keys| read(keys))
        })
}

/// `like` gives its case to `c`.
fn cased(c: char, like: char) -> char {
    if like.is_ascii_uppercase() {
        c.to_ascii_uppercase()
    } else {
        c
    }
}

/// The keys with the first consonant written in full.
fn first_consonant(raw: &[char], ctx: &Context) -> Option<Vec<char>> {
    let (first, second) = (raw[0], raw[1]);
    let key = first.to_ascii_lowercase();
    if ctx.quick_typing && second.to_ascii_lowercase() == key {
        let full = match key {
            'c' => ['c', 'h'],
            'g' => ['g', 'i'],
            'k' => ['k', 'h'],
            'n' => ['n', 'g'],
            'p' => ['p', 'h'],
            'q' => ['q', 'u'],
            't' => ['t', 'h'],
            _ => return None,
        };
        let mut keys = vec![cased(full[0], first), cased(full[1], second)];
        // `ggif` is `gì`, not `giì`.
        let rest = if key == 'g' && raw.get(2).is_some_and(|c| c.eq_ignore_ascii_case(&'i')) {
            &raw[3..]
        } else {
            &raw[2..]
        };
        keys.extend(rest);
        return Some(keys);
    }
    if ctx.first_consonants {
        let full = match key {
            'f' => ['p', 'h'],
            'j' => ['g', 'i'],
            'w' => ['q', 'u'],
            _ => return None,
        };
        let mut keys = vec![cased(full[0], first), cased(full[1], second)];
        let rest = if key == 'j' && second.eq_ignore_ascii_case(&'i') {
            &raw[2..]
        } else {
            &raw[1..]
        };
        keys.extend(rest);
        return Some(keys);
    }
    None
}

/// The keys with the last consonant written in full. The key may have a
/// tone key after it (`dagf`), so there can be two places to look at.
fn last_consonant(raw: &[char], ctx: &Context) -> Vec<Vec<char>> {
    let tone = |c: char| match ctx.method {
        Method::Vni => vni_tone(c).is_some() || c.is_ascii_digit(),
        _ => tone_of(c.to_ascii_lowercase()).is_some(),
    };
    let mut found = Vec::new();
    let mut end = raw.len();
    while end >= 2 {
        let (before, last) = (raw[end - 2], raw[end - 1]);
        let key = last.to_ascii_lowercase();
        if ctx.quick_typing && end >= 3 && before.to_ascii_lowercase() == key {
            let full = match key {
                'n' => Some('g'),
                'c' => Some('h'),
                _ => None,
            };
            if let Some(full) = full {
                let mut keys = raw.to_vec();
                keys[end - 1] = cased(full, last);
                found.push(keys);
            }
        }
        if ctx.last_consonants {
            let full = match key {
                'g' => Some(['n', 'g']),
                'h' => Some(['n', 'h']),
                'k' => Some(['c', 'h']),
                _ => None,
            };
            if let Some(full) = full {
                let mut keys = raw[..end - 1].to_vec();
                keys.extend(full.map(|c| cased(c, last)));
                keys.extend(&raw[end..]);
                found.push(keys);
            }
        }
        if !tone(last) {
            break;
        }
        end -= 1;
    }
    found
}
