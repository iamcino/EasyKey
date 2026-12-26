//! placement (spec.md 3.2), free-mark (3.3) and committed
//! re-edit (2.4). Examples are the spec's own; the corpus
//! (`corpus/checker.py --engine`, free-mark and re-edit rows) is
//! the wider judge.

use easykey_engine::{replay, Context, Engine, Key, Method};

fn tokens(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

fn chars(keys: &str) -> Vec<String> {
    keys.chars().map(|c| c.to_string()).collect()
}

fn telex(keys: &str) -> String {
    replay(Context::default(), &chars(keys))
}

fn free(keys: &str) -> String {
    replay(
        Context {
            free_mark: true,
            ..Context::default()
        },
        &chars(keys),
    )
}

fn modern(keys: &str) -> String {
    replay(
        Context {
            modern_marks: true,
            ..Context::default()
        },
        &chars(keys),
    )
}

#[test]
fn old_style_placement_pins() {
    for (keys, expect) in [
        ("mais", "mái"),
        ("hoas", "hóa"),
        ("huyf", "hùy"),
        ("tieeus", "tiếu"),
        ("hoaif", "hoài"),
        ("quays", "quáy"),
        ("hoanf", "hoàn"),
        ("tieengs", "tiếng"),
        ("tiens", "tíen"),
    ] {
        assert_eq!(telex(keys), expect, "{keys}");
    }
}

#[test]
fn modern_marks_hidden_setting_moves_open_oa_oe_uy() {
    // Hidden setting (C-MODERN UNOBSERVED): only open oa/oe/uy move.
    for (keys, expect) in [
        ("hoaf", "hoà"),
        ("thuys", "thuý"),
        ("hoef", "hoè"),
        ("hoanf", "hoàn"),
        ("mais", "mái"),
        ("hoaif", "hoài"),
    ] {
        assert_eq!(modern(keys), expect, "{keys}");
    }
    // Default stays old style.
    assert_eq!(telex("hoaf"), "hòa");
    assert_eq!(telex("thuys"), "thúy");
}

#[test]
fn free_mark_on_adds_tone_before_final_and_replacement() {
    for (keys, expect) in [
        ("masc", "mác"),
        ("mast", "mát"),
        ("masn", "mán"),
        ("masm", "mám"),
        ("masp", "máp"),
        ("masng", "máng"),
        ("masnh", "mánh"),
        ("masch", "mách"),
        ("masf", "mà"),
        ("mafr", "mả"),
        ("marx", "mã"),
        ("maxj", "mạ"),
        ("majs", "má"),
        ("reset", "rết"),
        ("test", "tét"),
        ("hojcs", "hóc"),
        // Unchanged under ON: repeat-cancel, valid, diphthong.
        ("mass", "mas"),
        ("macs", "mác"),
        ("tieengs", "tiếng"),
        ("hoais", "hoái"),
    ] {
        assert_eq!(free(keys), expect, "{keys}");
    }
}

#[test]
fn free_mark_off_reverts_everything() {
    for keys in [
        "masc", "mast", "masng", "masf", "mafr", "majs", "reset", "test", "hojcs",
    ] {
        assert_eq!(telex(keys), keys, "{keys}");
    }
}

fn reedit(after: &[&str]) -> String {
    let mut keys = chars("tieengs ");
    keys.push("{BACK}".to_string());
    keys.extend(tokens(after));
    replay(Context::default(), &keys)
}

#[test]
fn reedit_committed_word() {
    assert_eq!(reedit(&[]), "tiếng");
    assert_eq!(reedit(&["s"]), "tiêngs");
    assert_eq!(reedit(&["s", " "]), "tiêngs ");
    for (k, shown) in [
        ("f", "tiềng"),
        ("r", "tiểng"),
        ("x", "tiễng"),
        ("j", "tiệng"),
    ] {
        assert_eq!(reedit(&[k]), shown);
        assert_eq!(reedit(&[k, " "]), format!("{shown} "));
    }
    // Any other key goes on with the word, which stays as it is shown.
    for (k, shown) in [("a", "tiếnga"), ("1", "tiếng1")] {
        assert_eq!(reedit(&[k]), shown);
        assert_eq!(reedit(&[k, " "]), format!("{shown} "));
    }
    assert_eq!(reedit(&["{BACK}"]), "tiến");
    assert_eq!(reedit(&["{BACK}", "s"]), "tiêns");
    assert_eq!(reedit(&["{BACK}", "f", " "]), "tiền ");
    // And once more, after the corrected word was finished.
    assert_eq!(reedit(&["f", " ", "{BACK}", "r", " "]), "tiểng ");
}

#[test]
fn reedit_changes_the_letters_too() {
    for (keys, word) in [
        (["m", "u", "o", "n", "s", " ", "{BACK}", "o", " "], "muốn "),
        (["m", "u", "o", "n", "s", " ", "{BACK}", "w", " "], "mướn "),
    ] {
        let ctx = Context {
            dictionary: true,
            ..Context::default()
        };
        assert_eq!(replay(ctx, &tokens(&keys)), word);
    }
}

#[test]
fn reedit_after_period_behaves_like_space() {
    let keys = tokens(&["t", "i", "e", "e", "n", "g", "s", ".", "{BACK}", "f", " "]);
    assert_eq!(replay(Context::default(), &keys), "tiềng ");
}

#[test]
fn reedit_untoned_word_reopens_live() {
    // No tone on the committed word: normal rules apply again.
    let keys = tokens(&["m", "a", " ", "{BACK}", "s"]);
    assert_eq!(replay(Context::default(), &keys), "má");
}

#[test]
fn a_finished_word_before_the_caret_gets_other_marks() {
    // Left moved the caret, so Backspace only deletes the space.
    let mut e = Engine::new(Context::default());
    for c in "tieengs ".chars() {
        e.feed(Key::Char(c));
    }
    e.feed(Key::Left);
    e.feed(Key::Right);
    e.feed(Key::Back);
    e.feed(Key::Char('f'));
    assert_eq!(e.text(), "tiềng");
}

#[test]
fn vni_reedit_replaces_the_tone() {
    let keys = chars("tie61ng ");
    let mut keys = keys;
    keys.push("{BACK}".to_string());
    keys.push("2".to_string());
    let out = replay(
        Context {
            method: Method::Vni,
            ..Context::default()
        },
        &keys,
    );
    assert_eq!(out, "tiềng");
}

#[test]
fn a_wrong_tone_gives_way_to_the_next_one_anywhere_in_the_word() {
    let ctx = |mode| Context {
        dictionary: true,
        mode,
        ..Context::default()
    };
    for mode in [easykey_engine::Mode::V, easykey_engine::Mode::Ev] {
        for (keys, word) in [
            ("caafns ", "cấn "),
            ("vieejts ", "viết "),
            ("vieejst ", "viết "),
            ("tieesngf ", "tiềng "),
            ("tieesnfg ", "tiềng "),
            ("khoosngr ", "khổng "),
            ("nguwowfis ", "ngưới "),
            ("hojcs ", "hóc "),
            ("toasnf ", "toàn "),
            ("toasfn ", "toàn "),
            ("toansfr ", "toản "),
            ("tieesngs ", "tiếng "),
            // Not Vietnamese.
            ("cars ", "cars "),
            ("tests ", "tests "),
            ("horses ", "horses "),
            ("users ", "users "),
            ("offers ", "offers "),
            ("laser ", "laser "),
        ] {
            assert_eq!(replay(ctx(mode), &chars(keys)), word, "{mode:?} {keys}");
        }
    }
}
