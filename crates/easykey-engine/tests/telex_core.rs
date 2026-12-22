//! spec.md sections 2.1-2.2 examples, verbatim.
//! The corpus (`corpus/checker.py --engine`) is the wider judge.

use easykey_engine::{replay, Context};

fn run(keys: &str) -> String {
    let tokens: Vec<String> = keys.chars().map(|c| c.to_string()).collect();
    replay(Context::default(), &tokens)
}

fn run_tokens(keys: &[&str]) -> String {
    let tokens: Vec<String> = keys.iter().map(|s| (*s).to_string()).collect();
    replay(Context::default(), &tokens)
}

#[test]
fn vowel_modifiers_and_d_stroke() {
    // spec.md 2.1
    assert_eq!(run("maa"), "mâ");
    assert_eq!(run("mee"), "mê");
    assert_eq!(run("moo"), "mô");
    assert_eq!(run("maw"), "mă");
    assert_eq!(run("mow"), "mơ");
    assert_eq!(run("muw"), "mư");
    assert_eq!(run("ddi"), "đi");
    assert_eq!(run("muwu"), "mưu"); // modifier across following vowel
    assert_eq!(run("dduowngf"), "đường"); // uow -> ươ
    assert_eq!(run("tieengs"), "tiếng");
}

#[test]
fn repeated_modifier_cancels() {
    // spec.md 2.1
    assert_eq!(run("meee"), "mee");
    assert_eq!(run("maaa"), "maa");
    assert_eq!(run("maww"), "maw");
    assert_eq!(run("dddi"), "ddi");
    assert_eq!(run("ddddi"), "dđi");
}

#[test]
fn tone_first_does_not_compose() {
    // spec.md 2.1 strict mode
    assert_eq!(run("mese"), "mese");
    assert_eq!(run("masa"), "masa");
    assert_eq!(run("moso"), "moso");
}

#[test]
fn tones_bare_and_modified() {
    // spec.md 2.2: s f r x j over a e i o u y, plus modified vowels
    for (keys, expect) in [
        ("as", "á"),
        ("af", "à"),
        ("ar", "ả"),
        ("ax", "ã"),
        ("aj", "ạ"),
        ("es", "é"),
        ("is", "í"),
        ("os", "ó"),
        ("us", "ú"),
        ("ys", "ý"),
        ("maas", "mấ"),
        ("maws", "mắ"),
        ("mees", "mế"),
        ("moos", "mố"),
        ("mows", "mớ"),
        ("muws", "mứ"),
        ("maaj", "mậ"),
        ("meej", "mệ"),
        ("muwj", "mự"),
    ] {
        assert_eq!(run(keys), expect, "keys={keys}");
    }
}

#[test]
fn tone_cancel_and_unlike_chains() {
    // spec.md 2.2
    assert_eq!(run("mass"), "mas");
    assert_eq!(run("majj"), "maj");
    assert_eq!(run("masf"), "masf");
    assert_eq!(run("mafr"), "mafr");
    assert_eq!(run("marx"), "marx");
    assert_eq!(run("maxj"), "maxj");
    assert_eq!(run("majs"), "majs");
    assert_eq!(run("masfrxjsfrxj"), "masfrxjsfrxj");
}

#[test]
fn z_cancels_tone_only() {
    // spec.md 2.2
    assert_eq!(run("masz"), "ma");
    assert_eq!(run("meez"), "mêz");
    assert_eq!(run("ddiz"), "điz");
    assert_eq!(run("mawz"), "măz");
    assert_eq!(run("maz"), "maz");
    assert_eq!(run("mazz"), "mazz");
}

#[test]
fn tone_after_complete_syllable_only() {
    // spec.md 2.2, free-mark OFF
    assert_eq!(run("macs"), "mác");
    assert_eq!(run("machs"), "mách");
    assert_eq!(run("masc"), "masc");
    assert_eq!(run("mast"), "mast");
    assert_eq!(run("masm"), "masm");
    assert_eq!(run("masp"), "masp");
    assert_eq!(run("masng"), "masng");
    assert_eq!(run("masnh"), "masnh");
}

#[test]
fn case_propagates_per_letter() {
    // spec.md 2.6 examples the core already carries
    assert_eq!(run("Tieengs"), "Tiếng");
    assert_eq!(run("TIEENGS"), "TIẾNG");
    assert_eq!(run("mEE"), "mÊ");
    assert_eq!(run("maS"), "má");
}

#[test]
fn boundaries_and_digits() {
    // spec.md 2.3 basics the runner needs
    assert_eq!(run("tieengs."), "tiếng.");
    assert_eq!(run("tieengs1"), "tiếng1");
    assert_eq!(run("mas2"), "má2");
    assert_eq!(run("2mas"), "2má");
    assert_eq!(run("a1b"), "a1b");
    assert_eq!(run("2024"), "2024");
}

#[test]
fn u12_boundaries_commit_and_start_new_words() {
    // spec.md 2.3: every named boundary commits and passes through.
    for (boundary, expect) in [
        (" ", "tiếng "),
        (".", "tiếng."),
        (",", "tiếng,"),
        ("!", "tiếng!"),
        ("?", "tiếng?"),
        (":", "tiếng:"),
        (";", "tiếng;"),
        ("(", "tiếng("),
        (")", "tiếng)"),
        ("-", "tiếng-"),
        ("/", "tiếng/"),
    ] {
        assert_eq!(
            run(&format!("tieengs{boundary}")),
            expect,
            "boundary={boundary}"
        );
    }
    assert_eq!(
        run_tokens(&["t", "i", "e", "e", "n", "g", "s", "{ENTER}"]),
        "tiếng\r"
    );
    assert_eq!(
        run_tokens(&["t", "i", "e", "e", "n", "g", "s", "{TAB}"]),
        "tiếng\t"
    );
    assert_eq!(run("tieengs s"), "tiếng s");
    assert_eq!(run("tieengs.s"), "tiếng.s");
    assert_eq!(run("tieengs,s"), "tiếng,s");
    assert_eq!(run("tieengs1s"), "tiếng1s");
}

#[test]
fn u12_backspace_deletes_visible_chars() {
    // spec.md 2.4 examples. `tiee⌫ngs` is the discrimination row:
    // the remainder stays literal after the visible edit rather than
    // recomposing into `tíng`.
    assert_eq!(
        run_tokens(&["t", "i", "e", "e", "n", "g", "s", "{BACK}"]),
        "tiến"
    );
    assert_eq!(
        run_tokens(&["t", "i", "e", "e", "n", "g", "s", "{BACK}", "{BACK}"]),
        "tiế"
    );
    assert_eq!(
        run_tokens(&["t", "i", "e", "e", "{BACK}", "n", "g", "s"]),
        "tings"
    );
    assert_eq!(
        run_tokens(&["h", "o", "j", "c", "s", "{BACK}", "s"]),
        "hojcs"
    );
}

#[test]
fn u12_esc_restores_raw_only_when_composed() {
    // spec.md 2.4: Esc puts back keys on a composed word and is a no-op
    // on raw invalid or English text.
    assert_eq!(
        run_tokens(&["t", "i", "e", "e", "n", "g", "s", "{ESC}"]),
        "tieengs"
    );
    assert_eq!(run_tokens(&["h", "o", "j", "c", "s", "{ESC}"]), "hojcs");
    assert_eq!(run_tokens(&["h", "e", "l", "l", "o", "{ESC}"]), "hello");
}

#[test]
fn u12_validity_and_english_restore_smart_typing_on() {
    // spec.md 2.5. The first group is already pinned as invalid; the
    // English rows must remain byte-for-byte raw when no one Vietnamese
    // syllable forms.
    for keys in ["hojcs", "masb", "masd", "mash", "masl", "masv", "zzzqqq"] {
        assert_eq!(run(keys), keys, "invalid keys={keys}");
    }
    for (keys, expect) in [
        ("mask", "mák"),
        ("aeus", "aéu"),
        ("aeos", "aéo"),
        ("uaes", "uáe"),
        // 1.3.9 behaviour: `fas` stays literal.
        ("fas", "fas"),
        ("was", "ứa"),
        ("zas", "zas"),
    ] {
        assert_eq!(run(keys), expect, "quirk keys={keys}");
    }
    for keys in [
        "reset",
        "office",
        "passes",
        "insert",
        "xmas",
        "major",
        "fast",
        "faster",
        "type",
        "system",
        "paste",
        "case",
        "essay",
        "grass",
        "vietnam",
        "vietnamese",
    ] {
        assert_eq!(run(keys), keys, "english keys={keys}");
    }
}

#[test]
fn u12_case_propagates_per_letter() {
    // spec.md 2.6 examples beyond the smoke rows.
    assert_eq!(run("tIeEnGs"), "tIếnG");
    assert_eq!(run("TiEeNgS"), "TiẾNg");
    assert_eq!(run("ddUOWNGF"), "đƯỜNG");
    assert_eq!(run("DDuowngf"), "Đường");
    assert_eq!(
        run_tokens(&[
            "{CAPSLOCK}",
            "t",
            "i",
            "e",
            "e",
            "n",
            "g",
            "s",
            "{CAPSLOCK}"
        ]),
        "TIẾNG"
    );
}
