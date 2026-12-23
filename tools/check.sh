#!/bin/sh
# What CI checks on Linux, in about a minute. Run before a push.
set -e
cd "$(dirname "$0")/.."
cargo build -q --locked --release -p easykey-engine --bins
cargo test -q --locked -p easykey-engine
python3 corpus/checker.py --engine target/release/ek-replay
python3 tools/build_dict.py pairs target/release/ek-pairs --check
python3 tools/trim_icu_data.py --check
