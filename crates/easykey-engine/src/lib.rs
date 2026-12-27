//! EasyKey 2.0 composition engine: pure, deterministic, no OS calls,
//! no file I/O (spec.md section 1, R-ARCH-3).
//!
//! Covers Telex, VNI and Simple Telex, tones and their placement,
//! boundaries, editing, Esc restore, smart typing, the modes, shortcuts,
//! code tables and the dictionaries. `ek-replay` runs it on the corpus.
//!
//! Clean-room: written only from `docs/` and the corpus in this
//! repository. No 1.x code is in here (R-LIC-2).

#![forbid(unsafe_code)]

pub mod dict;
pub mod private;
mod quick;

use dict::Lang;

/// Input method (spec.md section 1 `Context.method`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Telex,
    Vni,
    SimpleTelex,
}

/// Language mode (spec.md section 3.5): V composes every word, EV
/// composes Vietnamese and keeps English words, E passes through literally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    V,
    Ev,
    E,
}

impl Mode {
    /// Alt+Z cycle V -> EV -> E -> V (spec.md section 3.5).
    pub fn next(self) -> Mode {
        match self {
            Mode::V => Mode::Ev,
            Mode::Ev => Mode::E,
            Mode::E => Mode::V,
        }
    }
}

/// Which shell drives the engine (spec.md section 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Tsf,
    Hook,
}

/// Output code table (spec.md section 3.7). The engine core always
/// produces Unicode NFC; conversion to a table is a pure function at
/// the shell edge ([`convert_code_table`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeTable {
    #[default]
    Unicode,
    Tcvn3,
    VniWindows,
    UnicodeCombining,
}

impl CodeTable {
    /// Legacy `vCodeTable` values pinned by the corpus rows:
    /// 0 Unicode, 1 TCVN3 ABC, 2 VNI Windows, 3 Unicode combining.
    pub fn from_legacy_value(value: &str) -> Option<CodeTable> {
        match value {
            "0" => Some(CodeTable::Unicode),
            "1" => Some(CodeTable::Tcvn3),
            "2" => Some(CodeTable::VniWindows),
            "3" => Some(CodeTable::UnicodeCombining),
            _ => None,
        }
    }
}

fn tcvn3_char(c: char) -> char {
    match c {
        '\u{e1}' => '\u{b8}',
        '\u{e0}' => '\u{b5}',
        '\u{1ea3}' => '\u{b6}',
        '\u{e3}' => '\u{b7}',
        '\u{1ea1}' => '\u{b9}',
        '\u{103}' => '\u{a8}',
        '\u{1eaf}' => '\u{be}',
        '\u{1eb1}' => '\u{bb}',
        '\u{1eb3}' => '\u{bc}',
        '\u{1eb5}' => '\u{bd}',
        '\u{1eb7}' => '\u{c6}',
        '\u{e2}' => '\u{a9}',
        '\u{1ea5}' => '\u{ca}',
        '\u{1ea7}' => '\u{c7}',
        '\u{1ea9}' => '\u{c8}',
        '\u{1eab}' => '\u{c9}',
        '\u{1ead}' => '\u{cb}',
        '\u{e9}' => '\u{d0}',
        '\u{e8}' => '\u{cc}',
        '\u{1ebb}' => '\u{ce}',
        '\u{1ebd}' => '\u{cf}',
        '\u{1eb9}' => '\u{d1}',
        '\u{ea}' => '\u{aa}',
        '\u{1ebf}' => '\u{d5}',
        '\u{1ec1}' => '\u{d2}',
        '\u{1ec3}' => '\u{d3}',
        '\u{1ec5}' => '\u{d4}',
        '\u{1ec7}' => '\u{d6}',
        '\u{ed}' => '\u{dd}',
        '\u{ec}' => '\u{d7}',
        '\u{1ec9}' => '\u{d8}',
        '\u{129}' => '\u{dc}',
        '\u{1ecb}' => '\u{de}',
        '\u{f3}' => '\u{e3}',
        '\u{f2}' => '\u{df}',
        '\u{1ecf}' => '\u{e1}',
        '\u{f5}' => '\u{e2}',
        '\u{1ecd}' => '\u{e4}',
        '\u{f4}' => '\u{ab}',
        '\u{1ed1}' => '\u{e8}',
        '\u{1ed3}' => '\u{e5}',
        '\u{1ed5}' => '\u{e6}',
        '\u{1ed7}' => '\u{e7}',
        '\u{1ed9}' => '\u{e9}',
        '\u{1a1}' => '\u{ac}',
        '\u{1edb}' => '\u{ed}',
        '\u{1edd}' => '\u{ea}',
        '\u{1edf}' => '\u{eb}',
        '\u{1ee1}' => '\u{ec}',
        '\u{1ee3}' => '\u{ee}',
        '\u{fa}' => '\u{f3}',
        '\u{f9}' => '\u{ef}',
        '\u{1ee7}' => '\u{f1}',
        '\u{169}' => '\u{f2}',
        '\u{1ee5}' => '\u{f4}',
        '\u{1b0}' => '\u{ad}',
        '\u{1ee9}' => '\u{f8}',
        '\u{1eeb}' => '\u{f5}',
        '\u{1eed}' => '\u{f6}',
        '\u{1eef}' => '\u{f7}',
        '\u{1ef1}' => '\u{f9}',
        '\u{fd}' => '\u{fd}',
        '\u{1ef3}' => '\u{fa}',
        '\u{1ef7}' => '\u{fb}',
        '\u{1ef9}' => '\u{fc}',
        '\u{1ef5}' => '\u{fe}',
        '\u{c1}' => '\u{83}',
        '\u{c0}' => '\u{80}',
        '\u{1ea2}' => '\u{81}',
        '\u{c3}' => '\u{82}',
        '\u{1ea0}' => '\u{84}',
        '\u{102}' => '\u{a1}',
        '\u{1eae}' => '\u{c0}',
        '\u{1eb0}' => '\u{af}',
        '\u{1eb2}' => '\u{ba}',
        '\u{1eb4}' => '\u{bf}',
        '\u{1eb6}' => '\u{85}',
        '\u{c2}' => '\u{a2}',
        '\u{1ea4}' => '\u{c4}',
        '\u{1ea6}' => '\u{c1}',
        '\u{1ea8}' => '\u{c2}',
        '\u{1eaa}' => '\u{c3}',
        '\u{1eac}' => '\u{86}',
        '\u{c9}' => '\u{8a}',
        '\u{c8}' => '\u{87}',
        '\u{1eba}' => '\u{88}',
        '\u{1ebc}' => '\u{89}',
        '\u{1eb8}' => '\u{8b}',
        '\u{ca}' => '\u{a3}',
        '\u{1ebe}' => '\u{da}',
        '\u{1ec0}' => '\u{c5}',
        '\u{1ec2}' => '\u{cd}',
        '\u{1ec4}' => '\u{d9}',
        '\u{1ec6}' => '\u{8c}',
        '\u{cd}' => '\u{90}',
        '\u{cc}' => '\u{8d}',
        '\u{1ec8}' => '\u{8e}',
        '\u{128}' => '\u{8f}',
        '\u{1eca}' => '\u{91}',
        '\u{d3}' => '\u{95}',
        '\u{d2}' => '\u{92}',
        '\u{1ece}' => '\u{93}',
        '\u{d5}' => '\u{94}',
        '\u{1ecc}' => '\u{96}',
        '\u{d4}' => '\u{a4}',
        '\u{1ed0}' => '\u{ff}',
        '\u{1ed2}' => '\u{db}',
        '\u{1ed4}' => '\u{e0}',
        '\u{1ed6}' => '\u{f0}',
        '\u{1ed8}' => '\u{97}',
        '\u{1a0}' => '\u{a5}',
        '\u{1eda}' => '\u{9b}',
        '\u{1edc}' => '\u{98}',
        '\u{1ede}' => '\u{99}',
        '\u{1ee0}' => '\u{9a}',
        '\u{1ee2}' => '\u{9c}',
        '\u{da}' => '\u{1}',
        '\u{d9}' => '\u{9d}',
        '\u{1ee6}' => '\u{9e}',
        '\u{168}' => '\u{9f}',
        '\u{1ee4}' => '\u{2}',
        '\u{1af}' => '\u{a6}',
        '\u{1ee8}' => '\u{11}',
        '\u{1eea}' => '\u{4}',
        '\u{1eec}' => '\u{5}',
        '\u{1eee}' => '\u{6}',
        '\u{1ef0}' => '\u{12}',
        '\u{dd}' => '\u{16}',
        '\u{1ef2}' => '\u{13}',
        '\u{1ef6}' => '\u{14}',
        '\u{1ef8}' => '\u{15}',
        '\u{1ef4}' => '\u{17}',
        '\u{111}' => '\u{ae}',
        '\u{110}' => '\u{a7}',
        other => other,
    }
}

fn vni_windows_str(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{e1}' => "aù",
        '\u{e0}' => "aø",
        '\u{1ea3}' => "aû",
        '\u{e3}' => "aõ",
        '\u{1ea1}' => "aï",
        '\u{103}' => "aê",
        '\u{1eaf}' => "aé",
        '\u{1eb1}' => "aè",
        '\u{1eb3}' => "aú",
        '\u{1eb5}' => "aü",
        '\u{1eb7}' => "aë",
        '\u{e2}' => "aâ",
        '\u{1ea5}' => "aá",
        '\u{1ea7}' => "aà",
        '\u{1ea9}' => "aå",
        '\u{1eab}' => "aã",
        '\u{1ead}' => "aä",
        '\u{e9}' => "eù",
        '\u{e8}' => "eø",
        '\u{1ebb}' => "eû",
        '\u{1ebd}' => "eõ",
        '\u{1eb9}' => "eï",
        '\u{ea}' => "eâ",
        '\u{1ebf}' => "eá",
        '\u{1ec1}' => "eà",
        '\u{1ec3}' => "eå",
        '\u{1ec5}' => "eã",
        '\u{1ec7}' => "eä",
        '\u{ed}' => "í",
        '\u{ec}' => "ì",
        '\u{1ec9}' => "æ",
        '\u{129}' => "ó",
        '\u{1ecb}' => "ò",
        '\u{f3}' => "où",
        '\u{f2}' => "oø",
        '\u{1ecf}' => "oû",
        '\u{f5}' => "oõ",
        '\u{1ecd}' => "oï",
        '\u{f4}' => "oâ",
        '\u{1ed1}' => "oá",
        '\u{1ed3}' => "oà",
        '\u{1ed5}' => "oå",
        '\u{1ed7}' => "oã",
        '\u{1ed9}' => "oä",
        '\u{1a1}' => "ô",
        '\u{1edb}' => "ôù",
        '\u{1edd}' => "ôø",
        '\u{1edf}' => "ôû",
        '\u{1ee1}' => "ôõ",
        '\u{1ee3}' => "ôï",
        '\u{fa}' => "uù",
        '\u{f9}' => "uø",
        '\u{1ee7}' => "uû",
        '\u{169}' => "uõ",
        '\u{1ee5}' => "uï",
        '\u{1b0}' => "ö",
        '\u{1ee9}' => "öù",
        '\u{1eeb}' => "öø",
        '\u{1eed}' => "öû",
        '\u{1eef}' => "öõ",
        '\u{1ef1}' => "öï",
        '\u{fd}' => "yù",
        '\u{1ef3}' => "yø",
        '\u{1ef7}' => "yû",
        '\u{1ef9}' => "yõ",
        '\u{1ef5}' => "î",
        '\u{c1}' => "AÙ",
        '\u{c0}' => "AØ",
        '\u{1ea2}' => "AÛ",
        '\u{c3}' => "AÕ",
        '\u{1ea0}' => "AÏ",
        '\u{102}' => "AÊ",
        '\u{1eae}' => "AÉ",
        '\u{1eb0}' => "AÈ",
        '\u{1eb2}' => "AÚ",
        '\u{1eb4}' => "AÜ",
        '\u{1eb6}' => "AË",
        '\u{c2}' => "AÂ",
        '\u{1ea4}' => "AÁ",
        '\u{1ea6}' => "AÀ",
        '\u{1ea8}' => "AÅ",
        '\u{1eaa}' => "AÃ",
        '\u{1eac}' => "AÄ",
        '\u{c9}' => "EÙ",
        '\u{c8}' => "EØ",
        '\u{1eba}' => "EÛ",
        '\u{1ebc}' => "EÕ",
        '\u{1eb8}' => "EÏ",
        '\u{ca}' => "EÂ",
        '\u{1ebe}' => "EÁ",
        '\u{1ec0}' => "EÀ",
        '\u{1ec2}' => "EÅ",
        '\u{1ec4}' => "EÃ",
        '\u{1ec6}' => "EÄ",
        '\u{cd}' => "Í",
        '\u{cc}' => "Ì",
        '\u{1ec8}' => "Æ",
        '\u{128}' => "Ó",
        '\u{1eca}' => "Ò",
        '\u{d3}' => "OÙ",
        '\u{d2}' => "OØ",
        '\u{1ece}' => "OÛ",
        '\u{d5}' => "OÕ",
        '\u{1ecc}' => "OÏ",
        '\u{d4}' => "OÂ",
        '\u{1ed0}' => "OÁ",
        '\u{1ed2}' => "OÀ",
        '\u{1ed4}' => "OÅ",
        '\u{1ed6}' => "OÃ",
        '\u{1ed8}' => "OÄ",
        '\u{1a0}' => "Ô",
        '\u{1eda}' => "ÔÙ",
        '\u{1edc}' => "ÔØ",
        '\u{1ede}' => "ÔÛ",
        '\u{1ee0}' => "ÔÕ",
        '\u{1ee2}' => "ÔÏ",
        '\u{da}' => "UÙ",
        '\u{d9}' => "UØ",
        '\u{1ee6}' => "UÛ",
        '\u{168}' => "UÕ",
        '\u{1ee4}' => "UÏ",
        '\u{1af}' => "Ö",
        '\u{1ee8}' => "ÖÙ",
        '\u{1eea}' => "ÖØ",
        '\u{1eec}' => "ÖÛ",
        '\u{1eee}' => "ÖÕ",
        '\u{1ef0}' => "ÖÏ",
        '\u{dd}' => "YÙ",
        '\u{1ef2}' => "YØ",
        '\u{1ef6}' => "YÛ",
        '\u{1ef8}' => "YÕ",
        '\u{1ef4}' => "Î",
        '\u{111}' => "ñ",
        '\u{110}' => "Ñ",
        _ => return None,
    })
}

fn combining_str(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{e1}' => "á",
        '\u{e0}' => "à",
        '\u{1ea3}' => "ả",
        '\u{e3}' => "ã",
        '\u{1ea1}' => "ạ",
        '\u{1eaf}' => "ắ",
        '\u{1eb1}' => "ằ",
        '\u{1eb3}' => "ẳ",
        '\u{1eb5}' => "ẵ",
        '\u{1eb7}' => "ặ",
        '\u{1ea5}' => "ấ",
        '\u{1ea7}' => "ầ",
        '\u{1ea9}' => "ẩ",
        '\u{1eab}' => "ẫ",
        '\u{1ead}' => "ậ",
        '\u{e9}' => "é",
        '\u{e8}' => "è",
        '\u{1ebb}' => "ẻ",
        '\u{1ebd}' => "ẽ",
        '\u{1eb9}' => "ẹ",
        '\u{1ebf}' => "ế",
        '\u{1ec1}' => "ề",
        '\u{1ec3}' => "ể",
        '\u{1ec5}' => "ễ",
        '\u{1ec7}' => "ệ",
        '\u{ed}' => "í",
        '\u{ec}' => "ì",
        '\u{1ec9}' => "ỉ",
        '\u{129}' => "ĩ",
        '\u{1ecb}' => "ị",
        '\u{f3}' => "ó",
        '\u{f2}' => "ò",
        '\u{1ecf}' => "ỏ",
        '\u{f5}' => "õ",
        '\u{1ecd}' => "ọ",
        '\u{1ed1}' => "ố",
        '\u{1ed3}' => "ồ",
        '\u{1ed5}' => "ổ",
        '\u{1ed7}' => "ỗ",
        '\u{1ed9}' => "ộ",
        '\u{1edb}' => "ớ",
        '\u{1edd}' => "ờ",
        '\u{1edf}' => "ở",
        '\u{1ee1}' => "ỡ",
        '\u{1ee3}' => "ợ",
        '\u{fa}' => "ú",
        '\u{f9}' => "ù",
        '\u{1ee7}' => "ủ",
        '\u{169}' => "ũ",
        '\u{1ee5}' => "ụ",
        '\u{1ee9}' => "ứ",
        '\u{1eeb}' => "ừ",
        '\u{1eed}' => "ử",
        '\u{1eef}' => "ữ",
        '\u{1ef1}' => "ự",
        '\u{fd}' => "ý",
        '\u{1ef3}' => "ỳ",
        '\u{1ef7}' => "ỷ",
        '\u{1ef9}' => "ỹ",
        '\u{1ef5}' => "ỵ",
        '\u{c1}' => "Á",
        '\u{c0}' => "À",
        '\u{1ea2}' => "Ả",
        '\u{c3}' => "Ã",
        '\u{1ea0}' => "Ạ",
        '\u{1eae}' => "Ắ",
        '\u{1eb0}' => "Ằ",
        '\u{1eb2}' => "Ẳ",
        '\u{1eb4}' => "Ẵ",
        '\u{1eb6}' => "Ặ",
        '\u{1ea4}' => "Ấ",
        '\u{1ea6}' => "Ầ",
        '\u{1ea8}' => "Ẩ",
        '\u{1eaa}' => "Ẫ",
        '\u{1eac}' => "Ậ",
        '\u{c9}' => "É",
        '\u{c8}' => "È",
        '\u{1eba}' => "Ẻ",
        '\u{1ebc}' => "Ẽ",
        '\u{1eb8}' => "Ẹ",
        '\u{1ebe}' => "Ế",
        '\u{1ec0}' => "Ề",
        '\u{1ec2}' => "Ể",
        '\u{1ec4}' => "Ễ",
        '\u{1ec6}' => "Ệ",
        '\u{cd}' => "Í",
        '\u{cc}' => "Ì",
        '\u{1ec8}' => "Ỉ",
        '\u{128}' => "Ĩ",
        '\u{1eca}' => "Ị",
        '\u{d3}' => "Ó",
        '\u{d2}' => "Ò",
        '\u{1ece}' => "Ỏ",
        '\u{d5}' => "Õ",
        '\u{1ecc}' => "Ọ",
        '\u{1ed0}' => "Ố",
        '\u{1ed2}' => "Ồ",
        '\u{1ed4}' => "Ổ",
        '\u{1ed6}' => "Ỗ",
        '\u{1ed8}' => "Ộ",
        '\u{1eda}' => "Ớ",
        '\u{1edc}' => "Ờ",
        '\u{1ede}' => "Ở",
        '\u{1ee0}' => "Ỡ",
        '\u{1ee2}' => "Ợ",
        '\u{da}' => "Ú",
        '\u{d9}' => "Ù",
        '\u{1ee6}' => "Ủ",
        '\u{168}' => "Ũ",
        '\u{1ee4}' => "Ụ",
        '\u{1ee8}' => "Ứ",
        '\u{1eea}' => "Ừ",
        '\u{1eec}' => "Ử",
        '\u{1eee}' => "Ữ",
        '\u{1ef0}' => "Ự",
        '\u{dd}' => "Ý",
        '\u{1ef2}' => "Ỳ",
        '\u{1ef6}' => "Ỷ",
        '\u{1ef8}' => "Ỹ",
        '\u{1ef4}' => "Ỵ",
        _ => return None,
    })
}

/// Pure shell-edge conversion from engine NFC text to an output code
/// table (spec.md section 3.7). Characters outside the Vietnamese
/// set pass through unchanged. TCVN3 bytes are returned as the same
/// code units 1.x produces (Latin-1 range); the host font interprets
/// them. VNI Windows emits base letter plus diacritic code unit(s).
/// Unicode combining keeps the modified vowel precomposed and emits
/// the tone as a combining mark, as pinned by the corpus rows.
pub fn convert_code_table(text: &str, table: CodeTable) -> String {
    match table {
        CodeTable::Unicode => text.to_string(),
        CodeTable::Tcvn3 => text.chars().map(tcvn3_char).collect(),
        CodeTable::VniWindows => {
            let mut out = String::with_capacity(text.len());
            for c in text.chars() {
                match vni_windows_str(c) {
                    Some(s) => out.push_str(s),
                    None => out.push(c),
                }
            }
            out
        }
        CodeTable::UnicodeCombining => {
            let mut out = String::with_capacity(text.len());
            for c in text.chars() {
                match combining_str(c) {
                    Some(s) => out.push_str(s),
                    None => out.push(c),
                }
            }
            out
        }
    }
}

/// Per-keystroke context handed in by the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    pub method: Method,
    pub mode: Mode,
    pub surface: Surface,
    pub free_mark: bool,
    pub smart_typing: bool,
    pub modern_marks: bool,
    pub password: bool,
    /// Output code table applied at the shell edge (spec.md 3.7).
    pub code_table: CodeTable,
    /// Macro expansion in E mode (spec.md section 3.4, default OFF).
    pub shortcuts_in_english: bool,
    /// Bundled dictionaries at the word break (spec.md section 4). Both
    /// shells set it.
    pub dictionary: bool,
    /// The next word may correct a guess about the word before it (spec.md
    /// 4.2). Setting "Correct the word before".
    pub correct_previous: bool,
    /// Esc puts the typed keys back (spec.md 2.4).
    pub esc_restore: bool,
    /// Abbreviated consonants (spec.md 3.4.1): doubled ones, one key for a
    /// first consonant, one key for a last one.
    pub quick_typing: bool,
    pub first_consonants: bool,
    pub last_consonants: bool,
    /// A capital at the start of a sentence (spec.md 3.4.2).
    pub sentence_caps: bool,
    /// `Ko` and `KO` expand like `ko`, with the same capitals.
    pub match_shortcut_case: bool,
}

impl Default for Context {
    fn default() -> Self {
        Context {
            method: Method::Telex,
            mode: Mode::V,
            surface: Surface::Tsf,
            free_mark: false,
            smart_typing: true,
            modern_marks: false,
            password: false,
            code_table: CodeTable::Unicode,
            shortcuts_in_english: false,
            dictionary: false,
            correct_previous: true,
            esc_restore: true,
            quick_typing: false,
            first_consonants: false,
            last_consonants: false,
            sentence_caps: false,
            match_shortcut_case: false,
        }
    }
}

/// One key event from the shell (spec.md section 1 `KeyEvent`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Back,
    Esc,
    Enter,
    Tab,
    Left,
    Right,
    CapsLock,
}

/// What the shell must do to the visible text before the cursor:
/// delete `replace` visible chars, then insert `insert`.
/// `commit` means the word is finished and the shell may finalize
/// its composition range.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub replace: usize,
    pub insert: String,
    pub commit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tone {
    Acute, // s
    Grave, // f
    Hook,  // r
    Tilde, // x
    Dot,   // j
}

fn tone_of(c: char) -> Option<Tone> {
    match c {
        's' => Some(Tone::Acute),
        'f' => Some(Tone::Grave),
        'r' => Some(Tone::Hook),
        'x' => Some(Tone::Tilde),
        'j' => Some(Tone::Dot),
        _ => None,
    }
}

fn tone_key(t: Tone) -> char {
    match t {
        Tone::Acute => 's',
        Tone::Grave => 'f',
        Tone::Hook => 'r',
        Tone::Tilde => 'x',
        Tone::Dot => 'j',
    }
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

/// Modifier applied to a vowel base: circumflex (aa/ee/oo),
/// breve (aw), horn (ow/uw, initial w).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mod {
    None,
    Circumflex,
    Breve,
    Horn,
}

#[derive(Clone, Copy, Debug)]
struct Vowel {
    base: char, // a e i o u y (w-initial is stored as base 'u', Horn)
    modifier: Mod,
    upper: bool,
}

#[derive(Clone, Copy, Debug)]
enum Unit {
    /// Literal letter (onset, coda, or cancelled/literal tail).
    Lit(char, bool),
    /// d-stroke from a `dd` pair; bool is uppercase.
    DStroke(bool),
    Vowel(Vowel),
}

/// Render one vowel with an optional tone as a precomposed char.
fn render_vowel(v: Vowel, tone: Option<Tone>) -> char {
    // Rows: acute, grave, hook, tilde, dot (spec.md section 2.2).
    let row: [char; 5] = match (v.base, v.modifier) {
        ('a', Mod::None) => ['á', 'à', 'ả', 'ã', 'ạ'],
        ('a', Mod::Breve) => ['ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'],
        ('a', Mod::Circumflex) => ['ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'],
        ('e', Mod::None) => ['é', 'è', 'ẻ', 'ẽ', 'ẹ'],
        ('e', Mod::Circumflex) => ['ế', 'ề', 'ể', 'ễ', 'ệ'],
        ('i', Mod::None) => ['í', 'ì', 'ỉ', 'ĩ', 'ị'],
        ('o', Mod::None) => ['ó', 'ò', 'ỏ', 'õ', 'ọ'],
        ('o', Mod::Circumflex) => ['ố', 'ồ', 'ổ', 'ỗ', 'ộ'],
        ('o', Mod::Horn) => ['ớ', 'ờ', 'ở', 'ỡ', 'ợ'],
        ('u', Mod::None) => ['ú', 'ù', 'ủ', 'ũ', 'ụ'],
        ('u', Mod::Horn) => ['ứ', 'ừ', 'ử', 'ữ', 'ự'],
        ('y', Mod::None) => ['ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'],
        _ => return apply_case(v.base, v.upper),
    };
    let plain = match (v.base, v.modifier) {
        ('a', Mod::Breve) => 'ă',
        ('a', Mod::Circumflex) => 'â',
        ('e', Mod::Circumflex) => 'ê',
        ('o', Mod::Circumflex) => 'ô',
        ('o', Mod::Horn) => 'ơ',
        ('u', Mod::Horn) => 'ư',
        (b, _) => b,
    };
    let ch = match tone {
        None => plain,
        Some(Tone::Acute) => row[0],
        Some(Tone::Grave) => row[1],
        Some(Tone::Hook) => row[2],
        Some(Tone::Tilde) => row[3],
        Some(Tone::Dot) => row[4],
    };
    apply_case(ch, v.upper)
}

fn apply_case(ch: char, upper: bool) -> char {
    if upper {
        ch.to_uppercase().next().unwrap_or(ch)
    } else {
        ch
    }
}

/// Compose one Telex word (letters only, no boundary/digits) from its
/// raw keys. Implements spec.md sections 2.1-2.2:
///
/// - `aa ee oo -> â ê ô`, `aw ow uw -> ă ơ ư`, `dd -> đ`, modifier
///   across a following vowel (`muwu -> mưu`), `uow -> ươ`.
/// - Repeated modifier cancels to literal (`meee -> mee`,
///   `maww -> maw`, `dddi -> ddi`, `ddddi -> dđi`).
/// - Tones `s f r x j`; same tone twice cancels (`mass -> mas`);
///   unlike-tone chains stay literal (`masf`); `z` after a toned
///   vowel removes the tone and is consumed (`masz -> ma`), literal
///   elsewhere (`meez -> mêz`, `maz`).
/// - Free-mark OFF: the tone comes only after the complete syllable
///   (`macs -> mác`; [`tone_before_final`] reorders the exceptions), and
///   tone-first ordering does not compose (`mese` stays literal).
/// - A toned syllable with an invalid coda restores raw keys
///   (`masb`), except the observed `mask -> mák` quirk (section 2.5).
pub fn compose_telex_word(raw: &[char]) -> String {
    compose_telex_word_smart(raw, true, Marks::default())
}

/// Placement and ordering switches for one composition (spec.md
/// sections 3.2-3.3). Both default OFF.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Marks {
    /// "Dat dau tu do": tone before the final and unlike-tone
    /// replacement (spec.md 3.3, gate C-FREEMARK).
    free_mark: bool,
    /// New-style placement on open oa/oe/uy (`hoà`, `thuý`). Hidden
    /// setting: behavior not observed yet (C-MODERN).
    modern: bool,
}

impl Marks {
    fn of(ctx: &Context) -> Marks {
        Marks {
            free_mark: ctx.free_mark,
            modern: ctx.modern_marks,
        }
    }
}

fn onset_before_first_vowel(lower: &[char]) -> &[char] {
    let end = lower
        .iter()
        .position(|&c| is_vowel(c) || c == 'w')
        .unwrap_or(lower.len());
    &lower[..end]
}

// `f` is not a Vietnamese onset: `fas` stays literal (1.3.9 behavior,
// spec.md 2.5/4.3). It replaces the
// 1.3.8 record `fas -> fá` (`telex-valid-initial-f`).
fn valid_telex_onset(onset: &[char]) -> bool {
    matches!(
        onset,
        [] | ['b'
            | 'c'
            | 'd'
            | 'g'
            | 'h'
            | 'k'
            | 'l'
            | 'm'
            | 'n'
            | 'p'
            | 'q'
            | 'r'
            | 's'
            | 't'
            | 'v'
            | 'x',]
            | ['c', 'h']
            | ['g', 'h']
            | ['k', 'h']
            | ['n', 'g']
            | ['n', 'h']
            | ['p', 'h']
            | ['t', 'h']
            | ['t', 'r']
            | ['d', 'd']
            | ['n', 'g', 'h']
    )
}

fn has_tone_key_after_vowel(lower: &[char]) -> bool {
    let mut seen_vowel = false;
    for &c in lower {
        if is_vowel(c) || c == 'w' {
            seen_vowel = true;
        } else if seen_vowel && tone_of(c).is_some() {
            return true;
        }
    }
    false
}

fn compose_telex_word_smart(raw: &[char], smart_typing: bool, marks: Marks) -> String {
    let lower: Vec<char> = raw.iter().map(|c| c.to_ascii_lowercase()).collect();
    let upper: Vec<bool> = raw.iter().map(|c| c.is_ascii_uppercase()).collect();

    // A leading z blocks composition (observed `zas` literal, 2.5).
    if lower.first() == Some(&'z') {
        return raw.iter().collect();
    }
    if smart_typing
        && has_tone_key_after_vowel(&lower)
        && !valid_telex_onset(onset_before_first_vowel(&lower))
    {
        return raw.iter().collect();
    }

    let mut units: Vec<Unit> = Vec::new();
    let mut tone: Option<Tone> = None;
    let mut tone_at: Option<usize> = None; // raw index of the tone key
    let mut literal_tail = false;
    let mut seen_vowel = false;
    let mut coda: Vec<char> = Vec::new();
    let mut tone_cancel_at: Option<usize> = None;

    // The vowel that a `w` without a letter before it stands for.
    let mut w_vowel: Option<usize> = None;

    let last_vowel_idx = |units: &[Unit]| units.iter().rposition(|u| matches!(u, Unit::Vowel(_)));

    // A web address or a name (`wwe`), not the vowel ư.
    if lower.len() > 2 && lower.starts_with(&['w', 'w']) {
        return raw.iter().collect();
    }

    for (i, &c) in lower.iter().enumerate() {
        let up = upper[i];
        if literal_tail {
            units.push(Unit::Lit(c, up));
            continue;
        }

        // Any letter after a tone key: strict mode restores the tone
        // key literally (tone-before-final / tone-first / unlike
        // tone), except a repeated tone key (cancel, one literal)
        // and the observed `mask -> mák` coda.
        if let Some(t) = tone {
            if tone_of(c) == Some(t) {
                // Same tone twice: remove tone, one literal letter.
                tone = None;
                tone_at = None;
                tone_cancel_at = Some(i);
                units.push(Unit::Lit(c, up));
                literal_tail = true;
                continue;
            }
            if c == 'z' {
                // z after a toned vowel removes the tone and is
                // consumed (masz -> ma, spec.md section 2.2).
                tone = None;
                tone_at = None;
                literal_tail = true;
                continue;
            }
            // Free-mark ON (spec.md 3.3): the tone stays pending while
            // the syllable continues. A final or a further vowel is
            // processed by the ordinary letter handling below
            // (`masc -> mác`, `reset -> rết`) and an unlike tone key
            // replaces the tone there (`masf -> mà`, `hojcs -> hóc`).
            if !marks.free_mark {
                if c == 'k' && coda.is_empty() {
                    coda.push(c);
                    units.push(Unit::Lit(c, up));
                    continue;
                }
                // Restore: tone key becomes literal, then this letter.
                let tk = tone_key(t);
                let tk_upper = tone_at.map(|p| upper[p]).unwrap_or(false);
                tone = None;
                tone_at = None;
                units.push(Unit::Lit(tk, tk_upper));
                units.push(Unit::Lit(c, up));
                literal_tail = true;
                continue;
            }
        }

        // `z` with no tone to remove is literal.
        if c == 'z' && seen_vowel && coda.is_empty() {
            // No tone to remove: literal (maz, meez, mawz, ddiz).
            units.push(Unit::Lit(c, up));
            literal_tail = true;
            continue;
        }

        // Tone keys act only after a vowel (onset s/f/r/x/j literal).
        if seen_vowel {
            if let Some(t) = tone_of(c) {
                // Tone after an invalid coda restores the raw word.
                if !coda.is_empty() && !valid_coda(&coda) {
                    return raw.iter().collect();
                }
                tone = Some(t);
                tone_at = Some(i);
                continue;
            }
        }

        // d-stroke: pair up leading d's before any vowel.
        if c == 'd' && !seen_vowel && coda.is_empty() {
            match units.last() {
                Some(Unit::Lit('d', first_up)) if units.len() == 1 => {
                    let first_up = *first_up;
                    units[0] = Unit::DStroke(first_up);
                    continue;
                }
                Some(Unit::DStroke(first_up)) if units.len() == 1 => {
                    // Third d cancels the stroke: literal dd.
                    let first_up = *first_up;
                    units[0] = Unit::Lit('d', first_up);
                    units.push(Unit::Lit('d', up));
                    // Not literal_tail: a fourth d pairs again
                    // (ddddi -> dđi).
                    continue;
                }
                Some(Unit::Lit('d', _)) if units.len() == 2 => {
                    // Fourth d after a cancelled pair: d + đ.
                    units[1] = Unit::DStroke(upper[1]);
                    continue;
                }
                _ => {
                    units.push(Unit::Lit(c, up));
                    continue;
                }
            }
        }

        // `w` modifier: breve/horn on a/o/u, cancel on repeat,
        // initial w is the vowel ư (observed `was -> ứa`, 2.5).
        if c == 'w' && coda.is_empty() {
            if !seen_vowel && matches!(units.last(), Some(Unit::Lit('q', _))) {
                // No syllable starts with `qư`: `qwen` is a name.
                return raw.iter().collect();
            }
            if !seen_vowel {
                w_vowel = Some(units.len());
                units.push(Unit::Vowel(Vowel {
                    base: 'u',
                    modifier: Mod::Horn,
                    upper: up,
                }));
                seen_vowel = true;
                continue;
            }
            if let Some(vi) = last_vowel_idx(&units) {
                if w_vowel == Some(vi) {
                    // `ww` is the way to a plain `w`.
                    units[vi] = Unit::Lit('w', upper[i - 1]);
                    literal_tail = true;
                    continue;
                }
                if circumflex_before_u(&mut units, vi) {
                    continue;
                }
                if let Unit::Vowel(v) = units[vi] {
                    match (v.base, v.modifier) {
                        ('a', Mod::None) => {
                            units[vi] = Unit::Vowel(Vowel {
                                modifier: Mod::Breve,
                                ..v
                            });
                            continue;
                        }
                        ('o', Mod::None) | ('u', Mod::None) => {
                            units[vi] = Unit::Vowel(Vowel {
                                modifier: Mod::Horn,
                                ..v
                            });
                            // uow -> ươ: a preceding plain u takes
                            // the horn too (đường from dduowngf).
                            if v.base == 'o' {
                                if let Some(prev) = units[..vi]
                                    .iter()
                                    .rposition(|u| matches!(u, Unit::Vowel(_)))
                                {
                                    if let Unit::Vowel(pv) = units[prev] {
                                        if pv.base == 'u'
                                            && pv.modifier == Mod::None
                                            && !after_q(&units, prev)
                                        {
                                            units[prev] = Unit::Vowel(Vowel {
                                                modifier: Mod::Horn,
                                                ..pv
                                            });
                                        }
                                    }
                                }
                            }
                            continue;
                        }
                        (_, Mod::Breve) | (_, Mod::Horn) => {
                            // Repeated w cancels to literal.
                            units[vi] = Unit::Vowel(Vowel {
                                modifier: Mod::None,
                                ..v
                            });
                            units.push(Unit::Lit('w', up));
                            literal_tail = true;
                            continue;
                        }
                        _ => {}
                    }
                }
            }
            units.push(Unit::Lit(c, up));
            continue;
        }

        if is_vowel(c) {
            // Circumflex doubling aa/ee/oo, cancel on third.
            if coda.is_empty() {
                if let Some(vi) = last_vowel_idx(&units) {
                    // Only when the vowel is the immediately
                    // preceding unit (no consonant between).
                    if vi == units.len() - 1 {
                        if let Unit::Vowel(v) = units[vi] {
                            if v.base == c && matches!(c, 'a' | 'e' | 'o') {
                                if v.modifier == Mod::None {
                                    units[vi] = Unit::Vowel(Vowel {
                                        modifier: Mod::Circumflex,
                                        ..v
                                    });
                                    continue;
                                }
                                if v.modifier == Mod::Circumflex {
                                    units[vi] = Unit::Vowel(Vowel {
                                        modifier: Mod::None,
                                        ..v
                                    });
                                    units.push(Unit::Lit(c, up));
                                    literal_tail = true;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
            if !coda.is_empty() {
                // Vowel after coda: not one syllable; stay literal
                // from here (the word break restores).
                units.push(Unit::Lit(c, up));
                literal_tail = true;
                continue;
            }
            units.push(Unit::Vowel(Vowel {
                base: c,
                modifier: Mod::None,
                upper: up,
            }));
            seen_vowel = true;
            continue;
        }

        // Plain consonant: onset before the vowel, coda after it.
        if seen_vowel {
            coda.push(c);
        }
        units.push(Unit::Lit(c, up));
    }

    let _ = tone_at;

    // A repeated-tone cancellation is the explicit `mass -> mas`
    // escape only while the word can still be one Vietnamese syllable.
    // When another vowel follows the cancelled consonant (`office`,
    // `passes`, `essay`), the keys are an English word and restore raw
    // under smart typing (spec.md section 2.5).
    if smart_typing {
        if let Some(cancel_at) = tone_cancel_at {
            if lower.iter().skip(cancel_at + 1).any(|&c| is_vowel(c)) {
                return raw.iter().collect();
            }
        }
    }

    // Final validity: a toned syllable needs a valid coda.
    if tone.is_some() && !coda.is_empty() && !valid_coda(&coda) {
        return raw.iter().collect();
    }

    render_units(&units, tone, &coda, marks.modern)
}

/// Does the word have `ươ`, with or without a tone?
fn has_horned_pair(word: &str) -> bool {
    word.split_once('ư')
        .and_then(|(_, rest)| rest.chars().next())
        .is_some_and(|c| "ơớờởỡợ".contains(c))
}

/// The `u` of `qu` belongs to the consonant and takes no horn: `quơ`.
fn after_q(units: &[Unit], at: usize) -> bool {
    at > 0 && matches!(units[at - 1], Unit::Lit('q', _))
}

/// `aư` and `eư` are no Vietnamese vowels, so a `w` after `au` or `eu` can
/// only mean `âu` or `êu`: `cauw` is `câu`. One more `w` changes nothing.
fn circumflex_before_u(units: &mut [Unit], at: usize) -> bool {
    let Some((Unit::Vowel(before), Unit::Vowel(u))) =
        at.checked_sub(1).map(|before| (units[before], units[at]))
    else {
        return false;
    };
    if u.base != 'u' || u.modifier != Mod::None || !matches!(before.base, 'a' | 'e') {
        return false;
    }
    units[at - 1] = Unit::Vowel(Vowel {
        modifier: Mod::Circumflex,
        ..before
    });
    true
}

fn valid_coda(coda: &[char]) -> bool {
    matches!(
        coda,
        ['c'] | ['c', 'h'] | ['m'] | ['n'] | ['n', 'g'] | ['n', 'h'] | ['p'] | ['t'] | ['k']
    )
}

fn render_units(units: &[Unit], tone: Option<Tone>, coda: &[char], modern: bool) -> String {
    let vowel_positions: Vec<usize> = units
        .iter()
        .enumerate()
        .filter(|(_, u)| matches!(u, Unit::Vowel(_)))
        .map(|(i, _)| i)
        .collect();
    let target = tone.and_then(|_| {
        if vowel_positions.is_empty() {
            return None;
        }
        let vowels: Vec<Vowel> = vowel_positions
            .iter()
            .map(|&i| match units[i] {
                Unit::Vowel(v) => v,
                _ => unreachable!(),
            })
            .collect();
        // A modified vowel carries the tone (tiếng, đường: last
        // modified vowel wins).
        if let Some(k) = vowels.iter().rposition(|v| v.modifier != Mod::None) {
            return Some(vowel_positions[k]);
        }
        // qu/gi glide: the u/i after q/g is not the tone carrier
        // when another vowel follows (quán, quáy).
        let mut start = 0;
        if vowels.len() > 1 {
            let onset: Vec<char> = units[..vowel_positions[0]]
                .iter()
                .filter_map(|u| match u {
                    Unit::Lit(c, _) => Some(*c),
                    _ => None,
                })
                .collect();
            if (onset.last() == Some(&'q') && vowels[0].base == 'u')
                || (onset.last() == Some(&'g') && vowels[0].base == 'i')
            {
                start = 1;
            }
        }
        let cand = &vowel_positions[start..];
        let cand_vowels = &vowels[start..];
        // Open diphthong (mái, hóa, tíe) and the pinned ie + coda
        // exception (tíen) take the first vowel; a closed diphthong
        // (hoàn, duán, duóng) and a triphthong (tiéu, hoái, aéu)
        // take the second/middle vowel.
        // Modern marks (hidden, UNOBSERVED until C-MODERN) move the
        // tone of an open oa/oe/uy to the second vowel (hoà, hoè, thuý).
        let modern_open = modern
            && cand.len() == 2
            && coda.is_empty()
            && matches!(
                (cand_vowels[0].base, cand_vowels[1].base),
                ('o', 'a') | ('o', 'e') | ('u', 'y')
            )
            && cand_vowels.iter().all(|v| v.modifier == Mod::None);
        let pick = if modern_open {
            1
        } else if cand.len() == 1
            || (cand.len() == 2
                && (coda.is_empty() || (cand_vowels[0].base == 'i' && cand_vowels[1].base == 'e')))
        {
            0
        } else {
            1
        };
        Some(cand[pick])
    });

    let mut out = String::new();
    for (i, u) in units.iter().enumerate() {
        match *u {
            Unit::Lit(c, up) => out.push(apply_case(c, up)),
            Unit::DStroke(up) => out.push(apply_case('đ', up)),
            Unit::Vowel(v) => {
                let t = if Some(i) == target { tone } else { None };
                out.push(render_vowel(v, t));
            }
        }
    }
    out
}

/// Letter-by-letter Vietnamese syllable shape of a composed, untoned
/// word: `(has onset, nucleus, coda)`, or `None` when it is not one
/// Vietnamese syllable. The glide of `qu`/`gi` belongs to the onset.
fn syllable_shape(word: &str) -> Option<(bool, String, Vec<char>)> {
    let vowel = |c: &char| "aăâeêioôơuưy".contains(*c);
    let letters: Vec<char> = word.chars().collect();
    let start = letters.iter().position(vowel)?;
    let end = letters.iter().rposition(vowel)? + 1;
    let onset = &letters[..start];
    if onset != ['đ'] && !valid_telex_onset(onset) {
        return None;
    }
    let mut nucleus = &letters[start..end];
    if nucleus.len() > 1 && matches!((onset, nucleus[0]), (['q'], 'u') | (['g'], 'i')) {
        nucleus = &nucleus[1..];
    }
    let coda = &letters[end..];
    if !coda.is_empty() && !valid_coda(coda) {
        return None;
    }
    Some((!onset.is_empty(), nucleus.iter().collect(), coda.to_vec()))
}

/// Tone typed before the end of the syllable with free-mark OFF
/// (spec.md 2.2): `vieejt -> việt`.
///
/// Without the dictionary, only keys that cannot be an ordinary
/// English word are read as Vietnamese:
/// - a syllable already marked by a Vietnamese letter (`ê ô â ă ơ ư đ`)
///   takes the tone as soon as the next letter arrives;
/// - an unmarked syllable (`sasnh`) waits for the word break and stays
///   as typed when it ends in an English cluster (`fast`, `form`).
///
/// With the dictionary, every real syllable is read as one at the word
/// break, and [`Engine::settle_word`] weighs it against English.
///
/// Returns the keys in tone-last order, or `None` to keep the word.
fn tone_before_final(raw: &[char], ctx: &Context, at_break: bool) -> Option<Vec<char>> {
    let lower: Vec<char> = raw.iter().map(|c| c.to_ascii_lowercase()).collect();
    // `w` first is a shorthand vowel (`was`), not a marked syllable.
    if ctx.free_mark || lower.first() == Some(&'w') {
        return None;
    }
    let first_vowel = lower.iter().position(|&c| is_vowel(c))?;
    let mut tones = (first_vowel..lower.len()).filter(|&i| tone_of(lower[i]).is_some());
    let at = tones.next()?;
    if tones.next().is_some() || at + 1 == lower.len() {
        return None;
    }
    let tone = lower[at];
    let tail = &lower[at + 1..];

    // The tail may only add letters: `these` is not `thế`.
    let compose = |keys: &[char]| compose_telex_word_smart(keys, true, Marks::default());
    let head = compose(&lower[..at]);
    let mut keys = lower.clone();
    keys.remove(at);
    let word = compose(&keys);
    if !word.starts_with(&head) {
        return None;
    }
    let (has_onset, nucleus, coda) = syllable_shape(&word)?;
    let tone_last = || {
        let mut keys = raw.to_vec();
        let key = keys.remove(at);
        keys.push(key);
        Some(keys)
    };
    if ctx.dictionary && at_break {
        let mut keys = lower.clone();
        keys.remove(at);
        keys.push(tone);
        // Not a syllable (`also`): leave the keys in their order.
        return tone_last().filter(|_| dict::is_vietnamese(&compose(&keys)));
    }

    // The mark must be there before the tone: `puree` is not `puể`.
    let marked = head.contains(|c: char| "ăâđêôơư".contains(c))
        && (matches!(
            nucleus.as_str(),
            "â" | "ă"
                | "ê"
                | "ô"
                | "ơ"
                | "ư"
                | "iê"
                | "yê"
                | "uyê"
                | "uô"
                | "ươ"
                | "uâ"
                | "uê"
                | "oă"
        ) || (coda.is_empty()
            && matches!(
                nucleus.as_str(),
                "âu" | "ây"
                    | "êu"
                    | "iêu"
                    | "yêu"
                    | "ôi"
                    | "ơi"
                    | "ưi"
                    | "ưa"
                    | "ưu"
                    | "uôi"
                    | "uây"
                    | "ươi"
                    | "ươu"
            )));
    let plain = matches!(
        nucleus.as_str(),
        "a" | "e" | "i" | "o" | "u" | "y" | "oa" | "oe" | "uy"
    ) && !coda.is_empty()
        && !tail.iter().any(|&c| is_vowel(c) || c == 'w');
    if !marked && !plain {
        return None;
    }
    // A stop final only carries sắc or nặng.
    let stop = matches!(coda.as_slice(), ['c'] | ['c', 'h'] | ['p'] | ['t']);
    if stop && !matches!(tone, 's' | 'j') {
        return None;
    }
    if plain && !word.starts_with('đ') {
        let english = matches!(
            (tone, tail),
            ('s', ['c'] | ['p'] | ['t']) | ('r', ['m'] | ['n'])
        );
        if !at_break || !has_onset || english {
            return None;
        }
    }
    tone_last()
}

/// A mark key typed after the letters it belongs to (spec.md 2.1): `haua`,
/// `nguoiw` and `dungd` are `hâu`, `ngươi` and `đung`.
///
/// Returns the keys with each mark key where the letter rules expect it, or
/// `None` to keep them. Only the dictionary can tell such a word from a
/// foreign one (`data`), so nothing happens without it, nor while the keys as
/// they are already give a syllable.
fn late_marks(raw: &[char], ctx: &Context) -> Option<Vec<char>> {
    // `nghieengs` has 9 keys; one tone and two marks may be late.
    if !ctx.dictionary || raw.len() < 3 || raw.len() > 10 {
        return None;
    }
    let lower: Vec<char> = raw.iter().map(|c| c.to_ascii_lowercase()).collect();
    let vowel = lower.iter().position(|&c| is_vowel(c))?;
    let could_be_late = |i: usize| match lower[i] {
        'd' => lower[0] == 'd' && vowel == 1,
        'w' => i > vowel + 1,
        c => matches!(c, 'a' | 'e' | 'o') && lower[vowel..i - 1].contains(&c),
    };
    if !(vowel + 1..lower.len()).any(could_be_late) || reads_as_syllable(&lower, ctx) {
        return None;
    }
    // Moving keys never changes how many there are, and no syllable takes more
    // than these (`xooong` is `xoong`). A key that is held down stops here.
    let too_many = [('a', 2), ('e', 2), ('o', 3), ('d', 2), ('w', 3)]
        .iter()
        .any(|&(key, most)| lower.iter().filter(|&&c| c == key).count() > most);
    if too_many {
        return None;
    }
    let mut keys = raw.to_vec();
    let mut tries = MOST_TRIES;
    move_marks(&mut keys, vowel, 2, &mut tries, ctx).then_some(keys)
}

/// More than any syllable needs, wherever its mark keys are typed.
const MOST_TRIES: u32 = 60;

/// Moves up to `most` late mark keys to a place where the word is a syllable.
///
/// Each try reads the whole word, so a jumble of vowels must not go through
/// them all while the next key waits. `tries` counts down over both levels.
fn move_marks(
    keys: &mut Vec<char>,
    vowel: usize,
    most: usize,
    tries: &mut u32,
    ctx: &Context,
) -> bool {
    // One key first: two are only moved when one is not enough.
    for depth in 1..=most {
        for from in (vowel + 1..keys.len()).rev() {
            let mark = keys[from].to_ascii_lowercase();
            if !matches!(mark, 'a' | 'e' | 'o' | 'w' | 'd') {
                continue;
            }
            for to in 1..from {
                let before = keys[to - 1].to_ascii_lowercase();
                let fits = match mark {
                    'd' => to == 1 && before == 'd',
                    'w' => to > vowel && matches!(before, 'a' | 'o' | 'u'),
                    _ => to > vowel && before == mark,
                };
                // Between two of the same key it is the word just tried.
                let tried = to > vowel + 1 && keys[to - 1] == keys[from] && {
                    keys[to - 2].eq_ignore_ascii_case(&mark)
                };
                if !fits || tried {
                    continue;
                }
                if *tries == 0 {
                    return false;
                }
                let key = keys.remove(from);
                keys.insert(to, key);
                let vowel = vowel + usize::from(mark == 'd');
                let found = if depth == 1 {
                    *tries -= 1;
                    reads_as_syllable(keys, ctx)
                } else {
                    move_marks(keys, vowel, depth - 1, tries, ctx)
                };
                if found {
                    return true;
                }
                let key = keys.remove(to);
                keys.insert(from, key);
            }
        }
    }
    false
}

/// The same late mark key once more takes it back (`hauaa` types `haua`), as
/// it does right after its letter.
fn undoes_late_mark(core: &[char], ctx: &Context) -> bool {
    let [before @ .., last] = core else {
        return false;
    };
    before.last().is_some_and(|key| {
        matches!(key.to_ascii_lowercase(), 'a' | 'e' | 'o' | 'w' | 'd')
            && key.eq_ignore_ascii_case(last)
    }) && late_marks(before, ctx).is_some()
}

/// Do these keys give a Vietnamese syllable, wherever the tone was typed?
fn reads_as_syllable(keys: &[char], ctx: &Context) -> bool {
    let lower: Vec<char> = keys.iter().map(|c| c.to_ascii_lowercase()).collect();
    let tone_last = tone_before_final(&lower, ctx, true);
    let word =
        compose_telex_word_smart(tone_last.as_deref().unwrap_or(&lower), true, Marks::of(ctx));
    dict::is_vietnamese(&word)
}

/// One tone key after another corrects it: `toansf`, `toasnf` and `toasfn`
/// are `toàn`.
///
/// Returns the keys with the last tone alone. Only the dictionary can tell it
/// from a foreign word (`cars`), so nothing happens without it. With free mark
/// placement on, the letter rules do this themselves.
fn last_tone(raw: &[char], ctx: &Context) -> Option<Vec<char>> {
    if !ctx.dictionary || ctx.free_mark {
        return None;
    }
    let lower: Vec<char> = raw.iter().map(|c| c.to_ascii_lowercase()).collect();
    let vowel = lower.iter().position(|&c| is_vowel(c) || c == 'w')?;
    let is_tone = |at: &usize| tone_of(lower[*at]).is_some();
    if (vowel + 1..lower.len()).filter(is_tone).count() < 2 {
        return None;
    }
    let word: String = lower.iter().collect();
    let singular = word.strip_suffix('s').is_some_and(dict::is_english);
    if singular || dict::is_english(&word) {
        return None;
    }
    let mut keys = raw.to_vec();
    let mut corrected = false;
    while let Some((from, to)) = two_tones(&keys, vowel) {
        let again = keys[from].eq_ignore_ascii_case(&keys[to]);
        // The same key twice in a row takes the tone back instead.
        if again && from + 1 == to {
            return None;
        }
        // A letter between them: what stood there was a word already.
        if from + 1 != to && !reads_as_syllable(&keys[..to], ctx) {
            return None;
        }
        let rest = keys.split_off(to + 1);
        keys.remove(from);
        let toned = compose_word(&keys, ctx)
            .chars()
            .any(|c| split_tone(c).is_some());
        if !toned {
            return None;
        }
        keys.extend(rest);
        corrected = true;
    }
    (corrected && reads_as_syllable(&keys, ctx)).then_some(keys)
}

/// Where the first two tone keys after the first vowel are.
fn two_tones(keys: &[char], vowel: usize) -> Option<(usize, usize)> {
    let mut tones =
        (vowel + 1..keys.len()).filter(|&at| tone_of(keys[at].to_ascii_lowercase()).is_some());
    Some((tones.next()?, tones.next()?))
}

/// `z` in Telex and `0` in VNI take the tone back, and the word goes on:
/// `toansz` is `toan`, and one more `f` makes it `toàn`.
///
/// Returns the keys without the tone and the key that took it back, or `None`
/// if there was no tone to take.
fn tone_taken_back(raw: &[char], ctx: &Context) -> Option<Vec<char>> {
    let vni = ctx.method == Method::Vni;
    let takes_back = |c: &char| matches!((vni, c), (true, '0') | (false, 'z' | 'Z'));
    // The first of several: what is left is read again.
    let at = raw.iter().position(takes_back).filter(|at| *at > 0)?;
    if ctx.dictionary && dict::is_english(&raw.iter().collect::<String>().to_lowercase()) {
        return None;
    }
    let shown = compose_keys(&raw[..at], ctx, false);
    let mut toned = false;
    let plain: String = shown
        .chars()
        .map(|c| match split_tone(c) {
            Some((base, _)) => {
                toned = true;
                base
            }
            None => c,
        })
        .collect();
    if !toned {
        return None;
    }
    let vowel = raw.iter().position(|c| is_vowel(c.to_ascii_lowercase()));
    let mut keys: Vec<char> = raw[..at]
        .iter()
        .enumerate()
        .filter(|(i, c)| {
            let tone = if vni {
                vni_tone(**c).is_some()
            } else {
                tone_of(c.to_ascii_lowercase()).is_some()
            };
            // `was` has no other vowel than its `w`.
            !(tone && *i > vowel.unwrap_or(0))
        })
        .map(|(_, c)| *c)
        .collect();
    if compose_keys(&keys, ctx, false) != plain {
        return None;
    }
    keys.extend(&raw[at + 1..]);
    Some(keys)
}

/// The digits of VNI for the shape of a letter, typed after the letters that
/// follow it: `tieng61`, `nguoi72` and `duong972`.
///
/// Returns the keys with each digit where the letter rules expect it, or
/// `None` to keep them (`win7`). Like [`late_marks`] it needs the dictionary.
fn late_digits(raw: &[char], ctx: &Context) -> Option<Vec<char>> {
    if !ctx.dictionary || raw.len() < 3 || raw.len() > 10 {
        return None;
    }
    let is_shape = |c: &char| matches!(c, '6'..='9');
    let shapes: Vec<char> = raw.iter().copied().filter(is_shape).collect();
    // One for a vowel and one for `đ`.
    let strokes = shapes.iter().filter(|&&c| c == '9').count();
    if shapes.is_empty() || strokes > 1 || shapes.len() - strokes > 1 {
        return None;
    }
    let reads = |keys: &[char]| {
        let word = compose_vni_word_marks(keys, false).to_lowercase();
        // `việt` before its tone.
        dict::is_vietnamese(&word)
            || (!word.chars().any(|c| split_tone(c).is_some())
                && dict::is_vietnamese(
                    &compose_vni_word_marks(&[keys, &['1']].concat(), false).to_lowercase(),
                ))
    };
    if reads(raw) {
        return None;
    }
    let mut keys: Vec<char> = raw.iter().copied().filter(|c| !is_shape(c)).collect();
    if strokes == 1 {
        if !keys[0].eq_ignore_ascii_case(&'d') {
            return None;
        }
        keys.insert(1, '9');
    }
    let Some(&shape) = shapes.iter().find(|&&c| c != '9') else {
        return reads(&keys).then_some(keys);
    };
    (1..=keys.len()).rev().find_map(|at| {
        let letter = keys[at - 1].to_ascii_lowercase();
        let fits = matches!(
            (shape, letter),
            ('6', 'a' | 'e' | 'o') | ('7', 'o' | 'u') | ('8', 'a')
        );
        let mut keys = keys.clone();
        keys.insert(at, shape);
        (fits && reads(&keys)).then_some(keys)
    })
}

/// Letters of a word without the digits or signs around them.
fn letters_core(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphabetic())
}

/// What the Telex keys `word` give in Vietnamese at a word break, if that
/// is a real syllable, and whether the tone was typed before the end.
/// The language choice is left out: this is how the pair list is built.
/// Words that need a late mark key have a list of their own.
pub fn vietnamese_reading(word: &str) -> Option<(String, bool)> {
    let raw: Vec<char> = word.chars().collect();
    let ctx = Context {
        dictionary: true,
        ..Context::default()
    };
    if late_marks(&raw, &ctx).is_some() {
        return None;
    }
    let reading = compose_word_at(&raw, &ctx, true);
    let early = tone_before_final(&raw, &ctx, true).is_some();
    (reading != word && dict::is_vietnamese(&reading)).then_some((reading, early))
}

/// Compose a raw word that may carry leading/trailing digits
/// (spec.md section 2.3: Telex digits are literal and do not break
/// composition at the edges; an internal digit stays literal).
pub fn compose_word(raw: &[char], ctx: &Context) -> String {
    compose_word_at(raw, ctx, false)
}

/// [`compose_word`], knowing whether a word break has been typed.
fn compose_word_at(raw: &[char], ctx: &Context, at_break: bool) -> String {
    if ctx.password || ctx.mode == Mode::E {
        return raw.iter().collect();
    }
    if let Some(full) = quick::expand(raw, ctx, at_break) {
        return full;
    }
    compose_keys(raw, ctx, at_break)
}

/// [`compose_word_at`] without the abbreviations.
fn compose_keys(raw: &[char], ctx: &Context, at_break: bool) -> String {
    if let Some(keys) = tone_taken_back(raw, ctx) {
        return compose_keys(&keys, ctx, at_break);
    }
    match ctx.method {
        Method::Vni => {
            if let [before @ .., last] = raw {
                let again = matches!(last, '6'..='9') && before.last() == Some(last);
                if again && late_digits(before, ctx).is_some() {
                    return before.iter().collect();
                }
            }
            let moved = late_digits(raw, ctx);
            compose_vni_word_marks(moved.as_deref().unwrap_or(raw), ctx.modern_marks)
        }
        Method::Telex | Method::SimpleTelex => {
            let first_alpha = raw.iter().position(|c| c.is_ascii_alphabetic());
            let last_alpha = raw.iter().rposition(|c| c.is_ascii_alphabetic());
            let (Some(f), Some(l)) = (first_alpha, last_alpha) else {
                return raw.iter().collect();
            };
            let core = &raw[f..=l];
            if core.iter().any(|c| !c.is_ascii_alphabetic()) {
                return raw.iter().collect();
            }
            if ctx.method == Method::SimpleTelex {
                // There `w` only marks a letter and is never `ư` (2.7).
                let first = core.iter().map(|c| c.to_ascii_lowercase());
                if first.into_iter().find(|&c| c == 'w' || is_vowel(c)) == Some('w') {
                    return raw.iter().collect();
                }
            }
            let mut out: String = raw[..f].iter().collect();
            if undoes_late_mark(core, ctx) {
                out.extend(&raw[f..l]);
                return out;
            }
            // An English word (`manga`) shows its keys until the word break.
            let wait = !at_break && ctx.dictionary && {
                let keys = core.iter().collect::<String>().to_ascii_lowercase();
                dict::is_english(&keys)
                    && !(ctx.mode == Mode::V && dict::is_vietnamese_first(&keys))
            };
            let corrected = last_tone(core, ctx);
            let core = corrected.as_deref().unwrap_or(core);
            let moved = late_marks(core, ctx).filter(|_| !wait);
            let core = moved.as_deref().unwrap_or(core);
            let tone_last = tone_before_final(core, ctx, at_break);
            out.push_str(&compose_telex_word_smart(
                tone_last.as_deref().unwrap_or(core),
                ctx.smart_typing,
                Marks::of(ctx),
            ));
            out.extend(&raw[l + 1..]);
            out
        }
    }
}

fn vni_tone(d: char) -> Option<Tone> {
    match d {
        '1' => Some(Tone::Acute),
        '2' => Some(Tone::Grave),
        '3' => Some(Tone::Hook),
        '4' => Some(Tone::Tilde),
        '5' => Some(Tone::Dot),
        _ => None,
    }
}

/// Compose one VNI word (letters and digits, no boundary) from its
/// raw keys. Implements spec.md section 3.1:
///
/// - Digits `1-5` tones, `6` circumflex a/e/o, `7` horn o/u,
///   `8` breve a, `9` d-stroke after a single `d`, `0` tone removal.
/// - Tone/modifier in either order (`ma16`/`ma61 -> mấ`) and tone
///   before or after a valid final (`ma1c`/`mac1 -> mác`,
///   `vie65t`/`vie6t5 -> việt`).
/// - Modifier digit before the vowel stays literal (`m7u`, `m6o`);
///   the exception is `d9u -> đu`.
/// - Immediate repeat cancels to one literal digit (`ma66 -> ma6`,
///   `ma11 -> ma1`, `d99i -> d9i`); a different tone digit replaces
///   (`ma12 -> mà`, `ma1234512345 -> mạ`).
/// - `0` removes a tone and is consumed (`ma10 -> ma`); elsewhere
///   literal (`ma60 -> mâ0`, `d90i -> đ0i`, `ma0`).
/// - Leading/pure numbers stay literal (`1a`, `2024`, `a01`,
///   `abc123`); mid-word tone composes (`a1b -> áb`, `ma1b -> máb`).
/// - 2.0 defect fix (R-COMPAT-2): a tone digit after a valid final
///   reaffirms/replaces the tone instead of cancelling, so
///   `tie61ng1 -> tiếng` and `tie61ng2 -> tiềng`.
pub fn compose_vni_word(raw: &[char]) -> String {
    compose_vni_word_marks(raw, false)
}

fn compose_vni_word_marks(raw: &[char], modern: bool) -> String {
    // Leading digit: a number, never composition (1a, 2024).
    if raw.first().is_some_and(|c| c.is_ascii_digit()) {
        return raw.iter().collect();
    }
    let lower: Vec<char> = raw.iter().map(|c| c.to_ascii_lowercase()).collect();
    let upper: Vec<bool> = raw.iter().map(|c| c.is_ascii_uppercase()).collect();

    let mut units: Vec<Unit> = Vec::new();
    let mut tone: Option<Tone> = None;
    let mut seen_vowel = false;
    let mut coda: Vec<char> = Vec::new();
    let mut literal_tail = false;
    // Digit that set the current tone/modifier with no letter since;
    // only an immediate repeat cancels.
    let mut last_tone_digit: Option<char> = None;
    let mut last_mod_digit: Option<char> = None;

    let last_vowel_idx = |units: &[Unit]| units.iter().rposition(|u| matches!(u, Unit::Vowel(_)));

    for (i, &c) in lower.iter().enumerate() {
        let up = upper[i];
        if literal_tail {
            units.push(Unit::Lit(c, up));
            continue;
        }
        if c.is_ascii_digit() {
            // Tone digits 1-5.
            if let Some(t) = vni_tone(c) {
                if !seen_vowel || (!coda.is_empty() && !valid_coda(&coda)) {
                    // m1a, abc123, hoj1c: literal digit, word frozen.
                    units.push(Unit::Lit(c, false));
                    literal_tail = true;
                    continue;
                }
                if tone == Some(t) && last_tone_digit == Some(c) {
                    // Immediate repeat cancels: ma11 -> ma1.
                    tone = None;
                    units.push(Unit::Lit(c, false));
                    literal_tail = true;
                    continue;
                }
                // Set, replace, or reaffirm after a final (defect fix).
                tone = Some(t);
                last_tone_digit = Some(c);
                last_mod_digit = None;
                continue;
            }
            match c {
                '0' => {
                    if tone.is_some() {
                        tone = None;
                        last_tone_digit = None;
                        literal_tail = true;
                    } else {
                        units.push(Unit::Lit(c, false));
                        literal_tail = true;
                    }
                }
                '6' | '7' | '8' => {
                    let want = match c {
                        '6' => Mod::Circumflex,
                        '7' => Mod::Horn,
                        _ => Mod::Breve,
                    };
                    let applies = |v: Vowel| {
                        matches!(
                            (c, v.base),
                            ('6', 'a' | 'e' | 'o') | ('7', 'o' | 'u') | ('8', 'a')
                        )
                    };
                    let mut done = false;
                    if seen_vowel && coda.is_empty() {
                        if let Some(vi) = last_vowel_idx(&units) {
                            if let Unit::Vowel(v) = units[vi] {
                                if applies(v) && v.modifier == Mod::None {
                                    units[vi] = Unit::Vowel(Vowel {
                                        modifier: want,
                                        ..v
                                    });
                                    // uo7 -> ươ: preceding plain u
                                    // takes the horn too (đường).
                                    if c == '7' && v.base == 'o' {
                                        if let Some(prev) = units[..vi]
                                            .iter()
                                            .rposition(|u| matches!(u, Unit::Vowel(_)))
                                        {
                                            if let Unit::Vowel(pv) = units[prev] {
                                                if pv.base == 'u'
                                                    && pv.modifier == Mod::None
                                                    && !after_q(&units, prev)
                                                {
                                                    units[prev] = Unit::Vowel(Vowel {
                                                        modifier: Mod::Horn,
                                                        ..pv
                                                    });
                                                }
                                            }
                                        }
                                    }
                                    done = true;
                                } else if applies(v)
                                    && v.modifier == want
                                    && last_mod_digit == Some(c)
                                {
                                    // Immediate repeat cancels.
                                    units[vi] = Unit::Vowel(Vowel {
                                        modifier: Mod::None,
                                        ..v
                                    });
                                    units.push(Unit::Lit(c, false));
                                    literal_tail = true;
                                    done = true;
                                }
                            }
                        }
                    }
                    if done {
                        last_mod_digit = Some(c);
                        last_tone_digit = None;
                    } else {
                        // Before the vowel or inapplicable: literal.
                        units.push(Unit::Lit(c, false));
                        literal_tail = true;
                    }
                }
                '9' => {
                    match units.as_slice() {
                        [Unit::Lit('d', first_up)] if !seen_vowel => {
                            let first_up = *first_up;
                            units[0] = Unit::DStroke(first_up);
                            last_mod_digit = Some(c);
                            last_tone_digit = None;
                        }
                        [Unit::DStroke(first_up)] if last_mod_digit == Some('9') => {
                            // d99i -> d9i.
                            let first_up = *first_up;
                            units[0] = Unit::Lit('d', first_up);
                            units.push(Unit::Lit(c, false));
                            literal_tail = true;
                        }
                        _ => {
                            units.push(Unit::Lit(c, false));
                            literal_tail = true;
                        }
                    }
                }
                _ => unreachable!(),
            }
            continue;
        }

        // Letter: any letter breaks immediate-repeat cancellation.
        last_tone_digit = None;
        last_mod_digit = None;
        if is_vowel(c) {
            if !coda.is_empty() {
                units.push(Unit::Lit(c, up));
                literal_tail = true;
                continue;
            }
            units.push(Unit::Vowel(Vowel {
                base: c,
                modifier: Mod::None,
                upper: up,
            }));
            seen_vowel = true;
            continue;
        }
        if seen_vowel {
            coda.push(c);
        }
        units.push(Unit::Lit(c, up));
    }

    render_units(&units, tone, &coda, modern)
}

/// Signs that may stand around a short form. Not `@`, `#`, `$` and the like:
/// `@vn` and `#vn` are names.
const OPENING_SIGNS: &[char] = &['{', '[', '<', '_', '*', '~'];
const CLOSING_SIGNS: &[char] = &['}', ']', '>', '_', '*', '~'];

/// Is `word` what `keys` leave when a doubled key takes its mark back
/// (`iss`, `aaa`)?
fn is_cancelled(keys: &str, word: &str) -> bool {
    let bytes = keys.as_bytes();
    (1..bytes.len()).any(|i| {
        bytes[i] == bytes[i - 1]
            && word.as_bytes().split_at_checked(i) == Some((&bytes[..i], &bytes[i + 1..]))
    })
}

fn is_boundary(c: char) -> bool {
    matches!(
        c,
        ' ' | '.' | ',' | '!' | '?' | ':' | ';' | '(' | ')' | '-' | '/' | '\'' | '"'
    )
}

/// Split a precomposed toned vowel into its untoned form and tone
/// (`ế -> (ê, Acute)`, case kept). `None` for any other char.
fn split_tone(ch: char) -> Option<(char, Tone)> {
    const TONES: [Tone; 5] = [Tone::Acute, Tone::Grave, Tone::Hook, Tone::Tilde, Tone::Dot];
    const SHAPES: [(char, Mod); 12] = [
        ('a', Mod::None),
        ('a', Mod::Breve),
        ('a', Mod::Circumflex),
        ('e', Mod::None),
        ('e', Mod::Circumflex),
        ('i', Mod::None),
        ('o', Mod::None),
        ('o', Mod::Circumflex),
        ('o', Mod::Horn),
        ('u', Mod::None),
        ('u', Mod::Horn),
        ('y', Mod::None),
    ];
    for upper in [false, true] {
        for (base, modifier) in SHAPES {
            let v = Vowel {
                base,
                modifier,
                upper,
            };
            for t in TONES {
                if render_vowel(v, Some(t)) == ch {
                    return Some((render_vowel(v, None), t));
                }
            }
        }
    }
    None
}

/// The word just committed by a boundary, kept for one keystroke so a
/// Backspace over that boundary can re-open it (spec.md 2.4).
#[derive(Clone, Debug)]
struct LastCommit {
    raw: Vec<char>,
    visible: Vec<char>,
    /// Document index of the boundary char that committed the word.
    boundary_at: usize,
    /// EasyKey wrote its capital letter.
    capital: bool,
}

/// Keys that type these letters, the tone last.
fn keys_for(letters: &[char], method: Method) -> Vec<char> {
    let vni = method == Method::Vni;
    let mut keys = Vec::new();
    let mut tone = None;
    for &letter in letters {
        let plain = match split_tone(letter) {
            Some((plain, found)) => {
                tone = Some(found);
                plain
            }
            None => letter,
        };
        let lower = plain.to_lowercase().next().unwrap_or(plain);
        let (base, telex, digit) = match lower {
            'â' => ('a', 'a', '6'),
            'ê' => ('e', 'e', '6'),
            'ô' => ('o', 'o', '6'),
            'ơ' => ('o', 'w', '7'),
            'ư' => ('u', 'w', '7'),
            'ă' => ('a', 'w', '8'),
            'đ' => ('d', 'd', '9'),
            _ => {
                keys.push(plain);
                continue;
            }
        };
        let mark = if vni { digit } else { telex };
        keys.extend([base, mark].map(|key| apply_case(key, plain.is_uppercase())));
    }
    if let Some(tone) = tone {
        let key = match tone {
            Tone::Acute => ['s', '1'],
            Tone::Grave => ['f', '2'],
            Tone::Hook => ['r', '3'],
            Tone::Tilde => ['x', '4'],
            Tone::Dot => ['j', '5'],
        };
        keys.push(key[usize::from(vni)]);
    }
    keys
}

/// Stateful engine: current word buffer plus committed text, so the
/// corpus runner and later shells share one state machine
/// (spec.md section 1). Editing depth (re-edit) builds on the
/// raw-key history kept here.
pub struct Engine {
    ctx: Context,
    shortcuts: std::sync::Arc<Vec<(String, String)>>,
    doc: Vec<char>,
    cursor: usize,
    word_start: usize,
    raw: Vec<char>,
    frozen: bool,
    /// Backspace froze it, because no keys show just what is left. Unlike
    /// after Esc, the word may compose again.
    stuck: Option<Stuck>,
    /// Backspace took a letter out of a word with marks: `raw` holds keys for
    /// what is left, which stays as shown and takes marks at once.
    mended: bool,
    /// How many keys `mend` wrote for a word with a tone, whose key is the
    /// last of them.
    toned_at: Option<usize>,
    /// The last key was a Backspace outside a word: a word that ends at the
    /// caret now goes on with the next letter.
    went_back: bool,
    caps: bool,
    last_commit: Option<LastCommit>,
    /// Language of the words just before, while a sentence lasts.
    previous: Option<Lang>,
    /// The word just before, while the next one may still show that it was
    /// in the other language.
    doubt: Option<Doubt>,
    revision: Option<Revision>,
    /// The user's own words.
    private: std::sync::Arc<private::PrivateWords>,
    /// One of them settled the word being committed.
    ruled: bool,
    /// Keys the user just took back with Esc.
    restored: Option<String>,
    /// The current word gets a capital because it starts a sentence.
    auto_capital: bool,
    /// The user deleted that capital: do not write it again.
    capital_refused: bool,
}

/// What a word that Backspace left without keys of its own waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Stuck {
    /// The next Backspace: `cof` of `coffee` is no word, `co` may start one.
    Shorter,
    /// The next letter, with these keys: only the place of the tone differs.
    /// `toá` of `toán` would be `tóa`, and a final makes it right again.
    Longer(Vec<char>),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Capitals {
    None,
    First,
    All,
}

/// Words that a full stop follows inside a sentence.
const ABBREVIATIONS: &[&str] = &[
    "bs", "cn", "dr", "ds", "gs", "ks", "mr", "mrs", "ms", "ncs", "nxb", "pgs", "q", "st", "ths",
    "tp", "tr", "ts", "tt", "tx", "vd", "vs",
];

/// `word` with a capital first letter.
fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A committed word whose language was a guess, and what it becomes when
/// the next word is in the other language.
#[derive(Clone, Debug)]
struct Doubt {
    start: usize,
    shown: String,
    other: String,
    other_lang: Lang,
}

/// A change to committed text before the current word. `Edit` already
/// includes it for a shell that rewrites text with backspaces; a shell
/// that edits ranges applies the two parts separately.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub before: String,
    pub after: String,
}

/// Does a sentence start after this text? Not after none at all.
fn ends_sentence(before: &[char]) -> bool {
    let opening = |c: &char| matches!(c, '"' | '\'' | '(' | '“' | '‘');
    let end = before
        .iter()
        .rposition(|c| !opening(c))
        .map_or(0, |i| i + 1);
    let before = &before[..end];
    let Some(end) = before.iter().rposition(|c| !matches!(c, ' ' | '\t')) else {
        return false;
    };
    match before[end] {
        '\r' | '\n' => true,
        _ if end + 1 == before.len() => false,
        '!' | '?' => true,
        '.' => {
            let word: String = before[..end]
                .rsplit(|c| c.is_whitespace())
                .next()
                .unwrap_or_default()
                .iter()
                .collect();
            // `rồi...` ends a sentence, `v.v.` and `TP.` do not.
            let word = word.trim_end_matches('.').to_lowercase();
            !word.contains('.') && !ABBREVIATIONS.contains(&word.as_str())
        }
        _ => false,
    }
}

/// The same for text read from an app, which may be where the person has just
/// clicked. Nothing at all before the caret is the start of a text.
pub fn starts_sentence(before: &str) -> bool {
    let before: Vec<char> = before
        .chars()
        .map(|c| match c {
            '\u{a0}' => ' ',
            // Paragraphs, line breaks and pictures, as apps write them.
            '\u{2028}' | '\u{2029}' | '\u{fffc}' => '\n',
            c if c.is_control() && c != '\t' => '\n',
            c => c,
        })
        .collect();
    before.iter().all(|c| matches!(c, ' ' | '\t')) || ends_sentence(&before)
}

impl Engine {
    pub fn new(ctx: Context) -> Self {
        Engine {
            ctx,
            shortcuts: Default::default(),
            doc: Vec::new(),
            cursor: 0,
            word_start: 0,
            raw: Vec::new(),
            frozen: false,
            stuck: None,
            mended: false,
            caps: false,
            last_commit: None,
            toned_at: None,
            went_back: false,
            previous: None,
            doubt: None,
            revision: None,
            private: Default::default(),
            ruled: false,
            restored: None,
            auto_capital: false,
            capital_refused: false,
        }
    }

    /// Start over right after a line break the host inserted itself.
    pub fn after_line_break(&mut self) {
        self.commit_word();
        self.doc = vec!['\r'];
        self.cursor = 1;
        self.word_start = 1;
    }

    /// Does a word typed here start a sentence, as far as the text typed
    /// since the last caret move tells? The start of that text does not
    /// count: it may be the middle of a sentence.
    fn at_sentence_start(&self) -> bool {
        ends_sentence(&self.doc[..self.word_start])
    }

    /// Will the next letter be a capital because a sentence starts here?
    pub fn expects_capital(&self) -> bool {
        self.ctx.sentence_caps
            && self.ctx.mode != Mode::E
            && !self.ctx.password
            && self.raw.is_empty()
            && !self.capital_refused
            && self.at_sentence_start()
    }

    /// The word on screen, with the capital of a sentence start. A word
    /// with its own capitals (`iPhone`) keeps them.
    fn with_capital(&self, word: String) -> String {
        let own = self.raw.iter().any(|c| c.is_uppercase());
        if self.auto_capital && !self.frozen && !own {
            capitalised(&word)
        } else {
            word
        }
    }

    pub fn set_context(&mut self, ctx: Context) {
        self.ctx = ctx;
    }

    /// Install the user shortcut table (spec.md section 3.4; empty by
    /// default, persisted by the shell). A shortcut matches only the
    /// exact lowercase whole raw word.
    pub fn set_shortcuts(&mut self, shortcuts: impl Into<std::sync::Arc<Vec<(String, String)>>>) {
        self.shortcuts = shortcuts.into();
    }

    /// Install the user's own words (R-PDICT-*; none by default).
    pub fn set_private_words(&mut self, words: std::sync::Arc<private::PrivateWords>) {
        self.private = words;
    }

    /// The word the last key took back with Esc, as typed and in lower
    /// case. Only words of letters, and never from a password field.
    pub fn take_restored(&mut self) -> Option<String> {
        self.restored.take()
    }

    fn note_restored(&mut self) {
        let keys: String = self.raw.iter().collect::<String>().to_lowercase();
        let typed = !self.ctx.password && !self.mended;
        if typed && keys.len() >= 2 && keys.chars().all(|c| c.is_ascii_alphabetic()) {
            self.restored = Some(keys);
        }
    }

    /// Alt+Z: cycle V -> EV -> E -> V, committing the current word.
    pub fn cycle_mode(&mut self) -> Mode {
        self.commit_word();
        self.ctx.mode = self.ctx.mode.next();
        self.ctx.mode
    }

    fn macro_expansion(&self, trigger: char) -> Option<String> {
        // Expansion on space, Enter and the marks that end a word; an
        // apostrophe (`it's`), `(`, `-`, `/` and Tab never trigger
        // (spec.md section 3.4). Esc freezes the word first, so a
        // frozen word never expands. Password fields never expand.
        if self.frozen || self.ctx.password {
            return None;
        }
        if !matches!(
            trigger,
            ' ' | '.' | ',' | '!' | '?' | ':' | ';' | ')' | '"' | '\r' | '}' | ']' | '>'
        ) {
            return None;
        }
        if self.ctx.mode == Mode::E && !self.ctx.shortcuts_in_english {
            return None;
        }
        if matches!(trigger, '}' | ']' | '>') {
            // Not if the sign belongs to a longer short form (`ko}`).
            let keys: String = self.raw.iter().chain([&trigger]).collect();
            let keys = keys.to_lowercase();
            if self
                .shortcuts
                .iter()
                .any(|(from, _)| from.starts_with(&keys))
            {
                return None;
            }
        }
        let raw: String = self.raw.iter().collect();
        if let Some(expanded) = self.expanded(&raw) {
            return Some(expanded);
        }
        // `{ko}`, `_ko_`: the signs around the word stay.
        let core = raw
            .trim_start_matches(OPENING_SIGNS)
            .trim_end_matches(CLOSING_SIGNS);
        if core.is_empty() || core.len() == raw.len() {
            return None;
        }
        let at = raw.find(core)?;
        let expanded = self.expanded(core)?;
        Some(format!(
            "{}{expanded}{}",
            &raw[..at],
            &raw[at + core.len()..]
        ))
    }

    fn expanded(&self, keys: &str) -> Option<String> {
        let (to, capitals) = self.shortcut_for(keys)?;
        let capitals = if self.auto_capital && self.ctx.match_shortcut_case {
            capitals.max(Capitals::First)
        } else {
            capitals
        };
        Some(match capitals {
            Capitals::None => to.to_string(),
            Capitals::First => capitalised(to),
            Capitals::All => to.to_uppercase(),
        })
    }

    /// A short form with a word break inside (`k/c`, `:)`, `dd-mm`). Its start is
    /// committed text already, so this looks at what is shown since the last
    /// space. Returns that start and the replacement.
    fn split_shortcut(&self, trigger: char) -> Option<(String, String)> {
        if !matches!(trigger, ' ' | '.' | ',' | '!' | '?' | ':' | ';' | '\r')
            || self.frozen
            || self.ctx.password
            || (self.ctx.mode == Mode::E && !self.ctx.shortcuts_in_english)
        {
            return None;
        }
        let before = &self.doc[..self.word_start];
        let start = before
            .iter()
            .rposition(|c| c.is_whitespace())
            .map_or(0, |i| i + 1);
        let before = &before[start..];
        if before.is_empty() {
            return None;
        }
        let word = &self.doc[self.word_start..self.cursor];
        let shown = || before.iter().chain(word).copied();
        let (_, to) = self.shortcuts.iter().find(|(from, _)| {
            // Almost always false, and without composing anything.
            from.chars()
                .filter(|c| is_boundary(*c))
                .eq(before.iter().copied().filter(|c| is_boundary(*c)))
                && (from.chars().eq(shown()) || self.as_shown(from).chars().eq(shown()))
        })?;
        Some((before.iter().collect(), to.clone()))
    }

    /// `keys` as they look when they are typed: `dd-mm` shows `đ-mm`.
    fn as_shown(&self, keys: &str) -> String {
        let keys: Vec<char> = keys.chars().collect();
        keys.split_inclusive(|c| is_boundary(*c))
            .map(|part| match part {
                [word @ .., last] if is_boundary(*last) => {
                    compose_word_at(word, &self.ctx, true) + &last.to_string()
                }
                word => compose_word_at(word, &self.ctx, false),
            })
            .collect()
    }

    /// The replacement for a typed trigger, and the capitals to give it.
    /// `kO` is neither `Ko` nor `KO`: not a match.
    fn shortcut_for(&self, raw: &str) -> Option<(&str, Capitals)> {
        let find = |keys: &str| {
            self.shortcuts
                .iter()
                .find(|(from, _)| from == keys)
                .map(|(_, to)| to.as_str())
        };
        if let Some(to) = find(raw) {
            return Some((to, Capitals::None));
        }
        if !self.ctx.match_shortcut_case {
            return None;
        }
        let lower = raw.to_lowercase();
        let capitals = if raw == capitalised(&lower) {
            Capitals::First
        } else if raw == lower.to_uppercase() {
            Capitals::All
        } else {
            return None;
        };
        find(&lower).map(|to| (to, capitals))
    }

    pub fn text(&self) -> String {
        self.doc.iter().collect()
    }

    /// The last `len` characters before the caret, or fewer.
    pub fn before_caret(&self, len: usize) -> &[char] {
        &self.doc[self.cursor.saturating_sub(len)..self.cursor]
    }

    /// Document text converted to the context code table at the
    /// shell edge (spec.md section 3.7). Internal composition and
    /// editing stay in Unicode NFC.
    pub fn output_text(&self) -> String {
        convert_code_table(&self.text(), self.ctx.code_table)
    }

    fn rendered_word(&self) -> String {
        self.rendered_word_at(false)
    }

    fn rendered_word_at(&self, at_break: bool) -> String {
        if self.frozen {
            self.raw.iter().collect()
        } else if self.mended {
            compose_word(&self.raw, &self.mending())
        } else {
            compose_word_at(&self.raw, &self.ctx, at_break)
        }
    }

    /// Do the keys of the current word show just this?
    fn rendered_word_as(&self, visible: &[char]) -> bool {
        let shown = self.with_capital(self.rendered_word());
        shown.chars().eq(visible.iter().copied())
    }

    fn mending(&self) -> Context {
        Context {
            free_mark: true,
            ..self.ctx
        }
    }

    /// After Backspace the word goes on from what is left of it. It freezes
    /// when no keys would show just that, or the person took the keys back.
    fn mend(&mut self, left: Vec<char>) {
        self.toned_at = None;
        let taken_back = self.frozen && self.stuck.is_none();
        if taken_back || self.ctx.password || self.ctx.mode == Mode::E {
            self.raw = left;
            self.frozen = true;
            return;
        }
        let keys = keys_for(&left, self.ctx.method);
        let mended = keys != left;
        let toned = left.iter().any(|c| split_tone(*c).is_some());
        self.toned_at = toned.then_some(keys.len());
        let context = if mended { self.mending() } else { self.ctx };
        let shown = compose_word(&keys, &context);
        self.frozen = !shown.chars().eq(left.iter().copied());
        if self.frozen {
            let toneless = |c: char| split_tone(c).map_or(c, |(plain, _)| plain);
            let same_letters = shown
                .chars()
                .map(toneless)
                .eq(left.iter().copied().map(toneless));
            self.stuck = Some(if same_letters {
                Stuck::Longer(keys)
            } else {
                Stuck::Shorter
            });
            self.raw = left;
        } else {
            self.stuck = None;
            self.raw = keys;
            self.mended = mended;
        }
    }

    /// Splice the current rendered word into the document.
    fn sync_word(&mut self) -> (usize, String) {
        self.sync_word_at(false)
    }

    /// Word break: a word the user listed is settled by that alone
    /// (R-PDICT-6).
    fn private_rule(&self, composed: &str) -> Option<(String, Option<Lang>)> {
        use private::WordRule;
        if self.private.is_empty() {
            return None;
        }
        let raw: String = self.raw.iter().collect();
        match self.private.for_keys(letters_core(&raw)) {
            Some(WordRule::Keep) => return Some((raw, self.previous)),
            Some(WordRule::En) if self.ctx.mode == Mode::Ev => {
                return Some((raw, Some(Lang::En)));
            }
            _ => {}
        }
        if self.private.keeps_vietnamese(letters_core(composed)) {
            return Some((composed.to_string(), Some(Lang::Vi)));
        }
        // A word from another language is not a syllable (`đắk`): compose
        // it without that check.
        let free = Context {
            smart_typing: false,
            ..self.ctx
        };
        let free = compose_word_at(&self.raw, &free, true);
        self.private
            .keeps_vietnamese(letters_core(&free))
            .then_some((free, Some(Lang::Vi)))
    }

    /// Word break with the dictionary on (spec.md 4.2): the text to
    /// commit, and the language it tells the next word.
    fn settle_word(&self, composed: String) -> (String, Option<Lang>) {
        let raw: String = self.raw.iter().collect();
        let word = letters_core(&composed).to_lowercase();
        let keys = letters_core(&raw).to_lowercase();
        if word.is_empty() || word.chars().any(|c| !c.is_alphabetic()) {
            return (composed, self.previous);
        }
        let lean = self.private.for_keys(&keys) == Some(private::WordRule::Lean);
        let abbreviated = quick::on(&self.ctx) && quick::is_rare(&keys);
        if self.before_word() == Some('\'') && dict::is_contraction_end(&keys) {
            // `didn't`, `we're`: the sentence goes on in its language.
            return (composed, self.previous);
        }
        if !word.is_ascii() && self.is_command() && (dict::is_english(&keys) || keys == "gif") {
            // `/theme`, `/gif`: commands of chat apps are English.
            return (raw, self.previous);
        }
        if word.is_ascii() && word != keys && dict::is_english(&keys) && !abbreviated {
            // A doubled tone key cancels the tone (`iss` types `is`), but
            // it also spells English words (`off`, `less`). V mode keeps
            // the cancelled form when that is a word itself.
            if self.ctx.mode == Mode::Ev || !dict::is_english(&word) || dict::is_doubled(&keys) {
                return (raw, Some(Lang::En));
            }
            return (composed, Some(Lang::En));
        }
        if word == "the" {
            // Vietnamese has this word too (a silk), and hardly uses it.
            return (composed, Some(Lang::En));
        }
        if word.is_ascii() {
            let lang = match (dict::is_vietnamese(&word), dict::is_english(&word)) {
                (true, false) => Some(Lang::Vi),
                (false, true) => Some(Lang::En),
                (true, true) => self.previous,
                // Tone keys far apart cancelled each other and moved the
                // letters between them (`haskell`): a name, not a typo.
                (false, false) if word != keys && !is_cancelled(&keys, &word) => {
                    return (raw, None);
                }
                (false, false) => None,
            };
            return (composed, lang);
        }
        if !dict::is_vietnamese(&word) {
            // `ươ` on its own is a vowel that someone wants to show.
            if word == "ươ" && keys != "wow" {
                return (composed, Some(Lang::Vi));
            }
            // The letter rules read `uow` as `ươ`; `thuở` needs `uơ`.
            // The keys of VNI that carry a digit are no English word.
            let english = self.ctx.method != Method::Vni && dict::is_english(&keys);
            if !english
                && !lean
                && has_horned_pair(&word)
                && dict::is_vietnamese(&word.replace('ư', "u"))
            {
                let fixed = composed.replace('ư', "u").replace('Ư', "U");
                return (fixed, Some(Lang::Vi));
            }
            if !english && !lean && dict::is_place_name(&word) {
                return (composed, Some(Lang::Vi));
            }
            // Without the spelling check only what cannot be one syllable
            // goes back to its keys.
            if !self.ctx.smart_typing && !english {
                let plain: String = word
                    .chars()
                    .map(|c| split_tone(c).map_or(c, |(base, _)| base))
                    .collect();
                if syllable_shape(&plain).is_some_and(|(_, nucleus, _)| {
                    nucleus.chars().all(|c| "aăâeêioôơuưy".contains(c))
                }) {
                    return (composed, Some(Lang::Vi));
                }
            }
            // `đc`, `đt`: a shorthand without a vowel is not a typo.
            if !word
                .chars()
                .any(|c| "aăâeêioôơuưy".contains(c) || split_tone(c).is_some())
            {
                return (composed, Some(Lang::Vi));
            }
            let lang = dict::is_english(&keys).then_some(Lang::En);
            return (raw, lang);
        }
        if self.ctx.method == Method::Vni || !(lean || dict::is_english(&keys)) {
            return (composed, Some(Lang::Vi));
        }
        // Both languages claim these keys. The word before decides. In V
        // mode an English word before does not undo a tone typed last:
        // `file cos` is `file có`.
        let mixed = self.ctx.mode == Mode::Ev;
        let core: Vec<char> = keys.chars().collect();
        let borrowed = self.previous == Some(Lang::Vi)
            && (mixed || dict::pair_choice(&keys, false) == Some(Lang::En))
            && dict::is_borrowed(&keys, &self.word_before());
        if borrowed || (late_marks(&core, &self.ctx).is_some() && !self.is_late_vietnamese(&keys)) {
            // The sentence goes on in its own language.
            return (raw, self.previous.or(Some(Lang::En)));
        }
        let early = tone_before_final(&core, &self.ctx, true).is_some();
        let lang = match self.previous {
            Some(Lang::Vi) => Lang::Vi,
            _ if lean => Lang::En,
            Some(Lang::En) if mixed || early => Lang::En,
            _ => dict::pair_choice(&keys, mixed).unwrap_or({
                // Only an abbreviation (`fair`) is a pair the list lacks.
                if mixed && quick::on(&self.ctx) {
                    Lang::En
                } else {
                    Lang::Vi
                }
            }),
        };
        match lang {
            Lang::Vi => (composed, Some(lang)),
            Lang::En => (raw, Some(lang)),
        }
    }

    /// An English word that is also a syllable with a late mark key: did the
    /// person mean `đi` with `did`? Not for a name (`Maya`).
    fn is_late_vietnamese(&self, keys: &str) -> bool {
        let first = self.raw.iter().position(|c| c.is_alphabetic());
        let name = first.is_some_and(|i| {
            self.raw[i].is_uppercase() && self.raw[i + 1..].iter().any(|c| c.is_lowercase())
        });
        if keys == "theme" && dict::is_about_a_theme(&self.word_before()) {
            return false;
        }
        match self.previous {
            Some(Lang::Vi) => !name && dict::is_late_vietnamese(keys, &self.word_before()),
            Some(Lang::En) => {
                self.ctx.mode == Mode::V
                    && !name
                    && keys == "theme"
                    && dict::takes_more(&self.word_before())
                    && !self.is_english_sentence()
            }
            // Nothing tells the language yet. Who chose V means Vietnamese,
            // the more so when marks may stand anywhere.
            None if self.ctx.mode == Mode::Ev => {
                !name
                    && dict::is_vietnamese_first(keys)
                    && dict::is_vietnamese_cue(&self.word_before())
            }
            None => {
                self.ctx.mode == Mode::V
                    && (dict::is_vietnamese_first(keys)
                        || (self.ctx.free_mark && !name && dict::is_late_vietnamese(keys, "")))
            }
        }
    }

    /// The character right before the current word, if it was typed here.
    pub fn before_word(&self) -> Option<char> {
        let at = self.word_start.checked_sub(1)?;
        self.doc.get(at).copied()
    }

    /// Does this word follow a `/` that starts a word itself? Not `và/hoặc`.
    fn is_command(&self) -> bool {
        match self.doc[..self.word_start] {
            ['/'] => true,
            [.., before, '/'] => before.is_whitespace(),
            _ => false,
        }
    }

    /// The word before an apostrophe. That is no word break: what comes next
    /// may belong to it. An English word shows its keys (`won't`, `week's`).
    fn sync_word_before_apostrophe(&mut self) -> (usize, String) {
        let raw: String = self.raw.iter().collect();
        let mut rendered = self.rendered_word();
        let keys = letters_core(&raw).to_lowercase();
        let word = letters_core(&rendered).to_lowercase();
        let settles = self.ctx.dictionary
            && (self.ctx.smart_typing || self.ctx.mode == Mode::Ev)
            && self.ctx.method != Method::Vni
            && !self.private.keeps_vietnamese(&word)
            && !self.mended;
        if settles && word != keys && keys.chars().all(|c| c.is_ascii_alphabetic()) {
            let nonsense = !dict::is_vietnamese(&word)
                && !dict::is_place_name(&word)
                && !is_cancelled(&keys, &word)
                && keys.contains(is_vowel);
            // `'có thể'` ends with one too.
            let quoted = self.previous == Some(Lang::Vi) && self.is_quotation();
            if nonsense || keys == "didn" || (dict::is_english(&keys) && !quoted) {
                rendered = raw;
                self.previous = Some(Lang::En);
            }
        }
        self.show(rendered)
    }

    /// Did an apostrophe open a quotation in this line?
    fn is_quotation(&self) -> bool {
        let before = &self.doc[..self.word_start];
        let line = before.iter().rposition(|c| *c == '\r').map_or(0, |i| i + 1);
        let mut last = ' ';
        before[line..].iter().any(|c| {
            let opens = *c == '\'' && !last.is_alphanumeric();
            last = *c;
            opens
        })
    }

    /// Is there an English word before the word before this one?
    fn is_english_sentence(&self) -> bool {
        let text: String = self.doc[..self.word_start].iter().collect();
        let mut words = text.split_whitespace().rev().skip(1);
        words.next().is_some_and(|word| {
            word.chars().all(char::is_alphabetic) && dict::is_english(&word.to_lowercase())
        })
    }

    /// The word before this one in lower case, if one space is between them.
    fn word_before(&self) -> String {
        let Some((' ', before)) = self.doc[..self.word_start]
            .split_last()
            .map(|(last, before)| (*last, before))
        else {
            return String::new();
        };
        let start = before.iter().rposition(|c| !c.is_alphabetic());
        let word = &before[start.map_or(0, |i| i + 1)..];
        word.iter().flat_map(|c| c.to_lowercase()).collect()
    }

    fn sync_word_at(&mut self, at_break: bool) -> (usize, String) {
        let mut rendered = self.rendered_word_at(at_break);
        self.ruled = false;
        if at_break && self.mended {
            let word = letters_core(&rendered).to_lowercase();
            self.previous = dict::is_vietnamese(&word).then_some(Lang::Vi);
        } else if at_break && !self.ctx.password && self.ctx.mode != Mode::E && !self.frozen {
            if let Some(settled) = self.private_rule(&rendered) {
                self.ruled = true;
                (rendered, self.previous) = settled;
            } else if self.ctx.dictionary && (self.ctx.smart_typing || self.ctx.mode == Mode::Ev) {
                (rendered, self.previous) = self.settle_word(rendered);
            }
        }
        self.show(rendered)
    }

    /// Put `rendered` in place of the current word.
    fn show(&mut self, rendered: String) -> (usize, String) {
        let rendered = self.with_capital(rendered);
        let old_len = self.cursor - self.word_start;
        let new_chars: Vec<char> = rendered.chars().collect();
        self.doc
            .splice(self.word_start..self.cursor, new_chars.iter().copied());
        self.cursor = self.word_start + new_chars.len();
        (old_len, rendered)
    }

    fn commit_word(&mut self) {
        self.raw.clear();
        self.frozen = false;
        self.stuck = None;
        self.mended = false;
        self.toned_at = None;
        self.auto_capital = false;
        self.capital_refused = false;
        self.word_start = self.cursor;
    }

    /// Backspace over the boundary that just committed a word: delete the
    /// boundary and go on with the word (spec.md 2.4). Any tone or mark can
    /// change then.
    fn try_reopen(&mut self, last: Option<LastCommit>) -> Option<Edit> {
        let last = last?;
        let start = self.reopen_start(&last)?;
        self.doc.remove(last.boundary_at);
        self.cursor = last.boundary_at;
        self.word_start = start;
        // A capital from the sentence start stays with the word.
        self.auto_capital = last.capital;
        self.raw = last.raw;
        self.frozen = false;
        if last.visible.iter().any(|c| !c.is_ascii()) {
            // The person looked at the word: it is no longer guessed about.
            self.mended = true;
            if !self.rendered_word_as(&last.visible) {
                self.mend(last.visible);
            }
        }
        Some(Edit {
            replace: 1,
            insert: String::new(),
            commit: false,
        })
    }

    /// The app has `before` in front of the caret, where nothing was typed
    /// yet. If a word with marks ends there, its marks can still change.
    pub fn caret_is_after(&mut self, before: &str) {
        if !self.doc.is_empty() || !self.raw.is_empty() {
            return;
        }
        let before: Vec<char> = before.chars().collect();
        let start = before.iter().rposition(|c| !c.is_alphabetic());
        let word = &before[start.map_or(0, |at| at + 1)..];
        if self.went_back || word.iter().any(|c| !c.is_ascii()) {
            let from = if self.went_back { None } else { start };
            self.doc = before[from.unwrap_or(0)..].to_vec();
            self.cursor = self.doc.len();
            self.word_start = self.cursor;
        }
    }

    /// Was the last key a Backspace outside a word?
    pub fn went_back(&self) -> bool {
        self.went_back
    }

    /// Nothing is known of what stands before the caret.
    pub fn is_new(&self) -> bool {
        self.doc.is_empty() && self.raw.is_empty()
    }

    /// `c` right after a finished word with marks changes one of them, as in
    /// `tiêng|` and `s`. The word goes on from there. What stood there and
    /// what does now; nothing where `c` would only stand after it.
    pub fn retouch(&mut self, c: char) -> Option<(String, String)> {
        const LONGEST: usize = 7;
        if !self.raw.is_empty()
            || self.cursor != self.word_start
            || self.ctx.password
            || self.ctx.mode == Mode::E
        {
            return None;
        }
        let typed = &self.doc[..self.cursor];
        let start = typed.iter().rposition(|c| !c.is_alphabetic());
        let start = start.map_or(0, |at| at + 1);
        let word = typed[start..].to_vec();
        if word.len() > LONGEST {
            return None;
        }
        if self.went_back && self.goes_on(&word, start, c) {
            self.commit_word();
            self.drop_doubt();
            self.last_commit = None;
            self.previous = None;
            self.word_start = start;
            self.mend(word.clone());
            self.feed_char(c, false);
            let shown = self.doc[start..self.cursor].iter().collect();
            return Some((word.into_iter().collect(), shown));
        }
        if word.iter().all(char::is_ascii) {
            return None;
        }
        self.frozen = false;
        self.mend(word.clone());
        self.mended = true;
        self.raw.push(c);
        let shown: Vec<char> = self.rendered_word().chars().collect();
        if self.frozen || shown.len() != word.len() || shown == word {
            self.commit_word();
            return None;
        }
        self.drop_doubt();
        self.last_commit = None;
        self.previous = None;
        self.word_start = start;
        self.sync_word();
        Some((word.into_iter().collect(), shown.into_iter().collect()))
    }

    /// Backspace left `word` before the caret. Does `c` go on with it, as in
    /// a word never left? English text stays as it is.
    fn goes_on(&self, word: &[char], start: usize, c: char) -> bool {
        let vni = self.ctx.method == Method::Vni;
        if word.is_empty() || !(c.is_alphabetic() || vni && c.is_ascii_digit()) {
            return false;
        }
        if word.iter().any(|c| !c.is_ascii()) {
            return true;
        }
        if !compose_word(word, &self.ctx)
            .chars()
            .eq(word.iter().copied())
        {
            return false;
        }
        let is_foreign =
            |word: &str, shown: &str| dict::is_english(word) && !dict::is_vietnamese(shown);
        let keys: Vec<char> = word.iter().copied().chain([c]).collect();
        let shown = compose_word(&keys, &self.ctx).to_lowercase();
        let keys = keys.iter().collect::<String>().to_lowercase();
        let before: String = self.doc[..start].iter().collect();
        let before = before.trim_end().rsplit(|c: char| !c.is_alphabetic());
        let before = before.take(1).collect::<String>().to_lowercase();
        (keys == shown || !is_foreign(&keys, &shown)) && !is_foreign(&before, &before)
    }

    /// After Backspace the word still has its tone, and `c` asks for the same
    /// one with the letters typed again: `tiếng⌫⌫ngs`. It does not take the
    /// tone away.
    fn has_that_tone(&self, c: char) -> bool {
        let Some(at) = self.toned_at.filter(|at| *at < self.raw.len()) else {
            return false;
        };
        let is_tone = |c: &char| {
            if self.ctx.method == Method::Vni {
                matches!(c, '0'..='5')
            } else {
                matches!(c.to_ascii_lowercase(), 's' | 'f' | 'r' | 'x' | 'j' | 'z')
            }
        };
        let keys: String = self.raw.iter().chain([&c]).collect();
        !self.frozen
            && self.raw[at - 1].eq_ignore_ascii_case(&c)
            && !self.raw[at..].iter().any(is_tone)
            && self
                .rendered_word()
                .chars()
                .any(|c| split_tone(c).is_some())
            && !dict::is_english(&keys.to_lowercase())
    }

    /// Where the word would start that Backspace re-opens, if it can.
    fn reopen_start(&self, last: &LastCommit) -> Option<usize> {
        if self.ctx.password
            || self.ctx.mode == Mode::E
            || self.cursor != self.word_start
            || last.boundary_at + 1 != self.cursor
            || last.boundary_at < last.visible.len()
        {
            return None;
        }
        let start = last.boundary_at - last.visible.len();
        (self.doc[start..last.boundary_at] == last.visible[..]).then_some(start)
    }

    /// The word Backspace would re-open now, with the boundary after it.
    pub fn reopens(&self) -> Option<String> {
        let start = self.reopen_start(self.last_commit.as_ref()?)?;
        Some(self.doc[start..self.cursor].iter().collect())
    }

    /// The word just finished, with the space or sign after it, if Esc
    /// can still put its keys back: what stands there and what will.
    pub fn takes_back(&self) -> Option<Revision> {
        self.taken_back(self.last_commit.as_ref()?)
    }

    fn taken_back(&self, last: &LastCommit) -> Option<Revision> {
        let len = last.visible.len();
        let boundary = *self.doc.get(last.boundary_at)?;
        let intact = self.ctx.esc_restore
            && !self.ctx.password
            && self.cursor == self.word_start
            && last.boundary_at + 1 == self.cursor
            && last.boundary_at >= len
            && self.doc[last.boundary_at - len..last.boundary_at] == last.visible[..];
        // A capital alone is no reason to keep Esc from the host.
        let lower = |word: &[char]| word.iter().collect::<String>().to_lowercase();
        let changed = lower(&last.raw) != lower(&last.visible);
        if !intact || matches!(boundary, '\r' | '\t') || !changed {
            return None;
        }
        let with = |word: &[char]| word.iter().chain([&boundary]).collect();
        Some(Revision {
            before: with(&last.visible),
            after: with(&last.raw),
        })
    }

    /// Would Esc change the current word, or the one just finished? If
    /// not, the key is for the host.
    pub fn esc_restores(&self) -> bool {
        if self.takes_back().is_some() {
            return true;
        }
        let raw: String = self.raw.iter().collect();
        self.ctx.esc_restore
            && !raw.is_empty()
            && !self.frozen
            && (self.with_capital(self.rendered_word()) != raw || self.shortcut_for(&raw).is_some())
    }

    /// The part of the last edit that lies before the current word.
    pub fn take_revision(&mut self) -> Option<Revision> {
        self.revision.take()
    }

    /// The word being committed was settled with nothing before to go by.
    /// Is it probably the other language if the next word is?
    fn doubt_at_break(&self, before: Option<Lang>, shown: &str) -> Option<Doubt> {
        let guess = self.ctx.dictionary && self.ctx.correct_previous && !self.ruled;
        if !guess || before.is_some() {
            return None;
        }
        let keys: String = self.raw.iter().collect();
        let lower = keys.to_lowercase();
        let as_typed = shown == self.with_capital(keys.clone());
        let (other, other_lang) = match self.previous? {
            // V mode is Vietnamese first and never goes back to English.
            Lang::Vi
                if self.ctx.mode == Mode::Ev
                    && !as_typed
                    && dict::is_english_before_english(&lower) =>
            {
                (keys, Lang::En)
            }
            Lang::En if as_typed && dict::is_vietnamese_before_vietnamese(&lower) => {
                (self.rendered_word_at(true), Lang::Vi)
            }
            _ => return None,
        };
        let other = self.with_capital(other);
        (other != shown).then(|| Doubt {
            start: self.word_start,
            shown: shown.to_string(),
            other,
            other_lang,
        })
    }

    /// The doubt ends unsettled: a word kept as English counts as English
    /// for the words after it.
    fn drop_doubt(&mut self) {
        if let Some(doubt) = self.doubt.take() {
            if doubt.other_lang == Lang::Vi && self.previous.is_none() {
                self.previous = Some(Lang::En);
            }
        }
    }

    /// The word being committed is in the other language: change the
    /// doubtful word before it.
    fn revise(&mut self, doubt: &Doubt) -> Option<Revision> {
        let end = doubt.start + doubt.shown.chars().count();
        // One space between the two words, and the text still as it was.
        let intact = self.previous == Some(doubt.other_lang)
            && end + 1 == self.word_start
            && self.doc[end] == ' '
            && self.doc[doubt.start..end]
                .iter()
                .copied()
                .eq(doubt.shown.chars());
        let word: String = self.doc[self.word_start..self.cursor].iter().collect();
        if !intact || dict::is_borrowed_before(&doubt.shown.to_lowercase(), &word.to_lowercase()) {
            return None;
        }
        let old_len = end - doubt.start;
        let new_len = doubt.other.chars().count();
        self.doc.splice(doubt.start..end, doubt.other.chars());
        self.word_start = self.word_start - old_len + new_len;
        self.cursor = self.cursor - old_len + new_len;
        Some(Revision {
            before: format!("{} ", doubt.shown),
            after: format!("{} ", doubt.other),
        })
    }

    pub fn feed(&mut self, key: Key) -> Edit {
        self.revision = None;
        self.restored = None;
        if !matches!(key, Key::Char(_) | Key::Enter | Key::Tab | Key::CapsLock) {
            self.drop_doubt();
        }
        // The re-open window lasts exactly one keystroke after the
        // committing boundary (CapsLock does not touch the text).
        let last_commit = if key == Key::CapsLock {
            self.last_commit.clone()
        } else {
            self.last_commit.take()
        };
        if !matches!(key, Key::Char(_) | Key::CapsLock) {
            self.went_back = false;
        }
        match key {
            Key::CapsLock => {
                self.caps = !self.caps;
                Edit::default()
            }
            Key::Enter => self.feed_char('\r', true),
            Key::Tab => self.feed_char('\t', true),
            Key::Esc if !self.ctx.esc_restore => Edit::default(),
            Key::Esc if last_commit.is_some() && self.raw.is_empty() => {
                let last = last_commit.expect("checked above");
                let Some(back) = self.taken_back(&last) else {
                    return Edit::default();
                };
                let start = last.boundary_at - last.visible.len();
                self.doc.splice(start..self.cursor, back.after.chars());
                self.cursor = start + back.after.chars().count();
                self.word_start = self.cursor;
                self.previous = None;
                self.raw = last.raw;
                self.note_restored();
                self.raw.clear();
                Edit {
                    replace: back.before.chars().count(),
                    insert: back.after,
                    commit: true,
                }
            }
            Key::Esc => {
                self.stuck = None;
                // Esc restores the raw keys of a composed word;
                // on raw/English text it is a no-op (2.4).
                let raw_string: String = self.raw.iter().collect();
                let composed = self.rendered_word() != raw_string;
                if composed && !self.frozen {
                    self.note_restored();
                }
                if !self.raw.is_empty()
                    && (composed
                        || (self.auto_capital && !self.frozen)
                        || self.shortcut_for(&raw_string).is_some())
                {
                    self.frozen = true;
                    let (replace, insert) = self.sync_word();
                    Edit {
                        replace,
                        insert,
                        commit: false,
                    }
                } else {
                    Edit::default()
                }
            }
            Key::Back => {
                if self.cursor == 0 {
                    self.went_back = true;
                    return Edit::default();
                }
                self.previous = None;
                if let Some(edit) = self.try_reopen(last_commit) {
                    return edit;
                }
                if self.cursor > self.word_start {
                    // Delete one visible char of the current word, which
                    // goes on from there: `tieegn⌫⌫ngs` is `tiếng` (2.4).
                    let rendered = self.with_capital(self.rendered_word());
                    let mut rendered: Vec<char> = rendered.chars().collect();
                    rendered.pop();
                    let refused = self.auto_capital;
                    self.mend(rendered);
                    let (replace, insert) = self.sync_word();
                    if self.raw.is_empty() {
                        // Nothing is left of it: the next letter starts a
                        // new word, which composes again.
                        self.commit_word();
                        self.capital_refused = refused;
                    }
                    Edit {
                        replace,
                        insert,
                        commit: false,
                    }
                } else {
                    // Delete a committed char before the word.
                    self.doc.remove(self.cursor - 1);
                    self.cursor -= 1;
                    self.word_start = self.cursor;
                    self.went_back = true;
                    Edit {
                        replace: 1,
                        insert: String::new(),
                        commit: false,
                    }
                }
            }
            Key::Left => {
                self.previous = None;
                self.commit_word();
                if self.cursor > 0 {
                    self.cursor -= 1;
                }
                self.word_start = self.cursor;
                Edit {
                    replace: 0,
                    insert: String::new(),
                    commit: true,
                }
            }
            Key::Right => {
                self.previous = None;
                self.commit_word();
                if self.cursor < self.doc.len() {
                    self.cursor += 1;
                }
                self.word_start = self.cursor;
                Edit {
                    replace: 0,
                    insert: String::new(),
                    commit: true,
                }
            }
            Key::Char(c) => {
                let c = if self.caps && c.is_ascii_alphabetic() {
                    c.to_ascii_uppercase()
                } else {
                    c
                };
                self.feed_char(c, false)
            }
        }
    }

    fn feed_char(&mut self, c: char, force_boundary: bool) -> Edit {
        if let Some((before, now)) = self.retouch(c) {
            return Edit {
                replace: before.chars().count(),
                insert: now,
                commit: false,
            };
        }
        self.went_back = false;
        let expansion = self.macro_expansion(c);
        if force_boundary || is_boundary(c) || expansion.is_some() {
            if let Some((before, to)) = self.split_shortcut(c).filter(|_| expansion.is_none()) {
                let old_len = self.cursor - self.word_start + before.chars().count();
                let start = self.cursor - old_len;
                let new: Vec<char> = to.chars().chain([c]).collect();
                self.doc.splice(start..self.cursor, new.iter().copied());
                self.cursor = start + new.len();
                self.commit_word();
                self.previous = None;
                self.drop_doubt();
                self.revision = Some(Revision {
                    before,
                    after: to.clone(),
                });
                return Edit {
                    replace: old_len,
                    insert: format!("{to}{c}"),
                    commit: true,
                };
            }
            if let Some(expanded) = expansion {
                let old_len = self.cursor - self.word_start;
                let chars: Vec<char> = expanded.chars().collect();
                self.doc
                    .splice(self.word_start..self.cursor, chars.iter().copied());
                self.cursor = self.word_start + chars.len();
                self.commit_word();
                self.doc.insert(self.cursor, c);
                self.cursor += 1;
                self.word_start = self.cursor;
                return Edit {
                    replace: old_len,
                    insert: format!("{expanded}{c}"),
                    commit: true,
                };
            }
            let kept = if self.frozen {
                Vec::new()
            } else {
                self.raw.clone()
            };
            let word_raw = if self.mended {
                Vec::new()
            } else {
                kept.clone()
            };
            // `hasn't`: an apostrophe is a boundary but not a word end.
            let typed = !word_raw.is_empty();
            if typed && self.doubt.is_some() {
                // `this pair`: a word that is hardly ever Vietnamese there.
                let keys: String = word_raw.iter().collect();
                if dict::is_english_before_english(&keys.to_lowercase()) {
                    self.drop_doubt();
                }
            }
            let before = self.previous;
            let (mut replace, mut insert) = if c == '\'' {
                self.sync_word_before_apostrophe()
            } else {
                self.sync_word_at(true)
            };
            let new_doubt = (typed && c == ' ')
                .then(|| self.doubt_at_break(before, &insert))
                .flatten();
            if let Some(doubt) = self.doubt.clone().filter(|_| typed) {
                self.revision = self.revise(&doubt);
            }
            self.drop_doubt();
            if new_doubt.is_some() {
                // A guess tells the next word nothing.
                self.previous = None;
                self.doubt = new_doubt;
            }
            if matches!(c, '.' | '!' | '?' | ':' | ';' | '\r') {
                self.previous = None;
            }
            let visible: Vec<char> = insert.chars().collect();
            let capital = self.auto_capital;
            self.commit_word();
            self.doc.insert(self.cursor, c);
            if !kept.is_empty() {
                self.last_commit = Some(LastCommit {
                    raw: kept,
                    visible,
                    boundary_at: self.cursor,
                    capital,
                });
            }
            self.cursor += 1;
            self.word_start = self.cursor;
            insert.push(c);
            if let Some(revision) = &self.revision {
                replace += revision.before.chars().count();
                insert.insert_str(0, &revision.after);
            }
            return Edit {
                replace,
                insert,
                commit: true,
            };
        }
        if c.is_ascii_digit() && !self.raw.is_empty() && self.ctx.method != Method::Vni {
            let raw_string: String = self.raw.iter().collect();
            if self.rendered_word() != raw_string {
                // Digit after a composed word commits it; the digit
                // is literal and starts fresh (tiếng1, má2).
                let (replace, mut insert) = self.sync_word();
                self.commit_word();
                self.doc.insert(self.cursor, c);
                self.cursor += 1;
                self.word_start = self.cursor;
                insert.push(c);
                return Edit {
                    replace,
                    insert,
                    commit: true,
                };
            }
        }
        // Digits and signs before the first letter are not a word start.
        if self.raw.is_empty() {
            self.auto_capital = self.ctx.sentence_caps
                && self.ctx.mode != Mode::E
                && !self.ctx.password
                && !self.capital_refused
                && c.is_lowercase()
                && self.at_sentence_start();
        }
        if let Some(Stuck::Longer(keys)) = self.stuck.take_if(|s| *s != Stuck::Shorter) {
            self.raw = keys;
            self.frozen = false;
            self.mended = true;
        }
        if self.has_that_tone(c) {
            // Pressed once more, the key takes the tone back as always.
            self.toned_at = None;
            return Edit::default();
        }
        self.raw.push(c);
        let (replace, insert) = self.sync_word();
        Edit {
            replace,
            insert,
            commit: false,
        }
    }

    /// Feed one corpus key token: a single char, or a special token
    /// such as `{BACK}`, `{ESC}`, `{ENTER}`, `{TAB}`, `{LEFT}`,
    /// `{CAPSLOCK}` (corpus case format).
    pub fn feed_token(&mut self, token: &str) -> Edit {
        match token {
            "{BACK}" => self.feed(Key::Back),
            "{ESC}" | "<esc>" => self.feed(Key::Esc),
            "{ENTER}" => self.feed(Key::Enter),
            "{TAB}" => self.feed(Key::Tab),
            "{LEFT}" => self.feed(Key::Left),
            "{RIGHT}" => self.feed(Key::Right),
            "{CAPSLOCK}" => self.feed(Key::CapsLock),
            _ => {
                let mut edit = Edit::default();
                for c in token.chars() {
                    edit = self.feed(Key::Char(c));
                }
                edit
            }
        }
    }
}

/// Convenience for the corpus runner: run a whole key sequence in a
/// fresh engine and return the produced text.
pub fn replay(ctx: Context, keys: &[String]) -> String {
    let mut engine = Engine::new(ctx);
    for k in keys {
        engine.feed_token(k);
    }
    engine.text()
}
