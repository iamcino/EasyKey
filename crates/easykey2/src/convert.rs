//! "Convert text": Vietnamese text in the old font encodings to Unicode and
//! back. Nothing here is logged or stored.

use crate::settings::Encoding;
use crate::ConvertWindow;
use easykey_engine::{convert_code_table, dict, CodeTable};
use slint::ComponentHandle;
use std::collections::HashMap;

const LETTERS: &str = "áàảãạăắằẳẵặâấầẩẫậéèẻẽẹêếềểễệíìỉĩịóòỏõọôốồổỗộơớờởỡợúùủũụưứừửữựýỳỷỹỵđ";

fn code_table(encoding: Encoding) -> CodeTable {
    match encoding {
        Encoding::Unicode => CodeTable::Unicode,
        Encoding::Tcvn3 => CodeTable::Tcvn3,
        Encoding::VniWindows => CodeTable::VniWindows,
    }
}

pub fn encode(text: &str, to: Encoding) -> String {
    convert_code_table(text, code_table(to))
}

/// To Unicode, one code per letter.
pub fn decode(text: &str, from: Encoding) -> String {
    match from {
        Encoding::Unicode => compose(text),
        Encoding::VniWindows => replace_codes(text, from),
        Encoding::Tcvn3 => {
            let text: String = text.chars().map(control_code).collect();
            text.split_inclusive('\n').map(tcvn3_line).collect()
        }
    }
}

/// Longest code first: VNI writes most letters as a base and a mark.
fn replace_codes(text: &str, from: Encoding) -> String {
    let letters = LETTERS.to_string() + &LETTERS.to_uppercase();
    let codes: HashMap<Vec<char>, char> = letters
        .chars()
        .map(|letter| (encode(&letter.to_string(), from).chars().collect(), letter))
        .collect();
    let text: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let found = [2, 1].into_iter().find_map(|len| {
            let letter = codes.get(text.get(at..at + len)?)?;
            Some((len, *letter))
        });
        let (len, letter) = found.unwrap_or((1, text[at]));
        out.push(letter);
        at += len;
    }
    out
}

/// Programs that read TCVN3 text as Windows-1252 turn its codes 80 to 9F
/// into other characters. Quotes, dashes and dots are left out: they are far
/// more often what they look like.
fn control_code(c: char) -> char {
    const WINDOWS_1252: [(char, char); 19] = [
        ('€', '\u{80}'),
        ('‚', '\u{82}'),
        ('ƒ', '\u{83}'),
        ('„', '\u{84}'),
        ('†', '\u{86}'),
        ('‡', '\u{87}'),
        ('ˆ', '\u{88}'),
        ('‰', '\u{89}'),
        ('Š', '\u{8a}'),
        ('‹', '\u{8b}'),
        ('Œ', '\u{8c}'),
        ('Ž', '\u{8e}'),
        ('˜', '\u{98}'),
        ('™', '\u{99}'),
        ('š', '\u{9a}'),
        ('›', '\u{9b}'),
        ('œ', '\u{9c}'),
        ('ž', '\u{9e}'),
        ('Ÿ', '\u{9f}'),
    ];
    let code = WINDOWS_1252.iter().find(|(shown, _)| *shown == c);
    code.map_or(c, |(_, code)| *code)
}

/// TCVN3 capitals with a tone were written with the small letter and a font
/// that shows only capitals. The letters around them tell.
fn tcvn3_line(line: &str) -> String {
    let all_capitals = |text: &str| {
        let plain = || text.chars().filter(char::is_ascii_alphabetic);
        plain().count() >= 2 && plain().all(|c| c.is_ascii_uppercase())
    };
    if all_capitals(line) {
        return replace_codes(line, Encoding::Tcvn3).to_uppercase();
    }
    line.split_inclusive(char::is_whitespace)
        .map(|word| {
            let shown = replace_codes(word, Encoding::Tcvn3);
            if all_capitals(word) {
                shown.to_uppercase()
            } else {
                shown
            }
        })
        .collect()
}

/// Marks that follow their letter, as macOS and some programs write them.
fn compose(text: &str) -> String {
    // Shapes before tones: `ậ` may come as a, dot below, circumflex.
    const MARKS: [char; 8] = [
        '\u{302}', '\u{306}', '\u{31b}', '\u{301}', '\u{300}', '\u{309}', '\u{303}', '\u{323}',
    ];
    const SHAPED: [(char, char, char); 6] = [
        ('a', '\u{302}', 'â'),
        ('e', '\u{302}', 'ê'),
        ('o', '\u{302}', 'ô'),
        ('a', '\u{306}', 'ă'),
        ('o', '\u{31b}', 'ơ'),
        ('u', '\u{31b}', 'ư'),
    ];
    const VOWELS: &str = "aăâeêioôơuưy";
    // In the order of the tones in `MARKS` and `LETTERS`.
    let toned = |vowel: char, tone: usize| -> Option<char> {
        let first = "áắấéếíóốớúứý".chars();
        let start = VOWELS.chars().zip(first).find(|(v, _)| *v == vowel)?.1;
        let from = LETTERS.chars().position(|letter| letter == start)?;
        LETTERS.chars().nth(from + tone)
    };
    let plain = |letter: char| -> (char, Option<usize>) {
        let found = VOWELS
            .chars()
            .flat_map(|vowel| (0..5).map(move |tone| (vowel, tone)))
            .find(|(vowel, tone)| toned(*vowel, *tone) == Some(letter));
        found.map_or((letter, None), |(vowel, tone)| (vowel, Some(tone)))
    };

    let mut out = String::with_capacity(text.len());
    let mut text = text.chars().peekable();
    while let Some(letter) = text.next() {
        let mut marks = Vec::new();
        while let Some(mark) = text.next_if(|c| MARKS.contains(c)) {
            marks.push(mark);
        }
        if marks.is_empty() {
            out.push(letter);
            continue;
        }
        let written = marks.clone();
        marks.sort_by_key(|mark| MARKS.iter().position(|known| known == mark));
        let small = letter.to_lowercase().next().unwrap_or(letter);
        let (mut vowel, mut tone) = plain(small);
        let mut known = true;
        for mark in marks {
            let at = MARKS.iter().position(|known| *known == mark).unwrap_or(0);
            if at >= 3 {
                known &= tone.replace(at - 3).is_none();
            } else if let Some(shaped) = SHAPED.iter().find(|s| s.0 == vowel && s.1 == mark) {
                vowel = shaped.2;
            } else {
                known = false;
            }
        }
        let whole = tone.map_or(Some(vowel), |tone| toned(vowel, tone));
        match whole.filter(|_| known) {
            Some(whole) if letter != small => out.extend(whole.to_uppercase()),
            Some(whole) => out.push(whole),
            None => {
                out.push(letter);
                out.extend(written);
            }
        }
    }
    out
}

/// The encoding that turns the most words into Vietnamese ones.
pub fn detect(text: &str) -> Encoding {
    // Enough to tell, and quick with a whole book in the clipboard.
    let sample: String = text.chars().take(20_000).collect();
    let score = |encoding| -> i64 {
        decode(&sample, encoding)
            .split(|c: char| c.is_whitespace() || c.is_ascii_punctuation() || c.is_ascii_digit())
            .filter(|word| !word.is_ascii())
            .map(|word| match dict::is_vietnamese(&word.to_lowercase()) {
                true => 1,
                false => -1,
            })
            .sum()
    };
    let mut best = (Encoding::Unicode, score(Encoding::Unicode));
    for encoding in [Encoding::Tcvn3, Encoding::VniWindows] {
        let score = score(encoding);
        if score > best.1 {
            best = (encoding, score);
        }
    }
    best.0
}

/// What else to do with the letters, as numbered in the window.
fn restyle(text: String, letter_case: i32, strip_marks: bool) -> String {
    let text = match letter_case {
        1 => text.to_uppercase(),
        2 => text.to_lowercase(),
        3 => text
            .split_inclusive(char::is_whitespace)
            .flat_map(|word| {
                let mut letters = word.chars();
                let first = letters.find(|c| c.is_alphabetic());
                let before = word.chars().take_while(|c| !c.is_alphabetic());
                before
                    .chain(first.into_iter().flat_map(char::to_uppercase))
                    .chain(letters.as_str().to_lowercase().chars().collect::<Vec<_>>())
                    .collect::<Vec<_>>()
            })
            .collect(),
        4 => sentences(&text),
        _ => text,
    };
    if strip_marks {
        text.chars().map(without_marks).collect()
    } else {
        text
    }
}

/// Small letters, but a capital where a sentence or a line starts.
fn sentences(text: &str) -> String {
    let mut start = true;
    let mut ended = false;
    text.to_lowercase()
        .chars()
        .flat_map(|c| {
            // `3.5` and `cino.work` go on; `. ` ends the sentence.
            start |= c == '\n' || (ended && c.is_whitespace());
            ended = matches!(c, '.' | '!' | '?') || (ended && matches!(c, '"' | ')' | '”' | '’'));
            let capital = start && c.is_alphabetic();
            start &= !c.is_alphanumeric();
            let upper = capital.then(|| c.to_uppercase());
            upper.into_iter().flatten().chain((!capital).then_some(c))
        })
        .collect()
}

fn without_marks(letter: char) -> char {
    // How many of `LETTERS` in a row belong to each plain letter.
    const PLAIN: [(char, usize); 7] = [
        ('a', 17),
        ('e', 11),
        ('i', 5),
        ('o', 17),
        ('u', 11),
        ('y', 5),
        ('d', 1),
    ];
    let small = letter.to_lowercase().next().unwrap_or(letter);
    let Some(at) = LETTERS.chars().position(|known| known == small) else {
        return letter;
    };
    let plain = PLAIN
        .into_iter()
        .flat_map(|(plain, count)| std::iter::repeat_n(plain, count))
        .nth(at)
        .unwrap_or(letter);
    if letter == small {
        plain
    } else {
        plain.to_ascii_uppercase()
    }
}

/// The same pure conversion for the Slint and native WinUI shells.
pub fn compute(
    text: &str,
    from_index: i32,
    to_index: i32,
    letter_case: i32,
    strip_marks: bool,
) -> (String, i32) {
    const ENCODINGS: [Encoding; 3] = [Encoding::Unicode, Encoding::Tcvn3, Encoding::VniWindows];
    let pick = |index: i32| usize::try_from(index).ok().and_then(|at| ENCODINGS.get(at));
    let from = pick(from_index - 1)
        .copied()
        .unwrap_or_else(|| detect(text));
    let to = match to_index {
        3 => CodeTable::UnicodeCombining,
        to => code_table(pick(to).copied().unwrap_or_default()),
    };
    let shown = restyle(decode(text, from), letter_case, strip_marks);
    (
        convert_code_table(&shown, to),
        if text.is_empty() {
            -1
        } else {
            ENCODINGS
                .iter()
                .position(|e| *e == from)
                .map_or(-1, |i| i as i32)
        },
    )
}
/// Keeps the result in the window in step with the text and the choices.
pub fn wire(ui: &ConvertWindow) {
    let weak = ui.as_weak();
    ui.on_convert(move || {
        let Some(ui) = weak.upgrade() else { return };
        let (result, found) = compute(
            &ui.get_source(),
            ui.get_from(),
            ui.get_to(),
            ui.get_letter_case(),
            ui.get_strip_marks(),
        );
        ui.set_result(result.into());
        ui.set_found(found);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Cộng hoà xã hội chủ nghĩa Việt Nam, Độc lập - Tự do - Hạnh phúc. \
        Ngoài trời gió thổi, chị ấy vẫn đợi người bạn cũ ở quán nước 24/7.";

    #[test]
    fn window_projection_matches_detected_and_explicit_encodings() {
        let coded = encode("Việt Nam", Encoding::VniWindows);
        assert_eq!(compute(&coded, 0, 0, 0, false), ("Việt Nam".into(), 2));
        assert_eq!(compute(&coded, 3, 0, 1, false), ("VIỆT NAM".into(), 2));
        assert_eq!(compute("Việt Nam", 1, 0, 0, true), ("Viet Nam".into(), 0));
        assert_eq!(compute("", 0, 0, 0, false), (String::new(), -1));
    }

    #[test]
    fn every_letter_survives_a_round_trip() {
        for letter in LETTERS.chars().chain(LETTERS.to_uppercase().chars()) {
            for encoding in [Encoding::Tcvn3, Encoding::VniWindows] {
                let coded = encode(&letter.to_string(), encoding);
                assert_eq!(decode(&coded, encoding), letter.to_string(), "{encoding:?}");
            }
            let marks = convert_code_table(&letter.to_string(), CodeTable::UnicodeCombining);
            assert_eq!(decode(&marks, Encoding::Unicode), letter.to_string());
        }
    }

    #[test]
    fn the_encoding_is_recognised() {
        for encoding in [Encoding::Unicode, Encoding::Tcvn3, Encoding::VniWindows] {
            let coded = encode(TEXT, encoding);
            assert_eq!(detect(&coded), encoding);
            assert_eq!(decode(&coded, encoding), TEXT);
        }
        assert_eq!(detect("plain English text"), Encoding::Unicode);
        assert_eq!(detect("là"), Encoding::Unicode);
        assert_eq!(detect("café, naïve"), Encoding::Unicode);
        assert_eq!(detect(""), Encoding::Unicode);
    }

    #[test]
    fn small_codes_among_capitals_are_capitals() {
        // "HÀ NỘI" as typed with a capitals font.
        assert_eq!(decode("Hµ NéI", Encoding::Tcvn3), "HÀ NỘI");
        assert_eq!(decode("Hµ Néi", Encoding::Tcvn3), "Hà Nội");
        assert_eq!(decode("tØNH Hµ Nam", Encoding::Tcvn3), "tỉNH Hà Nam");
    }

    #[test]
    fn letters_change_case_and_lose_their_marks() {
        let done = |case, strip| restyle("(Đường) ăn ỨNG Ý".into(), case, strip);
        assert_eq!(done(0, false), "(Đường) ăn ỨNG Ý");
        assert_eq!(done(1, false), "(ĐƯỜNG) ĂN ỨNG Ý");
        assert_eq!(done(2, false), "(đường) ăn ứng ý");
        assert_eq!(done(3, false), "(Đường) Ăn Ứng Ý");
        assert_eq!(done(4, false), "(Đường) ăn ứng ý");
        let done = |text: &str| restyle(text.into(), 4, false);
        assert_eq!(
            done("ĐI CHỢ. mua 3.5 CÂN \"cá!\" rồi VỀ\n- nấu ăn? ừ"),
            "Đi chợ. Mua 3.5 cân \"cá!\" Rồi về\n- Nấu ăn? Ừ"
        );
        let done = |case, strip| restyle("(Đường) ăn ỨNG Ý".into(), case, strip);
        assert_eq!(done(0, true), "(Duong) an UNG Y");
        for letter in LETTERS.chars() {
            assert!(without_marks(letter).is_ascii(), "{letter}");
        }
        assert_eq!(restyle("ộ ệ ự ỵ ị ặ".into(), 0, true), "o e u y i a");
    }

    #[test]
    fn marks_come_in_any_order() {
        assert_eq!(decode("Vie\u{323}\u{302}t", Encoding::Unicode), "Việt");
        assert_eq!(decode("Vie\u{302}\u{323}t", Encoding::Unicode), "Việt");
        assert_eq!(decode("n\u{303}", Encoding::Unicode), "n\u{303}");
    }
}
