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
    assert_eq!(reedit(&["s", " "]), "tieengs ");
    for (k, shown) in [
        ("f", "tiềng"),
        ("r", "tiểng"),
        ("x", "tiễng"),
        ("j", "tiệng"),
    ] {
        assert_eq!(reedit(&[k]), shown);
        assert_eq!(reedit(&[k, " "]), format!("{shown} "));
    }
    for (k, shown, restored) in [
        ("a", "tiếnga", "tieengsa "),
        ("g", "tiếngg", "tieengsg "),
        ("1", "tiếng1", "tieengs1 "),
        ("2", "tiếng2", "tieengs2 "),
    ] {
        assert_eq!(reedit(&[k]), shown);
        assert_eq!(reedit(&[k, " "]), restored);
    }
    assert_eq!(reedit(&["k", "h", "o", "n", "g"]), "tiếngkhong");
    assert_eq!(reedit(&["k", "h", "o", "n", "g", " "]), "tieengskhong ");
    assert_eq!(reedit(&["{BACK}"]), "tiến");
    assert_eq!(reedit(&["{BACK}", "s"]), "tiêns");
    assert_eq!(reedit(&["{BACK}", "s", " "]), "tieeng ");
}

#[test]
fn reedit_after_period_behaves_like_space() {
    let keys = tokens(&["t", "i", "e", "e", "n", "g", "s", ".", "{BACK}", "s", " "]);
    assert_eq!(replay(Context::default(), &keys), "tieengs ");
}

#[test]
fn reedit_untoned_word_reopens_live() {
    // No tone on the committed word: normal rules apply again.
    let keys = tokens(&["m", "a", " ", "{BACK}", "s"]);
    assert_eq!(replay(Context::default(), &keys), "má");
}

#[test]
fn reedit_window_is_one_keystroke() {
    // Backspace over a boundary that is not the one just typed only
    // deletes it (Left moved the cursor: no re-open).
    let mut e = Engine::new(Context::default());
    for c in "tieengs ".chars() {
        e.feed(Key::Char(c));
    }
    e.feed(Key::Left);
    e.feed(Key::Right);
    e.feed(Key::Back);
    e.feed(Key::Char('f'));
    assert_eq!(e.text(), "tiếngf");
}

#[test]
fn vni_reedit_unobserved_keeps_plain_backspace() {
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
    assert_eq!(out, "tiếng2");
}
