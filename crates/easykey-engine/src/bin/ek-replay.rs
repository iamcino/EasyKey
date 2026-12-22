//! `ek-replay`: corpus line-protocol runner (corpus/README.md).
//!
//! Reads one JSON case per stdin line (`{"id","mode","keys"}`, plus
//! optional fields this unit ignores), runs the keys through a fresh
//! engine, and replies with one UTF-8 JSON line `{"id","text"}`.
//! JSON replies keep leading/trailing spaces and tabs exact.
//!
//! Line parsing lives in the shared `corpus_case` module so the
//! bench derives exactly the same `Context` per row.

use std::io::{BufRead, Write};

use easykey_engine::Engine;

#[path = "shared/corpus_case.rs"]
mod corpus_case;

use corpus_case::parse_line;

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn main() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Some(case) = parse_line(&line) else {
            continue;
        };
        let mut engine = Engine::new(case.ctx);
        engine.set_shortcuts(case.shortcuts);
        for k in &case.keys {
            engine.feed_token(k);
        }
        let text = engine.output_text();
        let _ = writeln!(
            stdout,
            "{{\"id\":\"{}\",\"text\":\"{}\"}}",
            json_escape(&case.id),
            json_escape(&text)
        );
        let _ = stdout.flush();
    }
}
