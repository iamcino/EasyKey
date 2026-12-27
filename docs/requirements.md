# EasyKey — Product requirements

This file says **what** EasyKey must be. How it behaves is in
[`spec.md`](spec.md), how it is built in
[`architecture.md`](architecture.md).

"2.0" is this product, "1.x" and "Legacy" are EasyKey Legacy. Facts about
1.x come from watching the released program. Requirement IDs are stable. A
requirement marked *Planned* is not in the product yet.

---

## 1. Product identity and naming

| ID | Requirement |
|---|---|
| R-NAME-1 | EasyKey is a separate product from EasyKey Legacy. Its repository is `iamcino/EasyKey` on GitHub. |
| R-NAME-2 | The product is called **EasyKey** everywhere a person sees it: windows, installer, Start menu, the Windows keyboard list, the apps list. Never "EasyKey 2.0"; 2.0 is only the version number, shown where a version is asked for. 1.x is **EasyKey Legacy**. In these documents "2.0" only tells the two apart. |
| R-NAME-3 | EasyKey Legacy moved to `iamcino/EasyKey-Legacy` on GitHub and `cino-group/easykey-legacy` on GitLab. Its updater goes there directly since 1.6.0, so the name `iamcino/EasyKey` is free for 2.0. |
| R-NAME-4 | Copies of 1.5.1 and earlier still ask `iamcino/EasyKey` for updates. They must find nothing to install and simply stay on their version. So this repository and its releases never carry: (a) a `version.json` with a `latestWinVersion` key; (b) a release asset named `EasyKey.exe` or `EasyKey.exe.sha256`; (c) a tag or release numbered 1.x. |
| R-NAME-5 | 2.0 reuses no identifier of 1.x: not its settings root, autostart value, install folder, mutex or AppUserModelID. The one exception is the image name `EasyKey.exe`: Legacy gave it up in 1.6.6, and older copies are told apart by their folder (R-ARCH-4). The names are in `architecture.md` §7. |
| R-NAME-6 | 2.0 reads the state of 1.x only to **detect** it (is it installed, is it running) and, once built, for a **settings import** the user asks for (§3A). It never writes, renames or deletes that state. The installer may stop Legacy from starting with Windows, only when the user ticks it (R-PKG-7). |

## 2. Licence and clean-room boundary

| ID | Requirement |
|---|---|
| R-LIC-1 | All code is new and under PolyForm Shield 1.0.0. It is written only from these documents and the corpus. Code in 1.x that comes from other authors is never opened. |
| R-LIC-2 | The author of 1.x may bring over what they alone wrote: game mode, password-field detection and the mixed mode. For how text reaches browsers and how the hook stays alive, only the behaviour is taken over. No code of 1.x is in this repository. |
| R-LIC-3 | The release tooling of 1.x (GPLv3) is not copied. The tooling here is written new. |

## 3. Moving from EasyKey Legacy

| ID | Requirement |
|---|---|
| R-TRANS-1 | No forced migration. A Legacy user who does nothing stays on Legacy and keeps receiving its updates. |
| R-TRANS-2 | Moving never requires carrying settings over. |
| R-TRANS-3 | The offer to move is part of Legacy, from 1.6.0. |
| R-TRANS-4 | Legacy shows the choice between staying and moving only while its own release manifest says so (`move_offered`). This protects Legacy users from a bad release of 2.0. |
| R-TRANS-5 | The choice has no preselected answer. Dismissing it is not a choice. After a choice it is never asked again and never switches by itself. |
| R-TRANS-6 | Legacy counts a move as done only when the 2.0 installer exited 0 and the Uninstall entry of R-PKG-6 is there. Anything else goes back to "not moved". |
| R-TRANS-7 | The offer says beforehand that self-signed software does not run under Smart App Control, that SmartScreen will warn, and that an administrator prompt is coming. |
| R-TRANS-8 | Legacy verifies the 2.0 installer against `SHA256SUMS.txt` and the pinned signer, and refuses it on a mismatch. |
| R-TRANS-9 | This repository holds only the 2.0 side: the installer, the Uninstall entry and the double-composition guard (R-ARCH-4). |

## 3A. Settings from EasyKey Legacy (planned)

Not in 2.0.0. Design:
[`design/settings-migration.md`](design/settings-migration.md).

| ID | Requirement |
|---|---|
| R-MIG-1 | 2.0 **offers** to import Legacy settings. The import runs only when the user asks for it, never automatically, silently or by default. |
| R-MIG-2 | The importer is **read-only on Legacy**: it reads the file that Legacy writes for it and never writes, renames or deletes Legacy state. Going back to Legacy always finds Legacy settings unchanged. |
| R-MIG-3 | A **preview** lists what will change before anything changes. Cancel, Esc and X import nothing. |
| R-MIG-4 | **Carries:** input method, code table, V/EV/E mode, free-mark, the shortcut list (merged, 2.0 wins on collision), per-app mode and code table, and typing toggles whose meaning is unchanged in 2.0. |
| R-MIG-5 | **Never carries:** autostart, install location, update settings and channel, the answer to the move offer, run-as-administrator, hotkey bindings (shown as hints), window/UI state, and anything that EasyKey does not know. |
| R-MIG-6 | Apply is **one write** of the settings file, together with what is needed to undo it. An interrupted import leaves the settings as they were. |
| R-MIG-7 | **Undo** takes back what the import changed and the shortcuts it added. What the person changed since then stays. |
| R-MIG-8 | Re-running the import is idempotent. Migration logs carry item names, actions and counts only, never shortcut text, app names or values. |
| R-MIG-9 | Clean-room: Legacy translates its settings itself, into a format agreed by both. EasyKey never reads how Legacy stores them. An unknown value is skipped. |

## 4. Packaging, signing, distribution

| ID | Requirement |
|---|---|
| R-PKG-1 | Direct download only, one classic **per-machine** installer for x64 and one for ARM64, published on GitHub Releases. |
| R-PKG-2 | **No paid certificate.** Every program file is **self-signed** with one house certificate, and its thumbprint is pinned in the updater. |
| R-PKG-3 | **No Microsoft Store edition.** An MSIX package cannot load a text service into other processes. |
| R-PKG-4 | Accepted and stated openly, never worked around: Smart App Control blocks EasyKey, and SmartScreen shows "unknown publisher". |
| R-PKG-5 | The installer still meets the listing rules of the Store for classic installers: a silent switch, no downloader stub, versioned URLs that never change, one signing identity that can use RSA. A paid certificate then only means signing again. |
| R-PKG-6 | The installer writes the Uninstall entry `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\EasyKey` (64-bit view, final name) as its last step, after the text service is registered, and exits 0 only then; Legacy looks for it to see that a move finished. It installs into a **versioned folder** and never overwrites a loaded DLL in place. Uninstalling leaves nothing of the text service behind. |
| R-PKG-7 | The installer detects Legacy. It offers to start with Windows in its place, and never deletes files or settings of Legacy. |
| R-PKG-8 | Every release has `SHA256SUMS.txt` and a build attestation for the installers. |

## 5. Updater

| ID | Requirement |
|---|---|
| R-UPD-1 | Checks the release manifest at startup, every 6 hours and 1, 5 and 30 minutes after a failure while the setting is on (default on), and on demand from Settings. |
| R-UPD-2 | Nothing installs without the user's click, unless they switch on "Install updates automatically" (default off). Then a new version installs while nobody uses the PC, with no window and no UAC prompt. |
| R-UPD-3 | Before install, verify sha256 against the manifest and the Authenticode signer against the pinned self-signed thumbprint. On failure: delete the file, try the other host, then say why, offer to try again or to download by hand, and change nothing. |
| R-UPD-7 | An update is finished when the new version runs. An old shell that hangs is ended; if that fails, or the new one does not start, the update says so. |
| R-UPD-8 | Every failure has its reason on the screen and a line in `update.log` on the PC. |
| R-UPD-4 | If the manifest marks the running version as bad, EasyKey stops typing (the **pass-through** switch) and offers the fixed version. There is no downgrade path. |
| R-UPD-5 | A package that is not signed with the pinned certificate, or not at the release address of its version, is refused. |
| R-UPD-6 | The manifest is `easykey-update.json` and has no `latestWinVersion` key. The installers are `EasyKey-Setup-<version>.exe` and `EasyKey-Setup-<version>-arm64.exe`. Tags are 2.x or later. The manifest is read from `github.com/iamcino/EasyKey/releases/latest/download/` and from the same project on GitLab, and the newer one counts. |

## 6. Architecture requirements

| ID | Requirement |
|---|---|
| R-ARCH-1 | **TSF-primary:** a TSF text input processor (TIP) is the core path. It composes through the host text store, and its real word boundaries feed the dictionary layer. |
| R-ARCH-2 | **Hook fallback in the same product only:** a low-level keyboard hook + SendInput path where there is no TSF text store. Exactly one path owns a composition. The path is decided at focus or composition start and never switches mid-composition. Settings shows the active path and the reason for it. |
| R-ARCH-3 | One **pure Rust engine crate** with no OS calls, shared by both shells. Corpus cases run against the engine directly. The shells are thin OS adapters. |
| R-ARCH-4 | **Double-composition guard:** 2.0 refuses to compose while a Legacy process runs, detected by the name of its program, in any folder but those of our own versions. It shows a notice instead. |
| R-ARCH-5 | Game mode, password-field detection and the mixed mode work on both paths. Their behavior is pinned in `spec.md` §3.9-3.11. |
| R-ARCH-6 | **EasyKey chooses itself:** the text service only types while EasyKey is the keyboard chosen in Windows, so the shell chooses it, for apps that were open before too. It does so over the Vietnamese keyboards of Windows too. A keyboard the person chooses by hand stays, and the mode goes with it: English under ENG, Vietnamese under VIE. One for Chinese, Japanese or Korean stays too. The person can have EasyKey put the other keyboards under Vietnamese and English (US) away; they come back when the setting goes off or EasyKey is removed. A setting turns this off. |
| R-ARCH-7 | **Digits stay digits where EasyKey does not type:** behind EasyKey lies the US layout, never the Vietnamese one of Windows, whose number row has ă â ê. The sign-in screen uses it for the PIN. EasyKey never leads an app to the Vietnamese layout, unloads it where it is in no list of the person, and puts its own keyboard back under Vietnamese where that list lost it. |

## 7. Dictionaries (EN / VI / EN-VI, on-device)

| ID | Requirement |
|---|---|
| R-DICT-1 | 2.0 ships three dictionaries with the product: **English**, **Vietnamese**, **English-Vietnamese**. |
| R-DICT-2 | Fully **on-device**. Lookup never leaves the machine, there is no telemetry, and no network call depends on what the user types. |
| R-DICT-3 | Roles: (a) Vietnamese syllable inventory gates composition; (b) English dictionary words restore to literal typing; (c) mixed context, meaning surrounding words disambiguate EN vs VI in mixed text. |
| R-DICT-4 | Both paths. The hook fallback cannot see the document, so there the dictionaries work on the words typed since the last click or focus change. |
| R-DICT-5 | Where 2.0 deliberately departs from a 1.3.8 quirk because of the dictionary layer (for example `mask→mák`), the departure is pinned by a 2.0 corpus case. The 1.x row stays as the 1.3.8 record. A silent divergence is a fail. |
| R-DICT-6 | The dictionary data source and its licence must allow redistribution in a product under PolyForm Shield, also for commercial use. Sources: generated VI syllable inventory, SCOWL (size 60) for EN, EN-VI pairs computed from both (`spec.md` §4.4). |

## 7A. Private dictionary (optional, on-device)

Design:
[`design/private-dictionary.md`](design/private-dictionary.md).

| ID | Requirement |
|---|---|
| R-PDICT-1 | An optional, user-owned word list with kinds `keep` (always as typed), `vi` (accept as Vietnamese) and `en` (English in EV). It is **off by default**; the first word the user enters, or a file they load, turns it on. While it is off, no file exists and behavior equals the bundled dictionaries alone. |
| R-PDICT-2 | **On-device only.** It is stored in `%LOCALAPPDATA%` (never Roaming), never synced, uploaded or sent in any request, and never included in telemetry, which does not exist (R-PRIV-1). |
| R-PDICT-3 | **User-owned:** a plain UTF-8 v1 text file the user can read, edit, copy and delete. EasyKey writes it atomically and keeps one backup generation. A bad file keeps the last good snapshot and never disables typing. |
| R-PDICT-4 | Entries are added **only by the user**, in Settings or in the file. The only thing EasyKey records by itself is R-PDICT-9, in a file of its own. |
| R-PDICT-5 | **Privacy boundary:** plaintext lives only in the file and the shell process. TIPs in host processes receive a keyed-hash snapshot, so host crash dumps carry no word list. No word or entry appears in any EasyKey log. |
| R-PDICT-6 | **Precedence:** password-field raw and E mode come first, then the private dictionary, then the bundled dictionaries, then the syllable gate. Matching is whole-word, NFC and case-insensitive. It is full on the TSF path and best-effort on the hook fallback (named). |
| R-PDICT-7 | **Import/export** in the v1 format through the standard file dialogs. A plain list with one word on each line can be loaded too. If the list has words already, EasyKey says how many the file has and asks: Add, where what is there wins, or Replace all, with the old list kept as the backup. Lines that cannot be read are counted and left out. |
| R-PDICT-8 | The lookup is once per word boundary, allocation-free, and within the C-PERF bar at 50 000 entries. |
| R-PDICT-9 | **Words taken back with Esc.** With the setting on (**off by default**), a word the user returns to its keys with Esc is remembered: the word and a count, on this computer only, never from a password field. Next time EasyKey leans to English for it, unless the word before is Vietnamese. The user can see and remove every remembered word. |

## 8. Performance and resource priorities

**Speed > memory safety > low
resource use**, in that order. **No size budget.**

| ID | Requirement |
|---|---|
| R-PERF-1 | Speed first. Per-keystroke engine work is bounded and allocation-free on the hot path. Composition latency is measured in CI (`spec.md` §7, C-PERF). Dictionary lookups are in-memory, with no disk I/O per keystroke. |
| R-PERF-2 | Memory safety second. The engine and the shell logic are safe Rust. `unsafe` is confined to the thin Win32/COM FFI boundary, and each block carries a safety comment. A panic must never cross FFI into a host process: the TIP catches it and goes pass-through, and so do the keyboard and mouse hooks. The engine forbids `unsafe`, and `random_keys.rs` types nonsense at it in every setting. |
| R-PERF-3 | Low resource third. No polling loops (event-driven only). The idle tray process wakes zero times per second while idle. The one exception is the wait to give back the memory of the graphics card, a look every 30 s after a window was open (`spec.md` §6.1). The TIP holds no per-host memory beyond composition state and a shared read-only dictionary mapping. |
| R-PERF-4 | **No size budget.** Binary, installer and dictionary size are never traded against R-PERF-1..3. A size reduction that costs speed, safety or resource use is rejected. What costs none of them is taken: the Asian word lists of a text library are left out (`tools/trim_icu_data.py`), and the installer holds its files compressed with LZMA2 and its own decompressor. |

## 9. Behavior compatibility

| ID | Requirement |
|---|---|
| R-COMPAT-1 | 2.0 matches the 1.x observed behavior pinned in the 1.x and probe cases, except where a dictionary rule (R-DICT-5) defines a 2.0 change. Every such change is a named corpus case. |
| R-COMPAT-2 | Known defect: VNI `tie61ng1` → `tiếng` in 2.0 (required pass). The 1.3.8 `tiêng1` rows stay as the observed record. |
| R-COMPAT-3 | Input methods: Telex, VNI, Simple Telex. Code tables: Unicode, TCVN3 (ABC), VNI Windows, Unicode combining. Modes: V / EV / E with Alt+Z cycle, per-app mode and per-app code-table memory. All are observed. |
| R-COMPAT-4 | Shortcuts (macros) with the observed trigger set, free-mark placement, Esc restore, smart typing: as pinned in `spec.md` §3. |

## 10. UI

| ID | Requirement |
|---|---|
| R-UI-1 | Settings, welcome and dialogs in Rust + Slint, with the Cino UI kit. The layout is EasyKey's own: one small window that shows what is in use, for people who set it once and forget it. A click on the tray icon opens a small panel; its native menu only opens the window and exits. |
| R-UI-2 | Vietnamese and English for every string, short and in everyday words. |
| R-UI-3 | The UX rules UX-IME-01, UX-DIALOG-01, UX-FOCUS-01, UX-ANNOUNCE-01 and UX-MOTION-01 are behavior tests. Screenshots do not close them. |
| R-UI-4 | The windows follow one of five themes, light or dark, and a seasonal theme while its season lasts (`spec.md` §6.1). |

## 11. Privacy

| ID | Requirement |
|---|---|
| R-PRIV-1 | No keystroke, composition, dictionary, private-dictionary, migration or per-app data leaves the device. The only network traffic is the update manifest and package download, which carry no user content. |
| R-PRIV-2 | No logging of composed text. Password fields: no composition, no shortcut expansion, nothing logged (fail-safe raw). |
| R-PRIV-3 | What EasyKey reads, keeps and sends is written for everyone in [`privacy.md`](privacy.md). |

## 12. Explicit non-goals

- No Microsoft Store edition (R-PKG-3).
- No paid code-signing certificate (R-PKG-2).
- No automatic or silent settings import, and no writes to Legacy state (R-MIG-1, R-MIG-2).
- No automatic learning into the private dictionary (R-PDICT-4), and none from typed text other than the words of R-PDICT-9.
- No size reduction that costs speed, safety or resource use (R-PERF-4).
- No cloud dictionary, cloud spell check, or telemetry (R-DICT-2).
