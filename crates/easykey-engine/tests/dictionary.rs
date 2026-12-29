//! Bundled dictionaries at the word break (spec.md section 4.2).

use easykey_engine::{Context, Engine, Key, Method, Mode};

/// V mode with the dictionaries on.
fn tsf() -> Context {
    Context {
        dictionary: true,
        ..Context::default()
    }
}

fn typed(mode: Mode, keys: &str) -> String {
    typed_with(Context { mode, ..tsf() }, keys)
}

fn typed_with(ctx: Context, keys: &str) -> String {
    let mut engine = Engine::new(ctx);
    for c in keys.chars() {
        engine.feed(if c == '\u{8}' {
            Key::Back
        } else {
            Key::Char(c)
        });
    }
    engine.text()
}

#[test]
fn syllables_the_letter_rules_had_to_refuse() {
    for (keys, text) in [
        ("casc phast nafy casi ", "các phát này cái "),
        ("Casc PHAST ", "Các PHÁT "),
        ("bans hangf ", "bán hàng "),
        ("ddawsk lawsk ", "đắk lắk "),
        ("thuowr Thuowr ", "thuở Thuở "),
    ] {
        assert_eq!(typed(Mode::V, keys), text);
    }
}

#[test]
fn what_is_not_a_syllable_goes_back_to_the_keys() {
    for word in [
        "wow", "mask", "aeus", "aeos", "uaes", "status", "windows", "boost", "chasm",
    ] {
        let keys = format!("{word} ");
        assert_eq!(typed(Mode::V, &keys), keys);
        assert_eq!(typed(Mode::Ev, &keys), keys);
    }
}

#[test]
fn a_w_after_au_or_eu_belongs_to_the_vowel_before() {
    for (keys, text) in [
        ("cauw dauwf Tauw ", "câu dầu Tâu "),
        ("neeuw keuwf ", "nêu kều "),
        ("cauww ", "câu "),
        ("muwu huouw ", "mưu hươu "),
    ] {
        assert_eq!(typed(Mode::V, keys), text);
        assert_eq!(typed(Mode::Ev, keys), text);
    }
}

#[test]
fn a_w_that_is_no_vowel_stays() {
    let words = "www.google.com wwe qwen qwerty ";
    assert_eq!(typed(Mode::V, words), words);
    assert_eq!(typed(Mode::Ev, words), words);
    assert_eq!(typed(Mode::V, "ww "), "w ");
    assert_eq!(typed(Mode::V, "quowr uow "), "quở ươ ");
}

#[test]
fn names_from_the_central_highlands() {
    for (keys, text) in [
        ("DDak Pow ", "Đak Pơ "),
        ("DDawk Peks ", "Đăk Pék "),
        ("Ea Roosk ", "Ea Rốk "),
        ("DDawks Sawks ", "Đắk Sắk "),
    ] {
        assert_eq!(typed(Mode::V, keys), text);
        assert_eq!(typed(Mode::Ev, keys), text);
    }
    // An English word is no name, and huyền never stands before a stop.
    for word in ["desk ", "book ", "hawk ", "risks ", "pekf ", "aak "] {
        assert_eq!(typed(Mode::V, word), word);
    }
}

#[test]
fn borrowed_words_after_a_vietnamese_one() {
    for (keys, text) in [
        ("tuyeesn bus ", "tuyến bus "),
        ("cho bus ", "cho bú "),
        ("bieets how to ", "biết how to "),
        ("caif now ", "cài nơ "),
        ("baif test ", "bài test "),
        ("chieecs boats ", "chiếc boats "),
        ("nhieeuf trees ", "nhiều trees "),
        ("ddax seen ", "đã seen "),
        ("oosc seen ", "ốc sên "),
        ("nguwowif cux laf ex ", "người cũ là ex "),
        ("masy pos ", "máy pos "),
    ] {
        assert_eq!(typed(Mode::Ev, keys), text);
    }
}

#[test]
fn the_makes_the_next_word_english() {
    assert_eq!(typed(Mode::Ev, "the moms are here "), "the moms are here ");
    assert_eq!(typed(Mode::V, "the cast "), "the cast ");
}

#[test]
fn ev_mode_knows_english_without_the_spelling_check() {
    let text = |keys: &str| {
        let mut engine = Engine::new(Context {
            mode: Mode::Ev,
            dictionary: true,
            smart_typing: false,
            ..Context::default()
        });
        keys.chars().for_each(|c| {
            engine.feed(Key::Char(c));
        });
        engine.text()
    };
    assert_eq!(text("tooi fix bug deepseek "), "tôi fix bug deepseek ");
    assert_eq!(text("tieengs warning "), "tiếng warning ");
}

#[test]
fn vni_horn_after_qu() {
    let mut engine = Engine::new(Context {
        method: Method::Vni,
        dictionary: true,
        ..Context::default()
    });
    "quo7 quo73 thuo73 d9ak ".chars().for_each(|c| {
        engine.feed(Key::Char(c));
    });
    assert_eq!(engine.text(), "quơ quở thuở đak ");
}

#[test]
fn english_words_with_a_tone_letter_inside_keep_their_order() {
    let words = "also because every system service party early support ";
    assert_eq!(typed(Mode::V, words), words);
    assert_eq!(typed(Mode::Ev, words), words);
}

#[test]
fn shorthand_without_a_vowel_stays() {
    assert_eq!(typed(Mode::V, "ddc ddt "), "đc đt ");
}

#[test]
fn cancelled_tone_stays_cancelled() {
    for (keys, text) in [("iss off ", "is of "), ("class boss ", "class boss ")] {
        assert_eq!(typed(Mode::V, keys), text);
    }
    assert_eq!(typed(Mode::Ev, "off less "), "off less ");
}

#[test]
fn the_word_before_settles_a_pair() {
    for mode in [Mode::V, Mode::Ev] {
        assert_eq!(typed(mode, "bánh test "), "bánh tét ");
        assert_eq!(typed(mode, "banhs test "), "bánh tét ");
        assert_eq!(typed(mode, "software test "), "software test ");
        // A new sentence starts without a language.
        assert_eq!(typed(mode, "banhs. test "), "bánh. test ");
    }
}

#[test]
fn a_pair_without_a_word_before_follows_the_reviewed_list() {
    assert_eq!(typed(Mode::V, "test "), "test ");
    assert_eq!(typed(Mode::V, "cast "), "cát ");
    assert_eq!(typed(Mode::Ev, "cast "), "cast ");
    assert_eq!(typed(Mode::V, "as "), "á ");
    assert_eq!(typed(Mode::Ev, "as "), "á ");
    assert_eq!(typed(Mode::Ev, "this is "), "this is ");
}

#[test]
fn a_tone_typed_last_is_kept_after_an_english_word_in_v_mode() {
    assert_eq!(typed(Mode::V, "software car "), "software cả ");
    assert_eq!(typed(Mode::Ev, "software car "), "software car ");
}

#[test]
fn english_mode_password_and_smart_typing_off_skip_the_dictionary() {
    assert_eq!(typed(Mode::E, "casc "), "casc ");
    let base = Context {
        dictionary: true,
        ..Context::default()
    };
    let password = Context {
        password: true,
        ..base
    };
    assert_eq!(typed_with(password, "casc "), "casc ");
    let plain = Context {
        smart_typing: false,
        ..base
    };
    let without = Context {
        dictionary: false,
        ..plain
    };
    assert_eq!(typed_with(plain, "mask "), typed_with(without, "mask "));
}

#[test]
fn vni_checks_syllables_but_never_english() {
    let vni = Context {
        method: Method::Vni,
        dictionary: true,
        ..Context::default()
    };
    assert_eq!(typed_with(vni, "tie61ng Vie65t "), "tiếng Việt ");
    assert_eq!(typed_with(vni, "a1b "), "a1b ");
}

#[test]
fn off_by_default() {
    assert_eq!(typed_with(Context::default(), "casc "), "casc ");
}

#[test]
fn an_english_word_gives_the_doubtful_word_before_its_keys_back() {
    let ev = Context {
        mode: Mode::Ev,
        ..tsf()
    };
    for (keys, text) in [
        ("as ", "á "),
        ("as far as ", "as far as "),
        ("As is the ", "As is the "),
        ("hair dryer ", "hair dryer "),
        ("choir as ", "choir as "),
        // Vietnamese after it, or nothing clear: the guess stands.
        ("as nhaf ", "á nhà "),
        // These readings do stand before English words.
        ("sex check ", "sẽ check "),
        ("teen file ", "tên file "),
        // Not next to each other any more.
        ("as. The ", "á. The "),
        ("as, the ", "á, the "),
        ("as  the ", "á  the "),
        ("as \u{8} the ", "á the "),
    ] {
        assert_eq!(typed_with(ev, keys), text, "{keys:?}");
    }
    // V mode is Vietnamese first and never goes back.
    assert_eq!(typed_with(tsf(), "as far "), "á far ");
}

#[test]
fn a_revision_is_reported_apart_and_counted_in_the_edit() {
    let mut engine = Engine::new(Context {
        mode: Mode::Ev,
        ..tsf()
    });
    let mut shown = String::new();
    for c in "as far ".chars() {
        let edit = engine.feed(Key::Char(c));
        let keep = shown.chars().count() - edit.replace;
        shown = shown.chars().take(keep).collect::<String>() + &edit.insert;
    }
    assert_eq!(shown, "as far ");
    let revision = engine.take_revision().unwrap();
    assert_eq!((&*revision.before, &*revision.after), ("á ", "as "));
    engine.feed(Key::Char('a'));
    assert!(engine.take_revision().is_none());
}

#[test]
fn a_vietnamese_word_corrects_the_english_guess_before_it() {
    let ev = Context {
        mode: Mode::Ev,
        ..tsf()
    };
    for (keys, text) in [
        ("its ", "its "),
        ("its khi ", "\u{ed}t khi "),
        ("Its cos ", "\u{cd}t c\u{f3} "),
        ("own trowif ", "\u{1a1}n tr\u{1edd}i "),
        ("this sinh ", "th\u{ed} sinh "),
        ("has mieengj ", "h\u{e1} mi\u{1ec7}ng "),
        // English after it, or nothing clear: the guess stands, and the
        // word still counts as English further on.
        ("its own ", "its own "),
        ("this as ", "this as "),
        ("this pair as ", "this pair as "),
        ("has to as ", "has to as "),
        ("how  as ", "how  as "),
        // Borrowed words stay.
        ("list nayf ", "list n\u{e0}y "),
        ("mix ddoof ", "mix \u{111}\u{1ed3} "),
        // Not next to each other any more.
        ("its. Khi ", "its. Khi "),
        ("its, khi ", "its, khi "),
    ] {
        assert_eq!(typed_with(ev, keys), text, "{keys:?}");
    }
    assert_eq!(typed_with(tsf(), "last nuwax "), "l\u{e1}t n\u{1eef}a ");
}

#[test]
fn a_word_goes_on_after_backspace() {
    let typed = |method, keys: &str| {
        let mut engine = Engine::new(Context {
            method,
            dictionary: true,
            ..Context::default()
        });
        for c in keys.chars() {
            engine.feed(if c == '<' { Key::Back } else { Key::Char(c) });
        }
        engine.text()
    };
    for (keys, expected) in [
        ("vieets<<<eets ", "vết "),
        ("vieejt<t ", "việt "),
        ("tieegn<<ngs ", "tiếng "),
        ("tieengs<<nf ", "tiền "),
        ("tieengs<", "tiến"),
        ("dduwocwj<<owcj ", "được "),
        ("nguwoi<<owif ", "người "),
        ("Ddaajy<t ", "Đật "),
        ("chaof<<af ", "chà "),
        ("toans<n ", "toán "),
        ("tesst<t ", "test "),
        ("khoong<< ", "khô "),
    ] {
        assert_eq!(typed(Method::Telex, keys), expected, "{keys}");
    }
    assert_eq!(typed(Method::Vni, "vie65n<t "), "việt ");
    assert_eq!(typed(Method::Vni, "d9uo7c5<<o7c5 "), "được ");
}

#[test]
fn v_mode_reads_theme_as_vietnamese_after_borrowed_words_too() {
    for (keys, want) in [
        ("theme ", "thêm "),
        ("test theme ", "test thêm "),
        ("minhf add theme ddi ", "mình add thêm đi "),
        ("check theme cais nayf ", "check thêm cái này "),
        ("add Theme ", "add Theme "),
        ("dark theme ", "dark theme "),
        ("change theme ", "change theme "),
        ("ddoori theme ", "đổi theme "),
        ("please update theme ", "please update theme "),
    ] {
        assert_eq!(typed(Mode::V, keys), want, "{keys}");
    }
}

#[test]
fn theme_is_read_by_the_words_around_it_in_ev_mode() {
    for (keys, want) in [
        ("theme vaof ", "thêm vào "),
        ("ko theme ", "ko thêm "),
        ("em theme ", "em thêm "),
        ("dark theme ", "dark theme "),
        ("add theme ", "add theme "),
        ("ddoori theme ", "đổi theme "),
    ] {
        assert_eq!(typed(Mode::Ev, keys), want, "{keys}");
    }
}

#[test]
fn an_english_word_before_an_apostrophe_shows_its_keys() {
    for word in [
        "didn't", "won't", "wasn't", "we're", "what's", "What's", "who's", "how's", "women's",
        "market's", "week's", "hasn't", "it's",
    ] {
        for mode in [Mode::V, Mode::Ev] {
            assert_eq!(typed(mode, word), word);
            let keys = format!("i think {word} file ");
            assert_eq!(typed(mode, &keys), keys);
        }
    }
    assert_eq!(typed(Mode::V, "there's "), "there's ");
    // Backspace over the apostrophe opens the word again.
    assert_eq!(typed(Mode::Ev, "won'\u{8}'t "), "won't ");
}

#[test]
fn a_vietnamese_quotation_keeps_its_last_word() {
    for (keys, text) in [
        ("tuwf 'laf' ", "từ 'là' "),
        ("noi 'cos there' ", "noi 'có thể' "),
        ("chuwx 'ddc' ", "chữ 'đc' "),
    ] {
        assert_eq!(typed(Mode::V, keys), text);
    }
}

#[test]
fn a_word_after_a_slash_is_a_command() {
    for mode in [Mode::V, Mode::Ev] {
        for keys in ["/gif ", "/theme ", "ok /docs "] {
            assert_eq!(typed(mode, keys), keys);
        }
        assert_eq!(typed(mode, "vaf/hoawcj cos /khoong "), "và/hoặc có /không ");
    }
}

#[test]
fn letters_are_never_moved_in_a_name() {
    for word in ["Haskell", "Yorkers", "Markus", "Herzog"] {
        let keys = format!("{word} ");
        assert_eq!(typed(Mode::V, &keys), keys);
        assert_eq!(typed(Mode::Ev, &keys), keys);
    }
    // A doubled key still takes its mark back.
    assert_eq!(typed(Mode::V, "banff tetss "), "banf tets ");
}

#[test]
fn abbreviations_known_from_vietnamese_texts() {
    for mode in [Mode::V, Mode::Ev] {
        assert_eq!(typed(mode, "owr USA caanf asap "), "ở USA cần asap ");
        assert_eq!(typed(mode, "luas usa "), "lúa úa ");
        assert_eq!(typed(mode, "git diff "), "git diff ");
    }
}
