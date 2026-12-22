//! criterion micro-benchmarks.
//!
//! Complements the `ek-bench` replay-timing gate: where `ek-bench`
//! records the corpus-wide p99 per key and fails CI over the bar,
//! these benches track per-path latency (Telex tone word, VNI word,
//! re-edit reopen, macro expansion, code-table edge) across runs.

use criterion::{criterion_group, criterion_main, Criterion};
use easykey_engine::{Context, Engine, Method, Mode};
use std::hint::black_box;

fn engine_with(ctx: Context, shortcuts: Vec<(String, String)>) -> Engine {
    let mut engine = Engine::new(ctx);
    engine.set_shortcuts(shortcuts);
    engine
}

fn feed_all(engine: &mut Engine, keys: &[&str]) {
    for k in keys {
        black_box(engine.feed_token(black_box(k)));
    }
    black_box(engine.text());
}

fn bench_telex_tone_word(c: &mut Criterion) {
    // "tieengs" -> "tiếng": full tone pipeline per keystroke.
    let keys = ["t", "i", "e", "e", "n", "g", "s"];
    c.bench_function("feed telex tone word", |b| {
        b.iter(|| {
            let mut engine = engine_with(Context::default(), Vec::new());
            feed_all(&mut engine, &keys);
        });
    });
}

fn bench_vni_tone_word(c: &mut Criterion) {
    // "tie61ng1" -> "tiếng": digit tones and the reaffirm path.
    let keys = ["t", "i", "e", "6", "1", "n", "g", "1"];
    let ctx = Context {
        method: Method::Vni,
        ..Context::default()
    };
    c.bench_function("feed vni tone word", |b| {
        b.iter(|| {
            let mut engine = engine_with(ctx, Vec::new());
            feed_all(&mut engine, &keys);
        });
    });
}

fn bench_reedit_reopen(c: &mut Criterion) {
    // Committed word re-opened by Backspace over the boundary, then
    // one more tone key (re-edit hot path).
    let keys = ["m", "a", "s", "c", " ", "{BACK}", "s"];
    c.bench_function("feed re-edit reopen", |b| {
        b.iter(|| {
            let mut engine = engine_with(Context::default(), Vec::new());
            feed_all(&mut engine, &keys);
        });
    });
}

fn bench_macro_expand(c: &mut Criterion) {
    // Whole-word shortcut expanded on space (macro path).
    let keys = ["k", "o", " "];
    let shortcuts = vec![("ko".to_string(), "khong".to_string())];
    c.bench_function("feed macro expand", |b| {
        b.iter(|| {
            let mut engine = engine_with(Context::default(), shortcuts.clone());
            feed_all(&mut engine, &keys);
        });
    });
}

fn bench_free_mark_word(c: &mut Criterion) {
    // Free-mark ON keeps a pending tone across the final
    // ("masc" path free-mark hot path).
    let keys = ["m", "a", "s", "c", "h"];
    let ctx = Context {
        free_mark: true,
        ..Context::default()
    };
    c.bench_function("feed free-mark word", |b| {
        b.iter(|| {
            let mut engine = engine_with(ctx, Vec::new());
            feed_all(&mut engine, &keys);
        });
    });
}

fn bench_english_passthrough(c: &mut Criterion) {
    // E mode passes everything through literally (fast path).
    let keys = ["o", "f", "f", "i", "c", "e", " "];
    let ctx = Context {
        mode: Mode::E,
        ..Context::default()
    };
    c.bench_function("feed english passthrough", |b| {
        b.iter(|| {
            let mut engine = engine_with(ctx, Vec::new());
            feed_all(&mut engine, &keys);
        });
    });
}

criterion_group!(
    benches,
    bench_telex_tone_word,
    bench_vni_tone_word,
    bench_reedit_reopen,
    bench_macro_expand,
    bench_free_mark_word,
    bench_english_passthrough
);
criterion_main!(benches);
