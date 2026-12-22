//! `ek-pairs`: for `tools/build_dict.py`. Reads one lower-case word per
//! line and prints `word \t reading \t tone-last|tone-early` for each one
//! whose keys also give a Vietnamese syllable in Telex.

use std::io::BufRead;

fn main() {
    for word in std::io::stdin().lock().lines().map_while(Result::ok) {
        if let Some((reading, early)) = easykey_engine::vietnamese_reading(&word) {
            let kind = if early { "tone-early" } else { "tone-last" };
            println!("{word}\t{reading}\t{kind}");
        }
    }
}
