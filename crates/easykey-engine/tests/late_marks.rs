//! Keys that overlap in fast typing (spec.md 2.1), and words that a
//! Vietnamese sentence borrows (spec.md 4.2).

use easykey_engine::{Context, Engine, Key, Mode};

fn typed(mode: Mode, keys: &str) -> String {
    let mut engine = Engine::new(Context {
        mode,
        dictionary: true,
        ..Context::default()
    });
    for c in keys.chars() {
        engine.feed(Key::Char(c));
    }
    engine.text()
}

fn check(mode: Mode, cases: &[(&str, &str)]) {
    for (keys, want) in cases {
        assert_eq!(typed(mode, keys), *want, "{keys:?} in {mode:?}");
    }
}

#[test]
fn a_mark_key_may_come_after_its_syllable() {
    for mode in [Mode::V, Mode::Ev] {
        check(
            mode,
            &[
                ("hauaf ", "hầu "),
                ("thayas ", "thấy "),
                ("loixo ", "lỗi "),
                ("chamaj ", "chậm "),
                ("dodoj ", "độ "),
                ("vietej ", "việt "),
                ("vietje ", "việt "),
                ("tieseng ", "tiếng "),
                ("nguoiwf ", "người "),
                ("dduongwf ", "đường "),
                ("duongdwf ", "đường "),
                ("muaw ", "mưa "),
                ("guiwr ", "gửi "),
                ("dungsd ", "đúng "),
                ("Khongo ", "Không "),
                ("CHAMAJ ", "CHẬM "),
                // At once, not only at the word break.
                ("hauaf", "hầu"),
                ("chama", "châm"),
                // The same key again takes it back.
                ("hauaa ", "haua "),
            ],
        );
    }
}

#[test]
fn english_words_stay() {
    for mode in [Mode::V, Mode::Ev] {
        check(
            mode,
            &[
                ("data ", "data "),
                ("banana ", "banana "),
                ("baats reset ", "bất reset "),
                ("ddooir theme ", "đổi theme "),
                ("xem manga ", "xem manga "),
                ("thanhf Maya ", "thành Maya "),
                ("what did ", "what did "),
            ],
        );
    }
}

#[test]
fn some_of_them_are_vietnamese_in_a_vietnamese_sentence() {
    for mode in [Mode::V, Mode::Ev] {
        check(
            mode,
            &[
                ("cos there ", "có thể "),
                ("nhuw these ", "như thế "),
                ("tooi did ", "tôi đi "),
                ("lafm theme ", "làm thêm "),
            ],
        );
    }
    // With nothing before it the mode decides.
    check(
        Mode::V,
        &[
            ("did ", "đi "),
            ("theme ", "thêm "),
            ("Theme ", "Thêm "),
            ("these ", "thế "),
            ("there ", "thể "),
            ("change theme ", "change theme "),
            // At once as well.
            ("theme", "thêm"),
            ("themes ", "themes "),
            ("therefore ", "therefore "),
        ],
    );
    check(
        Mode::Ev,
        &[
            ("did ", "did "),
            ("theme ", "theme "),
            ("theme", "theme"),
            ("these ", "these "),
            ("there ", "there "),
        ],
    );
}

#[test]
fn a_borrowed_word_stays_english() {
    for mode in [Mode::V, Mode::Ev] {
        check(
            mode,
            &[
                ("baif test ", "bài test "),
                ("baif test nayf ", "bài test này "),
                ("banhs test ", "bánh tét "),
                ("cais list ", "cái list "),
                ("hai list ", "hai lít "),
                ("xin visa ", "xin visa "),
                // Typed with the tone last it is what it says.
                ("baif tets ", "bài tét "),
            ],
        );
    }
    check(
        Mode::Ev,
        &[
            ("maays taxi ", "mấy taxi "),
            ("cais box ", "cái box "),
            ("chawngr box ", "chẳng bõ "),
        ],
    );
}
