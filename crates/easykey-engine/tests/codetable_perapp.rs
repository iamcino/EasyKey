//! code tables (spec.md 3.7), per-app memory (3.6),
//! macro Enter/password rows (3.4/3.10).
use easykey_engine::{convert_code_table, CodeTable, Context, Engine, Key, Mode, PerAppMemory};

#[test]
fn codetbl_pinned_rows() {
    // code table rows: same NFC input, per-table code units.
    let nfc = "áàảãạ mấ mắ mế mố mớ mứ tiếng viết đường khồng hóa";
    assert_eq!(convert_code_table(nfc, CodeTable::Unicode), nfc);
    assert_eq!(convert_code_table("tiếng", CodeTable::Tcvn3), "ti\u{d5}ng");
    assert_eq!(
        convert_code_table("đường", CodeTable::Tcvn3),
        "\u{ae}\u{ad}\u{ea}ng"
    );
    assert_eq!(
        convert_code_table("tiếng", CodeTable::VniWindows),
        "tie\u{e1}ng"
    );
    assert_eq!(
        convert_code_table("đường", CodeTable::VniWindows),
        "\u{f1}\u{f6}\u{f4}\u{f8}ng"
    );
    assert_eq!(
        convert_code_table("hóa", CodeTable::VniWindows),
        "ho\u{f9}a"
    );
    assert_eq!(
        convert_code_table("tiếng", CodeTable::UnicodeCombining),
        "ti\u{ea}\u{301}ng"
    );
    assert_eq!(
        convert_code_table("đường", CodeTable::UnicodeCombining),
        "đươ\u{300}ng"
    );
    // Legacy values pinned by corpus expect_state.
    assert_eq!(CodeTable::from_legacy_value("1"), Some(CodeTable::Tcvn3));
    assert_eq!(
        CodeTable::from_legacy_value("2"),
        Some(CodeTable::VniWindows)
    );
    assert_eq!(
        CodeTable::from_legacy_value("3"),
        Some(CodeTable::UnicodeCombining)
    );
    assert_eq!(CodeTable::from_legacy_value("9"), None);
}

#[test]
fn perapp_restores_mode_and_table() {
    // Observed: A=EV/TCVN3, B=E/VNI Windows across focus switches;
    // first-seen B starts at defaults V/Unicode.
    let mut mem = PerAppMemory::new(true, true);
    let (mode, table) = mem.focus("GapAppA.exe", Mode::V, CodeTable::Unicode);
    assert_eq!((mode, table), (Mode::V, CodeTable::Unicode));
    mem.record("GapAppA.exe", Mode::Ev, CodeTable::Tcvn3);
    let (mode, table) = mem.focus("GapAppB.exe", Mode::Ev, CodeTable::Tcvn3);
    assert_eq!((mode, table), (Mode::V, CodeTable::Unicode));
    mem.record("GapAppB.exe", Mode::E, CodeTable::VniWindows);
    assert_eq!(
        mem.focus("GapAppA.exe", Mode::E, CodeTable::VniWindows),
        (Mode::Ev, CodeTable::Tcvn3)
    );
    assert_eq!(
        mem.focus("GapAppB.exe", Mode::Ev, CodeTable::Tcvn3),
        (Mode::E, CodeTable::VniWindows)
    );
    // Toggles OFF: focus keeps the current global values.
    let mut off = PerAppMemory::new(false, false);
    off.record("GapAppA.exe", Mode::E, CodeTable::Tcvn3);
    assert_eq!(
        off.focus("GapAppA.exe", Mode::V, CodeTable::Unicode),
        (Mode::V, CodeTable::Unicode)
    );
}

#[test]
fn macro_enter_expands_and_password_never() {
    let mut engine = Engine::new(Context::default());
    engine.set_shortcuts(vec![("ko".to_string(), "khong".to_string())]);
    for c in "ko".chars() {
        engine.feed(Key::Char(c));
    }
    engine.feed(Key::Enter);
    assert_eq!(engine.text(), "khong\r");

    let ctx = Context {
        password: true,
        ..Context::default()
    };
    let mut engine = Engine::new(ctx);
    engine.set_shortcuts(vec![("ko".to_string(), "khong".to_string())]);
    for c in "ko tieengs".chars() {
        engine.feed(Key::Char(c));
    }
    assert_eq!(engine.text(), "ko tieengs");
}

#[test]
fn output_text_converts_at_shell_edge() {
    let ctx = Context {
        code_table: CodeTable::Tcvn3,
        ..Context::default()
    };
    let mut engine = Engine::new(ctx);
    for c in "tieengs".chars() {
        engine.feed(Key::Char(c));
    }
    assert_eq!(engine.text(), "tiếng");
    assert_eq!(engine.output_text(), "ti\u{d5}ng");
}
