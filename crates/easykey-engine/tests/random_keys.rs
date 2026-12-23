//! Keys nobody would type, in every setting. The engine runs inside other
//! apps, so it must not panic, and it must never ask an app to delete more
//! than it put there.

use easykey_engine::{CodeTable, Context, Engine, Key, Method, Mode};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % sides
    }

    fn flip(&mut self) -> bool {
        self.roll(2) == 0
    }
}

#[test]
fn random_keys_are_safe() {
    let rounds = std::env::var("ROUNDS").map_or(3_000, |n| n.parse().unwrap());
    let mut dice = Dice(0x2545_f491_4f6c_dd1d);
    for round in 0..rounds {
        let context = Context {
            method: [Method::Telex, Method::Vni, Method::SimpleTelex][dice.roll(3)],
            mode: [Mode::V, Mode::Ev, Mode::E][dice.roll(3)],
            free_mark: dice.flip(),
            smart_typing: dice.flip(),
            modern_marks: dice.flip(),
            code_table: [
                CodeTable::Unicode,
                CodeTable::Tcvn3,
                CodeTable::VniWindows,
                CodeTable::UnicodeCombining,
            ][dice.roll(4)],
            dictionary: dice.flip(),
            correct_previous: dice.flip(),
            esc_restore: dice.flip(),
            quick_typing: dice.flip(),
            first_consonants: dice.flip(),
            last_consonants: dice.flip(),
            sentence_caps: dice.flip(),
            match_shortcut_case: dice.flip(),
            shortcuts_in_english: dice.flip(),
            ..Context::default()
        };
        let mut engine = Engine::new(context);
        engine.set_shortcuts(vec![("ko".to_string(), "không được 👍".to_string())]);
        let mut keys = Vec::new();
        for _ in 0..80 {
            let key = match dice.roll(24) {
                0 => Key::Back,
                1 => Key::Esc,
                2 => [Key::Enter, Key::Tab, Key::Left, Key::Right, Key::CapsLock][dice.roll(5)],
                3 | 4 => Key::Char(' '),
                5 => Key::Char(char::from(b'!' + dice.roll(94) as u8)),
                6 => Key::Char(['ư', 'ế', '你', '👍', '\u{301}', '\0', 'ß', 'İ'][dice.roll(8)]),
                // What the marks are typed with.
                7..=14 => Key::Char(char::from(b"aeouwsfrxjzd1569"[dice.roll(16)])),
                _ => Key::Char(char::from(b'a' + dice.roll(26) as u8)),
            };
            keys.push(key);
            let before = engine.text().chars().count();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (engine.feed(key), engine.text(), engine.output_text())
            }));
            let Ok((edit, ..)) = result else {
                panic!("round {round}: {context:?} {keys:?}");
            };
            assert!(
                edit.replace <= before,
                "round {round}: {edit:?} of {before} letters: {context:?} {keys:?}"
            );
        }
    }
}
