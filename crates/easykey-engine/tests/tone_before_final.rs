//! Tone typed before the final, free-mark OFF (spec.md 2.2).

use easykey_engine::{Context, Engine, Key, Mode};

fn typed(ctx: Context, keys: &str) -> String {
    let mut engine = Engine::new(ctx);
    for c in keys.chars() {
        engine.feed(Key::Char(c));
    }
    engine.output_text()
}

fn check(cases: &[(&str, &str)]) {
    for mode in [Mode::V, Mode::Ev] {
        let ctx = Context {
            mode,
            ..Context::default()
        };
        for (keys, want) in cases {
            assert_eq!(typed(ctx, keys), *want, "{keys:?} in {mode:?}");
        }
    }
}

#[test]
fn marked_syllable_takes_the_tone_at_once() {
    check(&[
        ("vieejt", "việt"),
        ("tieesng", "tiếng"),
        ("dduwowjc", "được"),
        ("nguwowfi", "người"),
        ("muoosi", "muối"),
        ("ddafn", "đàn"),
        ("quyeesn", "quyến"),
        ("gieesng", "giếng"),
        ("TIEESNG", "TIẾNG"),
        ("Vieejt", "Việt"),
    ]);
}

#[test]
fn plain_syllable_waits_for_the_word_break() {
    check(&[
        ("sasnh", "sasnh"),
        ("sasnh ", "sánh "),
        ("casch.", "cách."),
        ("lafm ", "làm "),
        ("hajt ", "hạt "),
        ("quasng ", "quáng "),
    ]);
}

#[test]
fn english_words_stay_as_typed() {
    check(&[
        ("test ", "test "),
        ("fast ", "fast "),
        ("form ", "form "),
        ("turn ", "turn "),
        ("left ", "left "),
        ("next ", "next "),
        ("these ", "these "),
        ("asm ", "asm "),
        ("hasn't ", "hasn't "),
        ("puree ", "puree "),
        ("insert ", "insert "),
    ]);
}

#[test]
fn stop_finals_and_second_tones_keep_the_old_rule() {
    // A stop final has no huyen, hoi or nga; two tone keys stay literal.
    check(&[("vieefch ", "viêfch "), ("masfn ", "masfn ")]);
}

#[test]
fn escape_and_password_still_give_the_keys() {
    let mut engine = Engine::new(Context::default());
    for c in "vieejt".chars() {
        engine.feed(Key::Char(c));
    }
    engine.feed(Key::Esc);
    assert_eq!(engine.output_text(), "vieejt");
    let ctx = Context {
        password: true,
        ..Context::default()
    };
    assert_eq!(typed(ctx, "vieejt "), "vieejt ");
}
