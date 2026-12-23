# EasyKey — Product requirements

This file says **what** EasyKey must be. How it behaves is in
[`spec.md`](spec.md), how it is built in
[`architecture.md`](architecture.md).

"2.0" is this product, "1.x" and "Legacy" are EasyKey Legacy. Facts about
1.x come from watching the released program, never from its source.
What was not seen is marked **UNOBSERVED**. Requirement IDs are stable.

---

## 1. Product identity and naming

| ID | Requirement |
|---|---|
| R-NAME-1 | 2.0 is a separate product from 1.x for its whole life. Until the rename (R-NAME-3) it ships from the EasyKey2 repos (GitHub `iamcino/EasyKey2`, GitLab `cino-group/easykey2`); after it, from `iamcino/EasyKey` and `cino-group/easykey`. |
| R-NAME-2 | The product is called **EasyKey** everywhere a person sees it: windows, installer, Start menu, the Windows keyboard list, Apps & features. Never "EasyKey 2.0"; 2.0 is only the version number, shown where a version is asked for. 1.x is **EasyKey Legacy**. "2.0" stays in these documents to tell the two apart. Internal names (R-NAME-5) do not change. |
| R-NAME-3 | The rename happens in two steps. **Step 1**, together with the Legacy 1.6.0 release: the 1.x repos are renamed to GitHub `iamcino/EasyKey-Legacy` and GitLab `cino-group/easykey-legacy`, and the 1.x product is shown as **EasyKey Legacy**. 1.6.0's updater points at the new Legacy names directly. **Step 2**, about one week later: the 2.0 repos take the names GitHub `iamcino/EasyKey` and GitLab `cino-group/easykey`. 2.0 (under PolyForm Shield 1.0.0) is shown as **EasyKey** (R-NAME-2). |
| R-NAME-4 | After step 2, 1.x clients at 1.5.1 or earlier (never updated to 1.6.0) still poll `github.com/iamcino/EasyKey` and `gitlab.com/cino-group/easykey`, which are now the 2.0 repos; the GitHub and GitLab redirects are gone. They must find nothing to install there and simply stay on their version. So the 2.0 repos and releases, from the first commit, never carry: (a) a `version.json` with a `latestWinVersion` key, at the default-branch root or as a release asset; (b) a release asset named exactly `EasyKey.exe` (or `EasyKey.exe.sha256`); (c) a tag or release numbered 1.x. The 2.0 manifest and installer use other names (R-UPD-6). |
| R-NAME-5 | 2.0 reuses no 1.x identifier: no `HKCU\Software\EasyKey` settings root, no `Run\EasyKey` value name, no `%LOCALAPPDATA%\Programs\EasyKey` install dir, no 1.x mutex/AUMID. The one exception is the image name `EasyKey.exe`: Legacy gives it up in the release before 2.0.0, and copies that still have it are told apart by their folder (R-ARCH-4). Exact 2.0 names are set in `architecture.md` §7 as proposals. The owner may rename them before the first release. |
| R-NAME-6 | 2.0 reads 1.x state for **detection** (is Legacy installed, is it running) and, only when the user opts in, for **settings import** (§3A). It never writes, renames or deletes 1.x state. |

## 2. Licence and clean-room boundary

| ID | Requirement |
|---|---|
| R-LIC-1 | 2.0 code is new, so the owner may choose its licence: PolyForm Shield 1.0.0. Clean-room parts are written only from the current docs and the corpus. Code in 1.x that is not the owner's own is never opened. |
| R-LIC-2 | The exceptions are the owner's own 1.x code for **game mode, password-field detection and mixed E-V mode**. It may be ported, but only these three features, and only code the owner alone wrote. For how text reaches browsers and how the hook stays alive, the owner allowed reading the code the owner alone wrote, and its tests: only the behaviour is taken over, no code. Everything else stays clean-room. |
| R-LIC-3 | 1.x release tooling (GPLv3 repo) is not copied into 2.0. 2.0 release tooling is written fresh or taken from a source with a compatible licence. |

## 3. Transition from 1.x (move_offered)

The move offer ships in **Legacy 1.6.0**.

| ID | Requirement |
|---|---|
| R-TRANS-1 | No forced migration. A 1.x user who does nothing stays on 1.x/Legacy and keeps receiving Legacy updates. |
| R-TRANS-2 | Moving never requires a settings carry-over, and 1.6.0 carries nothing. 2.0 may import Legacy settings on the user's explicit opt-in, after install (§3A). |
| R-TRANS-3 | The move offer ships in **1.6.0**. It includes the VNI `tie61ng1 → tiếng` fix. |
| R-TRANS-4 | **move_offered**: the Legacy release manifest carries a remote boolean `move_offered`. While it is false or absent, 1.6.0 shows no move choice, or stay only. When it is true, 1.6.0 shows the stay-Legacy vs move-to-2.0 choice. The flag lets the owner protect Legacy users from a bad 2.0, and it doubles as the 2.0 kill switch for new moves. |
| R-TRANS-5 | The choice has no preselected answer. Dismissing it is not a choice, and the choice is shown again on next launch until one is made. After a choice it is never asked again and never switches by itself. A later manual change, if one is offered, is an explicit user action in settings and never an updater decision. |
| R-TRANS-6 | Two-phase handoff with crash finalize: pin `unset → moving → moved`. `moved` is written only after the 2.0 installer exits 0 and the 2.0 install is detected. On next launch, `moving` with 2.0 present finalizes to `moved`, and `moving` with 2.0 absent rolls back to `unset`. |
| R-TRANS-7 | The move prompt warns users that self-signed 2.0 is blocked under Smart App Control (SAC) and shows SmartScreen warnings. It also warns that a UAC prompt is coming, because 2.0 installs per-machine. |
| R-TRANS-8 | The handoff verifies the 2.0 installer: sha256 against the release `SHA256SUMS.txt` plus the pinned signer thumbprint. On mismatch it refuses and stays `unset`. |
| R-TRANS-9 | 1.6.0 is Legacy work, outside this repo. This repo pins only its observable contract (R-TRANS-4..8) and the 2.0 side (installer detection, double-composition guard). |

## 3A. Settings migration from Legacy (opt-in)

Design:
[`design/settings-migration.md`](design/settings-migration.md).

| ID | Requirement |
|---|---|
| R-MIG-1 | 2.0 **offers** to import Legacy settings. The import runs only on an explicit user action: a toggle in onboarding (off by default) or Settings › Advanced. It never runs automatically, silently, or by default. |
| R-MIG-2 | The importer is **read-only on Legacy**: it opens `HKCU\Software\EasyKey` for read only and never writes, renames or deletes Legacy state. Going back to Legacy always finds Legacy settings unchanged. |
| R-MIG-3 | A **preview** lists what will be imported, what stays at the 2.0 value, and what is not imported with the reason, before anything changes. Cancel, Esc and X import nothing. |
| R-MIG-4 | **Carries:** input method, code table, V/EV/E mode, free-mark, the shortcut list (merged, 2.0 wins on collision), per-app mode and code table, and typing toggles whose meaning is unchanged in 2.0. Each item is carried only once its Legacy encoding is known from observation. |
| R-MIG-5 | **Never carries:** autostart, install location, update settings and channel, 1.6.0 pin state, run-as-administrator, hotkey bindings (shown as hints), window/UI state, and anything whose encoding is UNOBSERVED. |
| R-MIG-6 | Apply is **two-phase and crash-safe**: backup, then `applying`, then apply, then `applied`. An interrupted apply rolls back on the next start and is never re-applied automatically. |
| R-MIG-7 | **Rollback:** "Undo last import" restores the backed-up 2.0 values exactly and removes the shortcuts the import added. Legacy, untouched, is the rollback that always works. |
| R-MIG-8 | Re-running the import is idempotent. Migration logs carry item names, actions and counts only, never shortcut text, app names or values. |
| R-MIG-9 | Clean-room: the Legacy value map comes only from comparing the registry before and after a change. No guessed encoding is ever read (rule M0). |

## 4. Packaging, signing, distribution

| ID | Requirement |
|---|---|
| R-PKG-1 | Direct download only, one classic **per-machine** installer plus one updater, published on GitHub Releases (GitLab mirrors the source). |
| R-PKG-2 | **No paid certificate.** Every PE (installer, shell exe, TIP DLL, updater) is **self-signed** with the owner's house identity, and the thumbprint is pinned in the updater. |
| R-PKG-3 | **No Microsoft Store TSF and no Store edition.** No pure MSIX, because MSIX cannot load a TSF DLL into other processes. No hook-only Store edition. |
| R-PKG-4 | Named accepted scope, stated in the user notice and install flow and never worked around: SAC-enforced PCs block 2.0, and SmartScreen shows "unknown publisher" on every release. |
| R-PKG-5 | Build to the Store MSI/EXE listing contract anyway: silent install switch, offline installer with no downloader stub, versioned immutable release URLs, every PE signed by one identity that can sign with RSA. A paid certificate then only means signing again. |
| R-PKG-6 | The installer registers an Uninstall entry (1.x has none) under the fixed subkey `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\EasyKey` (64-bit view, final). It writes that key only as the last install step, after TSF registration succeeded, and exits 0 only then; Legacy 1.6.0 hard-codes this name to detect a completed move (§3, `architecture.md` §12). It installs the TIP into a **versioned folder** and never overwrites a loaded DLL in place. It registers and unregisters COM + TSF profile + categories, and uninstall leaves no TSF residue (verified from a fresh process). |
| R-PKG-7 | The installer detects Legacy. It offers to remove Legacy's autostart (Run value) and never deletes Legacy files or settings. |
| R-PKG-8 | Per-release VirusTotal report covering every shipped PE (installer, exe, TIP DLL), plus `SHA256SUMS.txt` and an attestation. |

## 5. Updater

| ID | Requirement |
|---|---|
| R-UPD-1 | Checks the 2.0 release manifest at startup and every 6 hours while the user setting is on (default on). It can also check on demand from Settings. |
| R-UPD-2 | Nothing installs without the user's click ("Chưa bấm thì chưa có gì được cài"). |
| R-UPD-3 | Before install, verify sha256 against the manifest and the Authenticode signer against the pinned self-signed thumbprint. On failure: delete the file, show the error state, offer no install action, and change nothing. |
| R-UPD-4 | Bad-version flag: if the manifest marks the running version bad, the shell sets the per-user **pass-through** kill switch, so the TIP stops composing, and it offers the fixed version. Recovery is fix-forward only. There is no downgrade path. |
| R-UPD-5 | The 2.0 updater serves only the 2.0 channel. A package not signed with the pinned identity, or from another channel's manifest, is refused. |
| R-UPD-6 | Update file names and location: the 2.0 manifest has its own name (for example `easykey-update.json`, never `version.json`) and no `latestWinVersion` key; the installer asset is named like `EasyKey-Setup-<2.x version>.exe`, never `EasyKey.exe`; tags are 2.x. The updater uses the final URL `github.com/iamcino/EasyKey/releases/latest/download/<manifest>` (GitLab `cino-group/easykey` as second host) from the first build, because those names become 2.0's at rename step 2 (R-NAME-3). |

## 6. Architecture requirements

| ID | Requirement |
|---|---|
| R-ARCH-1 | **TSF-primary:** a TSF text input processor (TIP) is the core path. It composes through the host text store, and its real word boundaries feed the dictionary layer. |
| R-ARCH-2 | **Hook fallback in the same product only:** a low-level keyboard hook + SendInput path for surfaces with no TSF text store. Exactly one path owns a composition. The path is decided at focus or composition start and never switches mid-composition. Tray and Settings show the active path and the reason for it. |
| R-ARCH-3 | One **pure Rust engine crate** with no OS calls, shared by both shells. Corpus cases run against the engine directly. The shells are thin OS adapters. |
| R-ARCH-4 | **Double-composition guard:** 2.0 refuses to compose while a Legacy process runs, detected by the name of its program, in any folder but those of our own versions. It shows a notice instead. |
| R-ARCH-5 | **Ported owner-code features** inside the 2.0 architecture: game mode, password-field detection, mixed E-V (R-LIC-2). Their 2.0 behavior is pinned by observed cases (`spec.md` §3.9-3.11). |
| R-ARCH-6 | **EasyKey chooses itself:** the text service only types while EasyKey is the keyboard chosen in Windows, so the shell chooses it, for apps that were open before too. It does so over the Vietnamese keyboards of Windows too. A keyboard the person chooses by hand stays, and so does one for Chinese, Japanese or Korean. A setting turns this off. |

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
| R-PDICT-1 | An optional, user-owned word list with kinds `keep` (always as typed), `vi` (accept as Vietnamese) and `en` (English in EV). It is **off by default**. While it is off, no file exists and behavior equals the bundled dictionaries alone. |
| R-PDICT-2 | **On-device only.** It is stored in `%LOCALAPPDATA%` (never Roaming), never synced, uploaded or sent in any request, and never included in telemetry, which does not exist (R-PRIV-1). |
| R-PDICT-3 | **User-owned:** a plain UTF-8 v1 text file the user can read, edit, export, import and delete. EasyKey writes it atomically and keeps one backup generation. A bad file keeps the last good snapshot and never disables typing. |
| R-PDICT-4 | Entries are added **only by explicit user action**: in Settings, by import, or by a confirmed quick add. The only thing EasyKey records by itself is R-PDICT-9, in a file of its own. |
| R-PDICT-5 | **Privacy boundary:** plaintext lives only in the file and the shell process. TIPs in host processes receive a keyed-hash snapshot, so host crash dumps carry no word list. No word or entry appears in any EasyKey log. |
| R-PDICT-6 | **Precedence:** password-field raw and E mode come first, then the private dictionary, then the bundled dictionaries, then the syllable gate. Matching is whole-word, NFC and case-insensitive. It is full on the TSF path and best-effort on the hook fallback (named). |
| R-PDICT-7 | **Import/export** in the v1 format through the standard file dialogs only, with a preview, Merge (default) or Replace all (confirmed, backed up), and invalid lines reported. |
| R-PDICT-8 | The lookup is once per word boundary, allocation-free, and within the C-PERF bar at 50 000 entries. |
| R-PDICT-9 | **Words taken back with Esc.** With the setting on (**off by default**), a word the user returns to its keys with Esc is remembered: the word and a count, on this computer only, never from a password field. Next time EasyKey leans to English for it, unless the word before is Vietnamese. The user can see and remove every remembered word. |

## 8. Performance and resource priorities

**Speed > memory safety > low
resource use**, in that order. **No size budget.**

| ID | Requirement |
|---|---|
| R-PERF-1 | Speed first. Per-keystroke engine work is bounded and allocation-free on the hot path. Composition latency is measured in CI (`spec.md` §7 gate C-PERF). Dictionary lookups are in-memory, with no disk I/O per keystroke. |
| R-PERF-2 | Memory safety second. The engine and the shell logic are safe Rust. `unsafe` is confined to the thin Win32/COM FFI boundary, and each block carries a safety comment. A panic must never cross FFI into a host process: the TIP catches it and goes pass-through, and so do the keyboard and mouse hooks. The engine forbids `unsafe`, and `random_keys.rs` types nonsense at it in every setting. |
| R-PERF-3 | Low resource third. No polling loops (event-driven only). The idle tray process wakes zero times per second while idle. The TIP holds no per-host memory beyond composition state and a shared read-only dictionary mapping. |
| R-PERF-4 | **No size budget.** Binary, installer and dictionary size are never traded against R-PERF-1..3. A size reduction that costs speed, safety or resource use is rejected. What costs none of them is taken: the Asian word lists of a text library are left out (`tools/trim_icu_data.py`), and the installer holds its files compressed with what Windows has built in. |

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
| R-UI-1 | Solid dark/light shell for Settings, onboarding and dialogs, in Rust + Slint, reusing the cino-ui kit. The layout is EasyKey's own: one small window that shows what is in use, for people who set it once and forget it. A click on the tray icon opens it there; the native menu only opens the window and exits. |
| R-UI-2 | Vietnamese and English for every string, using 1.x shipped vocabulary. The copy inventory IDs are stable. |
| R-UI-3 | The UX rules UX-IME-01, UX-DIALOG-01, UX-FOCUS-01, UX-ANNOUNCE-01 and UX-MOTION-01 are behavior tests. Screenshots do not close them. |
| R-UI-4 | The 1.x UI is unchanged by 2.0. The 1.6.0 transition dialog is Legacy work using the 1.x theme helper. |

## 11. Privacy

| ID | Requirement |
|---|---|
| R-PRIV-1 | No keystroke, composition, dictionary, private-dictionary, migration or per-app data leaves the device. The only network traffic is the update manifest and package download, which carry no user content. |
| R-PRIV-2 | No logging of composed text. Password fields: no composition, no shortcut expansion, nothing logged (fail-safe raw). |
| R-PRIV-3 | A privacy page is drafted in the repo. |

## 12. Explicit non-goals

- No Microsoft Store, MSIX, or Store TSF (R-PKG-3).
- No paid code-signing certificate (R-PKG-2).
- No automatic or silent settings import, and no writes to Legacy state (R-MIG-1, R-MIG-2).
- No automatic learning into the private dictionary (R-PDICT-4), and none from typed text other than the words of R-PDICT-9.
- No early rename (R-NAME-2).
- No binary-size optimisation work (R-PERF-4).
- No cloud dictionary, cloud spell check, or telemetry (R-DICT-2).

## 13. Open points

1. Final 2.0 identifiers: settings root, exe name, Run value, install dir (proposals in `architecture.md` §7). The Uninstall subkey is fixed: `EasyKey`.
2. Which reading an EN-VI pair takes when there is no previous word: the defaults are in `spec.md` §4.2, the list is still being reviewed.
3. Whether Settings offers a "go back to Legacy" control (R-TRANS-5 allows only an explicit user action).
4. Standard-user accounts without admin: they stay on Legacy, or 2.0 offers hook-only per-user mode. Default here: stay on Legacy, and the move prompt says why.
5. Legacy registry encodings still UNOBSERVED (VNI `vInputType`, `vFreeMark` ON, `macroData`, `smartSwitchKey`): they must be observed before R-MIG-4 carries them.
6. Whether the game-mode app list carries in the import (default: no, names shown only).
