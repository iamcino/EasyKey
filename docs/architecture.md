# EasyKey — Architecture

Requirements are in [`requirements.md`](requirements.md), behavior in
[`spec.md`](spec.md).

---

## 1. Decision and shape: TSF-primary + hook fallback (closed)

- The TSF text service is the core.
- A hook fallback exists only inside the same product.
- One pure Rust engine is shared by both shells.
- Packaging: direct download, self-signed, no Store, no
  paid certificate.

```
easykey-engine (pure Rust, no OS)        <- corpus runner
   |                     |
easykey-tip.dll        easykey (shell exe: tray, settings, hook, updater client)
 TSF text service       LL keyboard hook + SendInput fallback
 (in host process)      settings store, IPC server, Legacy guard
   \______ IPC (per-user named pipe / shared settings) ______/
easykey-setup.exe (per-machine installer)   easykey-update (verify + run setup)
```

- **Engine (`easykey-engine`):** pure Rust, no OS calls, no file I/O.
  Inputs are key events plus a `Context` (`spec.md` §1). Corpus cases
  run against it directly (R-ARCH-3).
- **TIP (`easykey-tip.dll`):** loaded in-proc into every TSF host. It
  is thin: it maps engine `Edit`s to composition ranges.
- **Shell (`EasyKey.exe`):** one per user session, at medium IL. It
  hosts the tray, Settings, the hook fallback, the settings store, the
  IPC server, the Legacy guard, the migrator, the private-dictionary
  owner and the updater client.
- **Installer / updater:** per-machine setup, plus a verify-then-run
  updater (§10-§11).

## 2. Path selection

- A TIP reports over IPC (`tip_focus`) each time the text it can write
  to gains or loses the focus: its thread's window has the focus, and
  what is focused there is a TSF document with a context.
- While one does, the TSF path owns input and the hook passes keys
  through. Everywhere else the hook types, also while other apps have an
  active TIP in the background.
- Windows does not let Store apps and other sandboxes open the pipe. They
  have one of their own (§6.1). A process that cannot open that one either
  can neither get settings nor report: its TIP stands aside and the hook
  types there.
- Older text boxes have no text store. Windows stands in for one there
  (a "transitory" context that does not claim to show all its text; the
  store of Chromium calls itself transitory too, but does claim it), but Enter, Backspace and arrow keys overtake
  the word, and the text before the caret is hidden. The TIP stands aside
  and the hook types there. The one exception is a program run as
  administrator while EasyKey is not: the hook cannot see its keys, so the
  TIP types as well as it can.
- The TIP leaves keys alone in a context whose host has switched
  keyboards off or marked it as empty (a web page outside its text
  fields).
- The keyboard and mouse hooks run on a thread of their own. Windows waits
  for them before it moves the pointer, so they must never wait for a window
  of EasyKey to draw.
- Windows removes a hook without a word when a busy computer made it answer
  late, so both are set again each time another app comes to the front.
- The address bar of Chrome and Edge puts the rest of a known address after
  the caret. The hook then selects one letter to the left before its
  Backspaces, or the first one would only remove that suggestion.
- On the desktop and in a list of files the hook leaves keys alone: a
  Backspace of its own would go to the folder before.
- Nothing polls. The app in front comes from a Windows event, and EasyKey
  Legacy is looked for each time another app comes to the front.
- If no TIP is active (no text store, elevated without TIP, console
  hosts that refuse TIPs, raw-input games), the hook path composes.
- The decision is latched per composition and never flips
  mid-composition (R-ARCH-2).
- The shell exposes `active_path`, `active_app` and `path_reason` to
  the "Typing in now" row on the Apps page.

## 3. TIP

- An in-proc COM server.
- Registered under the TSF keyboard category. Language profile vi-VN,
  plus an en-US/vi pairing for EV.
- Composition through `ITfComposition`. Boundaries come from the text
  store.
- The panic boundary goes to pass-through (R-PERF-2).
- Reads the `PassThrough` kill switch at activation (R-UPD-4).
- Installed in a versioned dir (R-PKG-6).
- Holds no plaintext user word list: only the hashed private-dictionary
  snapshot (§6.3).

## 4. Hook fallback

- WH_KEYBOARD_LL in the shell process at medium IL.
- A "Run as administrator" setting (observed in 1.x) runs the shell
  elevated so that elevated windows can be reached. The setup program,
  elevated once through UAC, registers a scheduled task
  `EasyKey2-<user SID>` that starts the installed shell with the user's
  highest rights and has no trigger. The normal start stays as it is: a
  shell without the rights runs the task and ends. An update points the
  task at the new version, and uninstalling deletes it. A missing task
  only means EasyKey runs without the rights.
- The bundled dictionaries work on the engine word buffer, which starts
  again at every click or focus change (R-DICT-4). The private
  dictionary applies best effort on the engine word buffer
  (R-PDICT-6).
- Named gaps: rewrite races, raw-input games, the secure desktop
  (unreachable).

## 5. Legacy guard

- Legacy is one file that runs from any folder. While a program named
  `EasyKey.exe` runs, or `EasyKey (1).exe` and the like, both paths go
  pass-through. That it starts with Windows does not count.
- The tray tooltip, the window and a notice say that EasyKey Legacy is running.
- Detection is read-only (R-ARCH-4, R-NAME-6).

---

## 6. IPC and runtime data

### 6.1 Settings
- The shell is the **single writer** of the settings root. TIPs read a
  settings snapshot at activation and receive change events over the
  per-user named pipe, which is ACL'd to the user's SID and integrity
  level.
- A second pipe, with `.apps` after its name, is for Store apps and other
  sandboxes. It carries the settings but never shortcuts, own words or
  what the person typed, so no app there can read them. While any of those
  matters (there are shortcuts or own words, or learning from Esc is on),
  the hook types in sandboxes and the TIP is told `pass_through`. The
  shell takes only focus reports from this pipe, and counts them for the
  process that Windows names as the sender.
- A change made in Settings, an import (§8) or an Undo takes effect
  without a restart (`spec.md` §5.1).

### 6.2 Bundled dictionaries
- Read-only data compiled into the TIP DLL. Windows shares those pages
  across host processes, and the versioned install dir versions the data
  with the code (`spec.md` §4.1).
- It is public data. Mapping it into host processes is not a privacy
  concern.

### 6.3 Private dictionary snapshot
- The shell owns the plaintext file (§7). It parses the file and builds
  one form:
  - a **keyed-hash snapshot**, the same for its own hook-path engine and
    for TIPs: SipHash-2-4 with a random 128-bit key made at every shell
    start and never stored, plus the entry kind.
- TIPs receive only the hashed form over IPC. A host crash dump
  therefore never holds the word list (R-PDICT-5).
- Lookup happens once per word boundary, is allocation-free, and stays
  inside C-PERF at 50 000 entries.
- The shell reads the files at start and whenever the Words page opens.
  Nothing polls them (R-PERF-3). On a
  parse error it keeps the last good snapshot. When the feature is
  turned off, the snapshot is unloaded everywhere.

- Words taken back with Esc (R-PDICT-9) reach the shell from its own hook,
  or from a TIP as one `word_restored` line on a short pipe connection.
  They go into `learned-words.tsv` and into the same snapshot, as `lean`.

## 7. Identifiers and storage locations

The owner may rename them before the first release (R-NAME-5).

| Item | 1.x (observed, do not reuse) | 2.0 proposal |
|---|---|---|
| Settings root | `HKCU\Software\EasyKey` | `HKCU\Software\EasyKey2` |
| Autostart | `HKCU\…\Run\EasyKey` | `HKCU\…\Run\EasyKey2` |
| Install dir | `%LOCALAPPDATA%\Programs\EasyKey` | `%ProgramFiles%\EasyKey\<version>\` |
| Image | `EasyKey.exe` | `EasyKey.exe`, `easykey-tip.dll` |
| Update package | — | `%LOCALAPPDATA%\EasyKey\update\` |
| Kill switch | — | `HKCU\Software\EasyKey2` `PassThrough` (DWORD) and `PassThroughFor` (the version it was set for) |
| Files still in use | — | `%ProgramFiles%\EasyKey.old\`, deleted at the next restart |
| Uninstall key | none | `HKLM\…\Uninstall\EasyKey` (**final**; Legacy 1.6.0 hard-codes it) |
| Migration state | — | `HKCU\Software\EasyKey2\Migration` (`State`, `Backup`, `AppliedAt`, `SourceVersion`, `Items`) |
| Per-user data dir | — | `%LOCALAPPDATA%\EasyKey\` (never `%APPDATA%`, which roams) |
| Migration backups | — | `%LOCALAPPDATA%\EasyKey\migration\backup-<UTC>.json` (newest kept) |
| Private dictionary | — | `%LOCALAPPDATA%\EasyKey\private-dictionary.tsv` + `.bak`, `learned-words.tsv`; the hash key is not stored |

Folders are called EasyKey, because people see them. Someone may keep
Legacy, which is one file, in a folder of the same name: only folders named
like a version are removed from the install folder, and a copy of Legacy in
the data folder stays. The program is called `EasyKey.exe`, as Legacy
was before it took the names `EasyKey Legacy.exe` (1.6.6) and
`EasyKey-Legacy.exe` (from 1.6.7). Old copies keep the old name, so the Legacy guard goes by the folder: ours always runs from
`EasyKey\<version>\`. Registry entries keep `EasyKey2` for good.

## 8. Settings migration mechanics

Design: [`design/settings-migration.md`](design/settings-migration.md).
- **The migrator runs in the shell.** It opens `HKCU\Software\EasyKey`
  with `KEY_READ` only and builds an import plan from the pinned value
  map (rule M0: UNOBSERVED encodings are never read).
- **Apply is two-phase:**
  1. Write the backup JSON (temp, flush, rename).
  2. Set `Migration\State=applying`.
  3. Write the values and merge the shortcuts.
  4. Set `State=applied`.
  5. Push the IPC change event.
- **Crash finalize:** when the shell starts with `applying`, it restores
  the backup and sets `rolled-back`. It never re-applies.
- **Undo** restores the backup with the same two-phase shape.
- **Legacy guard interaction:** none. The import works whether or not
  Legacy runs, and it never starts or stops Legacy.

---

## 9. Surfaces and the app-compat matrix

Surface classes:
- TSF hosts (Office, browsers, UWP)
- legacy Win32 edits
- terminals
- elevated apps
- games/raw-input (game mode on/off)
- secure desktop
- password fields (native, WinForms, browser UIA)
- AppContainer/Chromium loading a self-signed TIP (whether
  it works at all in browsers on machines without Smart App Control)
- per-app restore
- shortcut triggers
- free-mark

Each cell gets slow/physical injection, at least 3 repeats, raw
readback plus an event log. A cell exits pinned, or UNOBSERVED with
screenshot proof. The fallback surface list is the set of cells where
the TIP is unavailable.

---

## 10. Packaging and installer (R-PKG-*)

Code: `crates/easykey-install` (steps), `crates/easykey-setup` (window and
command line), `tools/package.py` (build and sign).

- Per-machine, one UAC prompt, and `--silent`. Exit code 0 means
  installed, 1223 that the person said no at the prompt.
- One package for x64 and one for ARM64 (`-arm64` in the file name). The
  x64 one refuses an ARM64 PC, where no app could load its text service.
- Both hold the 32-bit text service, which gets a class of its own in the
  32-bit part of the registry; all else is registered once for all apps.
- On ARM64, Windows loads the same DLL into ARM64 and x64 apps. It is an
  "Arm64X" file, with a small part for each kind of app
  (`crates/easykey-tip/arm64x`). That part opens the ARM64 or the x64 text
  service beside it, by its full path.
- The C runtime is inside every file: a new PC may not have it.
- Two processes. The one the person starts does the per-user steps, so
  they reach the right account when someone else's password approved the
  prompt. It starts itself elevated for the per-machine steps.
- Elevated: versioned dir → COM, TSF profiles and categories through
  `regsvr32` → check from a new process → Start menu → older versions
  removed → Uninstall entry last. When registration fails, the version
  that was installed before is registered again, or nothing is left.
- Per-user: `InstallLayoutOrTip` for the vi-VN profile, Run value, and
  the offer to remove Legacy's Run value (off unless ticked). The en-US
  profile is registered but not added to the user's list.
- The shell adds the keyboard for other users of the PC at their first
  start, and keeps the Run value on its own version's folder.
- A file a host still holds is moved to `EasyKey.old` and listed for
  deletion at restart. Its old path is free at once.
- Uninstall removes the Uninstall entry first, then reverses every step.
  Settings, migration backups and the private dictionary are removed
  only on opt-in, and the prompt names each one.
- Uninstall never touches Legacy state.
- Registration state is verified from a fresh process.

## 11. Release pipeline and updater (R-UPD-*)

### 11.1 Release pipeline
- Build → self-sign every PE with the pinned house identity →
  `SHA256SUMS.txt` → manifest.
- The manifest has its own file name (never `version.json`), and the
  installer asset is never named `EasyKey.exe` (R-UPD-6, R-NAME-4).
- The manifest carries `{version, url, sha256, size, signer_thumbprint,
  bad_versions[], notes{vi[], en[]}}`. The last two come from
  `docs/release.json`. `url` must be the exact release path for that
  version on GitHub or GitLab. These fields are the x64 package; `arm64`
  holds `{url, sha256, size}` of the other.
- `.github/workflows/release.yml` does this for a `v2.*` tag and leaves a
  draft release. VirusTotal and the GitLab copy are not automated yet.
- Then VirusTotal on all PEs, attestation, and a GitHub release with a
  versioned URL.
- Signing is self-signed. The key can be RSA, so a paid certificate
  only means signing again (R-PKG-5).

### 11.2 Updater
- Polls the manifest 20 s after startup and every 6 h, GitHub first and
  then GitLab.
- Downloads a newer package, verifies it, then shows the notice. Installs
  only on click, after verifying again with the file locked against
  changes until the installer ends.
- Verifies sha256 and the signer. `WinVerifyTrust` answers "untrusted
  root" for an intact file with the house certificate; the signer's
  SHA-256 thumbprint must then be one compiled into the shell. On
  mismatch: delete the file, show the error dialog, change nothing.
- If `bad_versions` contains the running version: set `PassThrough=1`,
  stop the hook too, and prompt for the update. The next version, or a
  manifest that no longer lists this one, clears it.
- Fix-forward only.
- Update traffic carries no user content: no settings, no dictionary
  data, no counts (R-PRIV-1).

## 12. Transition (contract only; R-TRANS-*)

- The 1.6.0 Legacy manifest carries `move_offered`. While it is false,
  stay only. When true, the stay/move choice is shown.
- Pin states `unset → legacy` or `unset → moving → moved`, with crash
  finalize.
- Installer verification is sha256 plus pinned thumbprint.
- The SAC/SmartScreen/UAC warning is shown in the prompt.
- In the `moved` state 1.x removes its own Run value and exits, and its
  settings stay untouched. 1.6.0 carries nothing. The optional import
  happens later, inside 2.0 (§8), and only reads those untouched
  Legacy settings.
- Repo names (R-NAME-3): with Legacy 1.6.0 the 1.x repos become
  `iamcino/EasyKey-Legacy` and `cino-group/easykey-legacy`, and 1.6.0
  reads its manifest there directly. About a week later the 2.0 repos
  take `iamcino/EasyKey` and `cino-group/easykey`.
- 1.x clients that never reach 1.6.0 keep polling the old names, which
  then hold 2.0. They must find nothing to install: no `version.json`
  with `latestWinVersion`, no `EasyKey.exe` asset, no 1.x tag
  (R-NAME-4, R-UPD-6). They stay on their version.
- The `move_offered` manifest lives in the Legacy repo and is read by
  1.6.0; nothing in the 2.0 repo carries it.
- The 2.0 side of the contract: the installer writes
  `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\EasyKey`
  (64-bit view) as its last step, only after TSF registration
  succeeded, and exits 0 only then. 1.6.0 hard-codes this subkey to
  detect a completed move. Uninstall removes the key first, so a
  half-removed 2.0 is never taken for an installed one.

---

## 13. Privacy boundary

| Data | Where it lives | Who reads it | Never |
|---|---|---|---|
| Keystrokes and the composition buffer | TIP or hook memory, per composition | engine | logged, persisted, sent |
| Settings | `HKCU\Software\EasyKey2` | shell (writer), TIP (snapshot) | sent |
| Per-app memory (image names) | 2.0 settings root | shell, TIP snapshot | sent, logged by name |
| Shortcut list | 2.0 settings root; while shortcuts are on also in the memory of every app the TIP is loaded in, as plain text, because the TIP types the replacement there | shell, engine | logged by content, sent |
| Migration backup | `%LOCALAPPDATA%\EasyKey\migration\` | shell | sent; written to Legacy |
| Legacy settings | `HKCU\Software\EasyKey` (Legacy's) | migrator, read-only, on opt-in only | written, renamed, deleted |
| Private dictionary | `%LOCALAPPDATA%\EasyKey\private-dictionary.tsv` | shell (plaintext), TIP (keyed hashes) | roamed, synced, sent, logged |
| Words taken back with Esc | `%LOCALAPPDATA%\EasyKey\learned-words.tsv`: the word and a count | shell (plaintext), TIP (keyed hashes) | roamed, synced, sent, logged; taken from a password field |
| Bundled dictionaries | install dir, read-only | TIP, engine | — (public data) |
| Update manifest/package | network | updater | carries any user content |

The residual, named: host processes hold the current composition, like
any IME. The same Windows user can read their own files, so the hashed
TIP snapshot protects crash dumps, not the user from themselves.
