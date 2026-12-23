# EasyKey

A Vietnamese input method for Windows, written from scratch in Rust.

- One typing engine without system calls, checked against about 1,000
  typing cases.
- A Windows text service (TSF) types in most apps. A keyboard hook in the
  same product covers the apps a text service cannot reach.
- For Windows 11 on x64 and on ARM64, and in 32-bit apps on both.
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

Source-available under the [PolyForm Shield License 1.0.0](LICENSE). People and
companies use EasyKey for free, at work too. You may charge for installing it
and for support, but not resell EasyKey or build a competing product from this
code. Details, also in Vietnamese: [COMMERCIAL.md](COMMERCIAL.md).

The windows use [Cino UI](https://github.com/iamcino/Cino-UI), by the same
author. As part of EasyKey it may be used under the same terms as EasyKey.

The English word list in `crates/easykey-engine/data/` comes from SCOWL,
under its own terms:
[`SCOWL-COPYRIGHT`](crates/easykey-engine/data/SCOWL-COPYRIGHT).
