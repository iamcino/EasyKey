//! Typing options of spec.md 2.4 and 3.4: abbreviated consonants, a capital
//! at a sentence start, shortcuts that follow the capitals, Esc.

use easykey_engine::{Context, Engine, Key, Mode};

/// `<` Backspace, `~` Esc, `\n` Enter. A `|` in the result is an Esc that
/// EasyKey leaves to the host.
fn typed(ctx: Context, keys: &str) -> String {
    let mut engine = Engine::new(ctx);
    engine.set_shortcuts(vec![
        ("ko".to_string(), "không".to_string()),
        ("vn".to_string(), "Việt Nam".to_string()),
    ]);
    let mut host = String::new();
    for c in keys.chars() {
        let key = match c {
            '<' => Key::Back,
            '~' => Key::Esc,
            '\n' => Key::Enter,
            c => Key::Char(c),
        };
        if key == Key::Esc && !engine.esc_restores() {
            host.push('|');
        }
        engine.feed(key);
    }
    engine.text().replace('\r', "\n") + &host
}

fn check(ctx: Context, cases: &[(&str, &str)]) {
    for (keys, text) in cases {
        assert_eq!(typed(ctx, keys), *text, "{keys:?} in {:?}", ctx.mode);
    }
}

fn base(mode: Mode) -> Context {
    Context {
        mode,
        dictionary: true,
        ..Context::default()
    }
}

#[test]
fn doubled_consonants() {
    for mode in [Mode::V, Mode::Ev] {
        let ctx = Context {
            quick_typing: true,
            ..base(mode)
        };
        check(
            ctx,
            &[
                ("cca", "cha"),
                ("cca ", "cha "),
                ("ggos ", "gió "),
                ("ggif ", "gì "),
                ("nnaf ", "ngà "),
                ("qqas ", "quá "),
                ("lonn ", "long "),
                ("lonnf ", "lòng "),
                ("sasnn ", "sáng "),
                ("Cca CCA cCa ", "Cha CHA cHa "),
                ("nn<a ", "na "),
                ("cca~", "cca"),
                // Not a syllable, or an English word.
                ("cc ccc uu ", "cc ccc uu "),
                (
                    "accept running happy inn egg ",
                    "accept running happy inn egg ",
                ),
            ],
        );
        check(base(mode), &[("cca lonn ", "cca lonn ")]);
    }
}

#[test]
fn one_key_for_a_first_consonant() {
    let on = |mode| Context {
        first_consonants: true,
        ..base(mode)
    };
    for mode in [Mode::V, Mode::Ev] {
        check(
            on(mode),
            &[
                ("fa ", "pha "),
                ("Fuwowng FUWOWNG ", "Phương PHƯƠNG "),
                ("jaf jif ", "già gì "),
                ("wa waf ", "qua quà "),
                ("w f j ", "ư f j "),
                ("file win job ok ", "file win job ok "),
            ],
        );
    }
    // Two readings: V is Vietnamese first, EV goes by the word before.
    check(on(Mode::V), &[("fair ", "phải ")]);
    check(on(Mode::Ev), &[("fair ", "fair ")]);
    check(on(Mode::Ev), &[("khoong fair ", "không phải ")]);
}

#[test]
fn one_key_for_a_last_consonant() {
    for mode in [Mode::V, Mode::Ev] {
        let ctx = Context {
            last_consonants: true,
            ..base(mode)
        };
        check(
            ctx,
            &[
                ("dag dagf ", "dang dàng "),
                ("nhah thafh ", "nhanh thành "),
                ("sasch khask ", "sách khách "),
                ("DAG Nhah ", "DANG Nhanh "),
                ("dang sachs ddawks ", "dang sách đắk "),
                ("dog big book ok oh ", "dog big book ok oh "),
            ],
        );
    }
}

#[test]
fn a_capital_starts_a_sentence() {
    let on = |mode| Context {
        sentence_caps: true,
        ..base(mode)
    };
    for mode in [Mode::V, Mode::Ev] {
        check(
            on(mode),
            &[
                ("xin. chaof ", "xin. Chào "),
                ("xin? ddi! asn ", "xin? Đi! Án "),
                ("xin\nchaof ", "xin\nChào "),
                ("xin. \"chaof ", "xin. \"Chào "),
                ("roofi... thooi ", "rồi... Thôi "),
                // Not a sentence.
                ("chaof ", "chào "),
                ("xin.chaof 3.14 laf ", "xin.chào 3.14 là "),
                ("xin, chaof: laf ", "xin, chào: là "),
                ("v.v. laf tp. hue ", "v.v. là tp. hue "),
                ("xin. 5 chaof ", "xin. 5 chào "),
                // The person's own capitals, and a capital they delete.
                ("mua. iPhone ", "mua. iPhone "),
                ("xin. c<chaof ", "xin. chào "),
                ("xin. chaof~", "xin. chaof"),
                ("xin. nam ~", "xin. Nam |"),
            ],
        );
        check(base(mode), &[("xin. chaof ", "xin. chào ")]);
    }
    // A guess at a sentence start is still corrected by the next word.
    check(on(Mode::Ev), &[("xin. its khi ", "xin. Ít khi ")]);
    check(on(Mode::Ev), &[("ok. as far ", "ok. As far ")]);
}

#[test]
fn shortcuts_follow_the_capitals() {
    let ctx = Context {
        match_shortcut_case: true,
        ..base(Mode::V)
    };
    check(
        ctx,
        &[
            ("ko Ko KO ", "không Không KHÔNG "),
            ("vn Vn VN ", "Việt Nam Việt Nam VIỆT NAM "),
            ("kO akko ", "kO akko "),
        ],
    );
    check(base(Mode::V), &[("ko Ko KO ", "không Ko KO ")]);
    let both = Context {
        sentence_caps: true,
        ..ctx
    };
    check(both, &[("xin. ko ", "xin. Không ")]);
}

#[test]
fn esc_puts_the_keys_back() {
    for mode in [Mode::V, Mode::Ev] {
        check(
            base(mode),
            &[
                ("vieetj~", "vieetj"),
                ("vieetj ~", "vieetj "),
                ("vieetj, ~n ", "việt, n |"),
                ("vieetj ~n ", "vieetj n "),
                ("xin ~", "xin |"),
                ("~", "|"),
                ("vieetj~~", "vieetj|"),
            ],
        );
        let off = Context {
            esc_restore: false,
            ..base(mode)
        };
        check(off, &[("vieetj~ ", "việt |"), ("vieetj ~", "việt |")]);
    }
}

#[test]
fn a_word_typed_again_after_deleting_it_composes() {
    check(base(Mode::V), &[("xin c<chaof ", "xin chào ")]);
}
