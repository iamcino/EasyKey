//! spec.md section 3.1 examples, verbatim.
//! The corpus (`corpus/checker.py --engine`) is the wider judge.

use easykey_engine::{replay, Context, Method};

fn run(keys: &str) -> String {
    let tokens: Vec<String> = keys.chars().map(|c| c.to_string()).collect();
    replay(
        Context {
            method: Method::Vni,
            ..Context::default()
        },
        &tokens,
    )
}

#[test]
fn vni_tones_and_modifiers() {
    for (keys, expect) in [
        ("a1", "á"),
        ("a2", "à"),
        ("a3", "ả"),
        ("a4", "ã"),
        ("a5", "ạ"),
        ("ma6", "mâ"),
        ("me6", "mê"),
        ("mo6", "mô"),
        ("ma8", "mă"),
        ("mu7", "mư"),
        ("mo7", "mơ"),
        ("d9i", "đi"),
        ("ma61", "mấ"),
        ("ma16", "mấ"),
        ("ma81", "mắ"),
        ("me61", "mế"),
        ("mo61", "mố"),
        ("mo71", "mớ"),
        ("mu71", "mứ"),
        ("vie65t", "việt"),
        ("vie6t5", "việt"),
        ("d9uo7ng2", "đường"),
        ("kho6ng2", "khồng"),
        ("qua1n", "quán"),
        ("m7u", "m7u"),
        ("m6o", "m6o"),
        ("d9u", "đu"),
    ] {
        assert_eq!(run(keys), expect, "{keys}");
    }
}

#[test]
fn vni_repeat_cancel_and_tone_replacement() {
    for (keys, expect) in [
        ("ma66", "ma6"),
        ("mu77", "mu7"),
        ("ma88", "ma8"),
        ("d99i", "d9i"),
        ("ma11", "ma1"),
        ("ma22", "ma2"),
        ("ma12", "mà"),
        ("ma21", "má"),
        ("ma1234512345", "mạ"),
        ("ma10", "ma"),
        ("ma60", "mâ0"),
        ("d90i", "đ0i"),
        ("ma0", "ma0"),
        ("0", "0"),
    ] {
        assert_eq!(run(keys), expect, "{keys}");
    }
}

#[test]
fn vni_tone_before_and_after_final_and_defect_fix() {
    for (keys, expect) in [
        ("ma1c", "mác"),
        ("mac1", "mác"),
        ("ma1ng", "máng"),
        ("mang1", "máng"),
        ("ma1ch", "mách"),
        ("mach1", "mách"),
        ("tieng1", "tíeng"),
        // 2.0 defect fix R-COMPAT-2 (spec.md 3.1, gate C-VNI1).
        ("tie61ng1", "tiếng"),
        ("tie61ng2", "tiềng"),
        ("Tie61ng1", "Tiếng"),
        ("TIE61NG1", "TIẾNG"),
        ("TiE61nG1", "TiẾnG"),
        ("MA61", "MẤ"),
        ("MA1", "MÁ"),
        ("D9uo7ng2", "Đường"),
    ] {
        assert_eq!(run(keys), expect, "{keys}");
    }
}

#[test]
fn vni_digits_and_english_stay_literal() {
    for (keys, expect) in [
        ("1", "1"),
        ("12", "12"),
        ("2024", "2024"),
        ("abc123", "abc123"),
        ("a1b", "áb"),
        ("ma1b", "máb"),
        ("1a", "1a"),
        ("a01", "a01"),
        ("m1a", "m1a"),
        ("hoj1c", "hoj1c"),
        ("test ", "test "),
        ("office ", "office "),
    ] {
        assert_eq!(run(keys), expect, "{keys}");
    }
}

#[test]
fn vni_placement() {
    for (keys, expect) in [
        ("mai1", "mái"),
        ("hoa1", "hóa"),
        ("tie1", "tíe"),
        ("tieu1", "tiéu"),
        ("muoi1", "muói"),
        ("hoai1", "hoái"),
        ("quay1", "quáy"),
        ("huy1", "húy"),
    ] {
        assert_eq!(run(keys), expect, "{keys}");
    }
}
