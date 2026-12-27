//! Keys that overlap in fast typing (spec.md 2.1), and words that a
//! Vietnamese sentence borrows (spec.md 4.2).

use easykey_engine::{Context, Engine, Key, Method, Mode};

/// `<` stands for Backspace.
fn typed_with(method: Method, mode: Mode, keys: &str) -> String {
    let mut engine = Engine::new(Context {
        method,
        mode,
        dictionary: true,
        ..Context::default()
    });
    for c in keys.chars() {
        engine.feed(match c {
            '<' => Key::Back,
            c => Key::Char(c),
        });
    }
    engine.text()
}

fn typed(mode: Mode, keys: &str) -> String {
    typed_with(Method::Telex, mode, keys)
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

#[test]
fn a_word_goes_on_after_backspace() {
    for mode in [Mode::V, Mode::Ev] {
        check(
            mode,
            &[
                // On the way the tone stands where no keys would put it.
                ("toans<", "toá"),
                ("toans<n ", "toán "),
                ("toans<i ", "toái "),
                ("Toans<<ans ", "Toán "),
                ("hoatj<<<uyeenf ", "huyền "),
                // What was left of the first word was no syllable.
                ("coffee<<<<<heets ", "chết "),
                ("himself<<<<<eenr ", "hiển "),
                ("row<order ", "rorder "),
                ("row<<<order ", "order "),
            ],
        );
    }
    // After Esc the rest stays without marks.
    let mut engine = Engine::new(Context {
        dictionary: true,
        ..Context::default()
    });
    for key in "toans".chars().map(Key::Char) {
        engine.feed(key);
    }
    for key in [Key::Esc, Key::Back, Key::Char('s')] {
        engine.feed(key);
    }
    assert_eq!(engine.text(), "toans");
}

#[test]
fn the_last_tone_key_counts() {
    for mode in [Mode::V, Mode::Ev] {
        check(
            mode,
            &[
                ("masf", "mà"),
                ("toansf ", "toàn "),
                ("vieetjs ", "viết "),
                ("MASFR ", "MẢ "),
                // The same key twice still takes the tone back.
                ("masff ", "masff "),
                ("cars ", "cars "),
                ("vars ", "vars "),
            ],
        );
    }
}

#[test]
fn a_doubled_letter_of_an_english_word_stays() {
    for mode in [Mode::V, Mode::Ev] {
        check(
            mode,
            &[
                ("tooi loss ", "tôi loss "),
                ("less ", "less "),
                ("mass ", "mass "),
                ("pass ", "pass "),
            ],
        );
    }
    check(Mode::V, &[("iss ", "is ")]);
}

#[test]
fn a_vni_digit_may_come_after_its_syllable() {
    for (keys, want) in [
        ("tieng6", "tiêng"),
        ("tieng61 ", "tiếng "),
        ("tieng16 ", "tiếng "),
        ("viet65 ", "việt "),
        ("nguoi72 ", "người "),
        ("duong972 ", "đường "),
        ("mua7 ", "mưa "),
        ("luu7 ", "lưu "),
        ("hoac85 ", "hoặc "),
        ("doan92 ", "đoàn "),
        ("DUONG972 ", "ĐƯỜNG "),
        // The same digit again takes it back.
        ("tieng66 ", "tieng6 "),
        ("win7 ", "win7 "),
        ("iphone8 ", "iphone8 "),
        ("office365 ", "office365 "),
        ("mp3 ", "mp3 "),
        ("viet6 ", "viet6 "),
    ] {
        for mode in [Mode::V, Mode::Ev] {
            assert_eq!(typed_with(Method::Vni, mode, keys), want, "{keys:?}");
        }
    }
}

#[test]
fn a_tone_typed_again_after_backspace_stays() {
    for mode in [Mode::V, Mode::Ev] {
        check(
            mode,
            &[
                ("dieeux<ux ", "diễu "),
                ("truwowngf<<ngf ", "trường "),
                ("lais <<is ", "lái "),
                // Once more takes it back, as always.
                ("dieeux<uxx ", "diêux "),
                // Without letters in between too.
                ("lais<s ", "las "),
                ("bast<is ", "basis "),
                // A word finished some time ago goes on too.
                ("chaof banj<<<<<os ", "cháo "),
                ("chaof banj<<<<<<aof ", "chào "),
            ],
        );
    }
    assert_eq!(typed_with(Method::Vni, Mode::Ev, "die6u4<u4 "), "diễu ");
}
