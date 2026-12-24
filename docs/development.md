# Development

How to build, test and release EasyKey. What it does is in [`spec.md`](spec.md), how the parts fit together in [`architecture.md`](architecture.md).

## What you need

- Rust, at least the version in `rust-version` of [`Cargo.toml`](../Cargo.toml).
- Python 3.12 for the typing cases and the packaging tools.
- Windows 10 or 11 with the Visual Studio C++ build tools for the app, the text service and the installer. The typing engine builds and runs its tests on any system.

## Build and test

```bash
sh tools/check.sh                                  # engine, typing cases, word lists; any system
cargo test -p easykey2                             # the app
cargo build --release -p easykey2 -p easykey-tip   # Windows
```

The typing tests in `crates/easykey-tip/tests/typing.rs` press real keys in real windows. They need an installed EasyKey and take over the keyboard, so run them on a computer that you do not need meanwhile:

```bash
cargo test -p easykey-tip --test typing -- --ignored --nocapture
```

A wrong word becomes a case in [`corpus`](../corpus/README.md) first, then a fix.

## What runs on GitHub

| Workflow | Checks |
|---|---|
| `corpus` | the format of the typing cases |
| `perf` | every typing case against the engine, and the time for each key |
| `windows` | the app, the installer with an update and a broken package, the ARM64 package, and typing in text boxes, Edge, 32-bit apps and Store apps |
| `release` | builds and signs a release from a tag |

The `notepad` job of `windows` types into Notepad on an ARM64 computer. Start it by hand: other windows of that computer sometimes take the keyboard.

## Make a package

```bash
python tools/package.py --cert <thumbprint> --dev
```

`--cert` is the SHA-1 thumbprint of a code signing certificate in `CurrentUser\My`. The app accepts updates signed with that certificate only. The result is in `dist/`.

## Release

1. Set `version` in `Cargo.toml`.
2. Write what is new in `docs/release-notes.md`, the page on GitHub, and `docs/release.json`, the few lines the app shows.
3. Push the tag `v<version>` from `main`. The workflow needs the secrets `EASYKEY_CERT_PFX`, a base64 `.pfx`, and `EASYKEY_CERT_PASSWORD`.
4. Check the draft release: two installers, `easykey-update.json` and `SHA256SUMS.txt`. Then publish it. Nobody is offered the new version before that.

If a released version turns out bad, add it to `bad_versions` in `docs/release.json` and release a fixed one. The bad version then stops typing and offers the update.

A release never holds a file called `EasyKey.exe` or `version.json`, and no tag begins with `v1`: old copies of EasyKey Legacy look for these in this repository.
