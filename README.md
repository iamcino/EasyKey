# EasyKey

A Vietnamese input method for Windows, written from scratch in Rust.

- One typing engine without system calls, checked against about 1,000
  typing cases.
- A Windows text service (TSF) types in most apps. A keyboard hook in the
  same product covers the apps a text service cannot reach.
- English and Vietnamese dictionaries on your computer. Nothing you type
  is sent anywhere.

In development: there is no release to install yet. For daily use, take
[EasyKey Legacy](https://github.com/iamcino/EasyKey-Legacy).

## Layout

| Folder | Holds |
|---|---|
| `crates/easykey-engine` | the typing engine and its dictionaries |
| `crates/easykey-tip` | the Windows text service |
| `crates/easykey2` | the app: tray, settings, keyboard hook |
| `crates/easykey-install`, `crates/easykey-setup` | installer and updater |
| `corpus` | typing cases and their checker |
| `docs` | [requirements, behavior and architecture](docs/README.md) |

## Build and test

```bash
cargo test -p easykey-engine
sh corpus/run-checker.sh
cargo build --release -p easykey2 -p easykey-tip   # Windows only
```

EasyKey shares no code with EasyKey Legacy: it is written from these docs
and the cases in `corpus`, never from the Legacy source.

## License

Source-available under the [PolyForm Noncommercial License 1.0.0](LICENSE).
Commercial use needs Cino's written permission.

The English word list in `crates/easykey-engine/data/` comes from SCOWL,
under its own terms:
[`SCOWL-COPYRIGHT`](crates/easykey-engine/data/SCOWL-COPYRIGHT).
