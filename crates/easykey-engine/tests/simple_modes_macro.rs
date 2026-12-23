//! Simple Telex / modes / macro (spec.md 2.7, 3.4, 3.5).
use easykey_engine::{replay, Context, Engine, Method, Mode};

fn keys(s: &str) -> Vec<String> {
    s.chars().map(|c| c.to_string()).collect()
}
fn ctx(method: Method, mode: Mode) -> Context {
    Context {
        method,
        mode,
        ..Context::default()
    }
}

#[test]
fn simple_telex_observed_rows_equal_telex() {
    for (raw, want) in [
        ("tieengs", "tiếng"),
        ("maf", "mà"),
        ("hello", "hello"),
        ("as", "á"),
        ("af", "à"),
        ("ar", "ả"),
        ("ax", "ã"),
        ("aj", "ạ"),
        ("mas", "má"),
        ("maas", "mấ"),
        ("maws", "mắ"),
        ("mees", "mế"),
        ("vieets", "viết"),
        ("dduowngf", "đường"),
        ("hoais", "hoái"),
    ] {
        assert_eq!(
            replay(ctx(Method::SimpleTelex, Mode::V), &keys(raw)),
            want,
            "{raw}"
        );
    }
}

#[test]
fn mode_cycle_and_e_literal() {
    assert_eq!(Mode::V.next(), Mode::Ev);
    assert_eq!(Mode::Ev.next(), Mode::E);
    assert_eq!(Mode::E.next(), Mode::V);
    assert_eq!(
        replay(ctx(Method::Telex, Mode::E), &keys("tieengs")),
        "tieengs"
    );
    assert_eq!(
        replay(ctx(Method::Telex, Mode::Ev), &keys("tieengs")),
        "tiếng"
    );
    let mut e = Engine::new(ctx(Method::Telex, Mode::V));
    assert_eq!(e.cycle_mode(), Mode::Ev);
    assert_eq!(e.cycle_mode(), Mode::E);
    assert_eq!(e.cycle_mode(), Mode::V);
}

fn macro_engine(mode: Mode, in_english: bool) -> Engine {
    let mut e = Engine::new(Context {
        mode,
        shortcuts_in_english: in_english,
        ..Context::default()
    });
    e.set_shortcuts(vec![("ko".into(), "khong".into())]);
    e
}
fn feed(e: &mut Engine, toks: &[&str]) -> String {
    for t in toks {
        e.feed_token(t);
    }
    e.text()
}

#[test]
fn macro_triggers_exact_lowercase_only() {
    for (toks, want) in [
        (vec!["k", "o", " "], "khong "),
        (vec!["k", "o", "."], "khong."),
        (vec!["k", "o", ","], "khong,"),
        (vec!["k", "o", "!"], "khong!"),
        (vec!["k", "o", ":"], "khong:"),
        (vec!["k", "o", "?"], "khong?"),
        (vec!["k", "o", ";"], "khong;"),
        (vec!["(", "k", "o", ")"], "(khong)"),
        (vec!["\"", "k", "o", "\""], "\"khong\""),
        (vec!["k", "o", "'"], "ko'"),
        (vec!["k", "o", "{TAB}"], "ko\t"),
        (vec!["K", "O", " "], "KO "),
        (vec!["K", "o", " "], "Ko "),
        (vec!["x", "k", "o", " "], "xko "),
        (vec!["k", "o"], "ko"),
    ] {
        assert_eq!(
            feed(&mut macro_engine(Mode::V, false), &toks),
            want,
            "{toks:?}"
        );
    }
    // Esc cancels expansion.
    assert_eq!(
        feed(&mut macro_engine(Mode::V, false), &["k", "o", "{ESC}", " "]),
        "ko "
    );
    // Enter triggers (engine emits CR as recorded).
    assert_eq!(
        feed(&mut macro_engine(Mode::V, false), &["k", "o", "{ENTER}"]),
        "khong\r"
    );
}

#[test]
fn macro_modes_and_password() {
    assert_eq!(
        feed(&mut macro_engine(Mode::Ev, false), &["k", "o", " "]),
        "khong "
    );
    assert_eq!(
        feed(&mut macro_engine(Mode::E, false), &["k", "o", " "]),
        "ko "
    );
    assert_eq!(
        feed(&mut macro_engine(Mode::E, true), &["k", "o", " "]),
        "khong "
    );
    let mut e = Engine::new(Context {
        password: true,
        ..Context::default()
    });
    e.set_shortcuts(vec![("ko".into(), "khong".into())]);
    assert_eq!(feed(&mut e, &["k", "o", " "]), "ko ");
}
