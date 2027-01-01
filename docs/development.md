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
| `windows` | the app, the installer with an update, a broken package, an automatic update and an upgrade over 2.2.1, the ARM64 package, and typing in text boxes, Edge, Firefox, Notepad, 32-bit apps and Store apps |
| `release` | builds and signs a release from a tag, then tests an automatic update from the latest published release |

Each workflow runs only for changes it can say something about. Typing into real apps takes long, so `windows` does it only when a change can alter typing or a dependency changes. A pull request with a new version is compared with the release before instead. A fix for one app can keep to that app with a line in the pull request:

```
Typing: edge, firefox
```

There are `basic` (plain text boxes, and what EasyKey uses at rest), `edge`, `firefox`, `win32`, `store`, `keyboards`, `welcome` and `notepad`.

## Make a package

```bash
python tools/package.py --cert <thumbprint> --dev
```

`--cert` is the SHA-1 thumbprint of a code signing certificate in `CurrentUser\My`. The app accepts updates signed with that certificate only. The result is in `dist/`.

## Release

1. Set `version` in `Cargo.toml`.
2. Write what is new in `docs/release-notes.md`, the page on GitHub, and `docs/release.json`, the few lines the app shows.
3. Push the tag `v<version>` from `main`. The workflow needs the secrets `EASYKEY_CERT_PFX`, a base64 `.pfx`, and `EASYKEY_CERT_PASSWORD`.
4. Check the draft release: two installers, `easykey-update.json` and `SHA256SUMS.txt`, and wait for the `test-released-update` job to pass (`tools/test_released_update.py` installs the latest published release on a clean runner, serves the new signed files over local HTTPS for GitHub and GitLab, checks that a tampered package is refused, and verifies the old updater installs the new version while keeping settings and shortcuts). The draft is created even if that job fails so the files can be inspected; do not publish it until the job is green. Nobody is offered the new version before publishing.
5. Once the release is copied to GitLab, the workflow `gitlab-links` gives the files there the addresses the updater asks for, and downloads them once. It needs the secret `GITLAB_TOKEN`, a project access token of `cino-group/easykey` with the `api` scope. By hand: `python3 tools/gitlab_links.py v<version>`.

If a released version turns out bad, add it to `bad_versions` in `docs/release.json` and release a fixed one. The bad version then stops typing and offers the update.

A release never holds a file called `EasyKey.exe` or `version.json`, and no tag begins with `v1`: old copies of EasyKey Legacy look for these in this repository.
