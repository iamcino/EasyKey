//! The user's own words at the word break (R-PDICT-*).

use easykey_engine::private::{PrivateWords, WordRule};
use easykey_engine::{Context, Engine, Key, Method, Mode};
use std::sync::Arc;

const KEY: [u64; 2] = [7, 11];

fn engine(ctx: Context, words: &[(&str, WordRule)]) -> Engine {
    let mut engine = Engine::new(ctx);
    engine.set_private_words(Arc::new(PrivateWords::from_words(
        KEY,
        words.iter().copied(),
    )));
    engine
}

fn ctx(mode: Mode) -> Context {
    Context {
        mode,
        dictionary: true,
        ..Context::default()
    }
}

fn typed(ctx: Context, words: &[(&str, WordRule)], keys: &str) -> String {
    let mut engine = engine(ctx, words);
    for c in keys.chars() {
        engine.feed(Key::Char(c));
    }
    engine.text()
}

#[test]
fn kept_words_stay_as_typed_in_both_modes() {
    let words = [("vieets", WordRule::Keep)];
    for mode in [Mode::V, Mode::Ev] {
        assert_eq!(typed(ctx(mode), &words, "vieets nam "), "vieets nam ");
        assert_eq!(typed(ctx(mode), &words, "Vieets, "), "Vieets, ");
        // The whole word only.
        assert_eq!(typed(ctx(mode), &words, "vieet "), "vieet ");
    }
}

#[test]
fn an_english_entry_acts_in_ev_only() {
    let words = [("banr", WordRule::En)];
    assert_eq!(typed(ctx(Mode::Ev), &words, "banr "), "banr ");
    assert_eq!(typed(ctx(Mode::V), &words, "banr "), "bản ");
}

#[test]
fn vietnamese_entries_win_over_the_dictionaries() {
    // An English word before does not change it, nor one after.
    let words = [
        ("á", WordRule::Vi),
        ("đắk", WordRule::Vi),
        ("mák", WordRule::Vi),
    ];
    assert_eq!(typed(ctx(Mode::Ev), &words, "windows as "), "windows á ");
    assert_eq!(typed(ctx(Mode::Ev), &words, "as far "), "á far ");
    assert_eq!(typed(ctx(Mode::V), &words, "ddawks "), "đắk ");
    assert_eq!(typed(ctx(Mode::V), &words, "Maks "), "Mák ");
    assert_eq!(typed(ctx(Mode::V), &[], "maks "), "maks ");
}

#[test]
fn a_word_taken_back_leans_to_english() {
    let words = [("as", WordRule::Lean), ("banr", WordRule::Lean)];
    for mode in [Mode::V, Mode::Ev] {
        assert_eq!(typed(ctx(mode), &words, "as "), "as ");
        assert_eq!(typed(ctx(mode), &words, "windows banr "), "windows banr ");
        // Only leans: after a Vietnamese word it is Vietnamese.
        assert_eq!(typed(ctx(mode), &words, "nhaf banr "), "nhà bản ");
    }
}

#[test]
fn password_and_english_mode_come_first() {
    let words = [("á", WordRule::Vi)];
    let password = Context {
        password: true,
        ..ctx(Mode::V)
    };
    assert_eq!(typed(password, &words, "as "), "as ");
    assert_eq!(typed(ctx(Mode::E), &words, "as "), "as ");
}

#[test]
fn own_words_work_without_smart_typing() {
    let plain = Context {
        smart_typing: false,
        ..ctx(Mode::V)
    };
    assert_eq!(typed(plain, &[("mask", WordRule::Keep)], "mask "), "mask ");
}

#[test]
fn correcting_the_word_before_can_be_turned_off() {
    let off = Context {
        correct_previous: false,
        ..ctx(Mode::Ev)
    };
    assert_eq!(typed(off, &[], "its khi "), "its khi ");
    assert_eq!(typed(off, &[], "as far "), "á far ");
}

#[test]
fn esc_reports_the_word_it_took_back() {
    let restored = |ctx: Context, keys: &str| {
        let mut engine = Engine::new(ctx);
        for c in keys.chars() {
            engine.feed(Key::Char(c));
        }
        engine.feed(Key::Esc);
        engine.take_restored()
    };
    assert_eq!(restored(ctx(Mode::V), "Vieets").as_deref(), Some("vieets"));
    // Nothing was composed, nothing to learn from digits or passwords.
    assert_eq!(restored(ctx(Mode::V), "nam"), None);
    let vni = Context {
        method: Method::Vni,
        ..ctx(Mode::V)
    };
    assert_eq!(restored(vni, "viet65"), None);
    let password = Context {
        password: true,
        ..ctx(Mode::V)
    };
    assert_eq!(restored(password, "vieets"), None);
    // Once per word.
    let mut engine = Engine::new(ctx(Mode::V));
    for c in "vieets".chars() {
        engine.feed(Key::Char(c));
    }
    engine.feed(Key::Esc);
    engine.feed(Key::Esc);
    assert_eq!(engine.take_restored(), None);
}
