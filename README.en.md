<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/porcelain-dark.png">
  <img src="assets/logo/porcelain-light.png" width="96" alt="EasyKey">
</picture>

# EasyKey

Vietnamese typing for Windows. Turn it on once, then forget it is there.

[Tiếng Việt](README.md) · **English**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/setup-dark-en.webp">
  <img src="docs/images/setup-light-en.webp" alt="The Christmas installer of EasyKey: the V wears a red hat, and a sleigh waits below it">
</picture>

Choose the Christmas theme and the installer is a present. After the season, EasyKey goes back to the theme you had.

</div>

<div align="center">

### [Download EasyKey](https://github.com/iamcino/EasyKey/releases/latest)

Most computers take `EasyKey-Setup-….exe`. Computers with an ARM chip take the one ending in `-arm64`.

[User guide](docs/guide.md) · [Privacy](docs/privacy.md#privacy)

</div>

> [!NOTE]
> EasyKey signs itself and has no paid certificate, so Windows asks again when you open the setup: choose **More info**, then **Run anyway**. The setup needs administrator rights. It cannot run where Smart App Control is on; use [EasyKey Legacy](https://github.com/iamcino/EasyKey-Legacy) there.

---

## Just type

One sentence can hold both Vietnamese and English. EasyKey has three modes for that:

| | Mode | For |
|:---:|---|---|
| **V** | Vietnamese | writing Vietnamese |
| **EV** | Mixed | mixing the two: English words stay as they are |
| **E** | English | code and games |

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/windows-dark-en.webp">
  <img src="docs/images/windows-light-en.webp" alt="The main window of EasyKey and its small panel in the tray, in the Christmas theme">
</picture>

</div>

`Alt+Z` goes from one mode to the next. EasyKey also reads the word before to decide. The same four keys, `test`:

- type `banhs test` and get **bánh tét** (a rice cake)
- type `bafi test` and get **bài test** (a test)

Type in Telex or VNI. Write Unicode, TCVN3 or VNI Windows.

**Also inside:** shortcuts, conversion of old text, a mode for each app, a game mode. The [guide](docs/guide.md) shows how to use them.

## Why it feels light

- **It goes the way Windows goes.** EasyKey is a real Windows keyboard. It does not delete your text and type it again. It reads the keys itself only where Windows leaves no other way.
- **Under 0.05 ms a key.** While you are not typing, it uses no CPU.
- **On x64 and ARM64.** It types in 32-bit apps and Store apps too.

## Your words stay yours

The dictionaries are on your computer. EasyKey sends nothing you type, does not track you and shows no ads. In a password field it stands aside. [Read more](docs/privacy.md#privacy).

## For developers

EasyKey is written from scratch in Rust, from its [documents](docs/README.md) and about 1,000 typing cases in [`corpus`](corpus/README.md). It shares no code with EasyKey Legacy.

| Folder | Holds |
|---|---|
| `crates/easykey-engine` | the typing engine and its dictionaries |
| `crates/easykey-tip` | the Windows keyboard (TSF) |
| `crates/easykey2` | the app: window, tray, settings |
| `crates/easykey-install`, `crates/easykey-setup` | installer and updater |
| `corpus` | typing cases and their checker |

```bash
sh tools/check.sh                                  # engine and typing cases, on any system
cargo build --release -p easykey2 -p easykey-tip   # Windows only
```

How to build, test and release: [docs/development.md](docs/development.md).

Did a word come out wrong? [Tell us](https://github.com/iamcino/EasyKey/issues): the keys you typed, the word you wanted and the word you got.

## License

[PolyForm Shield 1.0.0](LICENSE), source-available. You and your company use it for free, at work too. You may charge for installing it and for support, but not resell EasyKey or build a competing product from this code. Details: [COMMERCIAL.md](COMMERCIAL.md).

The windows use [Cino UI](https://github.com/iamcino/Cino-UI), by the same author. The English word list comes from SCOWL, under [its own terms](crates/easykey-engine/data/SCOWL-COPYRIGHT).
