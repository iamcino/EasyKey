# EasyKey — Architecture

Requirements are in [`requirements.md`](requirements.md), behavior in
[`spec.md`](spec.md).

---

## 1. The parts

- The TSF text service types wherever Windows lets it. A keyboard hook in
  the same product types where it cannot (§2).
- Both use one typing engine in pure Rust.
- EasyKey is a direct download, self-signed, for x64 and ARM64.

```
easykey-engine (pure Rust, no OS)        <- corpus runner
   |                     |
easykey-tip.dll        EasyKey.exe (tray, settings, hook, updater)
 text service (TSF)     low-level keyboard hook + SendInput
 in every app           settings store, Legacy guard
   \______ named pipe, one per user ______/

EasyKey-Setup.exe (install, update, uninstall)
```

- **Engine (`easykey-engine`):** pure Rust, no OS calls, no file I/O.
  Inputs are key events plus a `Context` (`spec.md` §1). Corpus cases
  run against it directly (R-ARCH-3).
- **TIP (`easykey-tip.dll`):** loaded in-proc into every TSF host. It
  is thin: it maps engine `Edit`s to composition ranges.
- **Shell (`EasyKey.exe`):** one per user session, at medium IL. It
  hosts the tray, Settings, the hook fallback, the settings store, the
  IPC server, the Legacy guard, the user's own words and the updater.
- **Installer / updater:** per-machine setup, and an updater that verifies
  a package before it runs it (§10, §11).

## 2. Path selection

- A TIP reports over IPC (`tip_focus`) each time the text it can write
  to gains or loses the focus: its thread's window has the focus, and
  what is focused there is a TSF document with a context.
- While one does, the TSF path owns input and the hook passes keys
  through. Everywhere else the hook types, also while other apps have an
  active TIP in the background.
- An app that hangs cannot report that it lost the focus. Each time another
  window comes to the front, and has been there for 300 ms, the shell asks the
  owners behind it for an answer, on a thread of its own. One that gives none
  within 500 ms, in a Store app too, no longer counts. Its last report is kept
  and counts again when the app comes back to the front, as the TIP sends only
  news, or when it reports the focus anew from the window in front. The shell
  may hear of that after the first keys: so the hook knows the processes left
  out, and passes a key through that goes to one of them. Nothing polls.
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
- Chats and editors in a browser or Electron show a list of names after `@`,
  channels after `#`, emoji after `:` and commands after `/`. They look at
  finished text only, not at a composition. In such a word the host types
  every key that changes nothing before it, and a mark is a composition that
  ends with the same key. The two words after `@name` count too, as names have
  spaces. The page may move the focus when its list opens; then the text before
  the caret tells that a name is typed.
- Many chats leave out an Enter that arrives with the end of a composition, as
  they look at that end a moment late. In a browser or Electron the TIP ends
  the word and holds this one Enter back for up to 120 ms. It waits inside the key, so
  the keys after it stay in order.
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
- Registered under the TSF keyboard category, with a profile for vi-VN and
  one for en-US.
- The logo of each profile is a file in the user's `%LOCALAPPDATA%\EasyKey`,
  drawn by the shell. Windows keeps the path until the person signs out, so
  it never changes. It reads the file again when the keyboard changes: after
  a new theme, or from V to EV, the shell goes to the other profile and back.
- Windows takes the picture of twice the size it shows and halves it, so the
  file has each logo with its pixels doubled too. The name of a profile is
  read once, so it cannot tell the input method or the encoding.
- The profiles up to 2.0.2 had their logo in the folder of the version, which
  the next update removed. They stay registered so that each user's list can
  be moved to the new ones; nothing adds them any more.
- Composition through `ITfComposition`. Boundaries come from the text
  store.
- The panic boundary goes to pass-through (R-PERF-2).
- Reads the `PassThrough` kill switch at activation (R-UPD-4).
- Installed in a versioned dir (R-PKG-6).
- Holds no plaintext user word list: only the hashed private-dictionary
  snapshot (§6.3).

## 4. Hook fallback

- WH_KEYBOARD_LL in the shell process at medium IL.
- The setting "Run as administrator" runs the shell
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

- Legacy is one file that runs from any folder, called `EasyKey.exe`
  up to 1.6.5, `EasyKey Legacy.exe` in 1.6.6 and `EasyKey-Legacy.exe`
  after that, or a copy like `EasyKey (1).exe`. While one of them runs, both
  paths go pass-through. That it starts with Windows does not count.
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
- Any program can take the name of a pipe while the shell is not running. So
  a TIP talks only to a pipe that its own user or the administrators own. The
  main one must also have the integrity label that the shell gives it, or the
  TIP uses the second one.
- A change made in Settings takes effect without a restart (`spec.md` §5.1).
- Settings that had to be repaired are copied to `SettingsJson.bak` before the
  first save over them. Settings that could not be read are not written at all
  until EasyKey starts again. The list holds 10 000 shortcuts at most, and all
  settings together 1 MiB as Windows stores them.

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

These names are final: installed copies depend on them.

| Item | 1.x (not reused, R-NAME-5) | 2.0 |
|---|---|---|
| Settings root | `HKCU\Software\EasyKey` | `HKCU\Software\EasyKey2` |
| Autostart | `HKCU\…\Run\EasyKey` | `HKCU\…\Run\EasyKey2` |
| Install dir | `%LOCALAPPDATA%\Programs\EasyKey` | `%ProgramFiles%\EasyKey\<version>\` |
| Image | `EasyKey.exe` | `EasyKey.exe`, `easykey-tip.dll` |
| Update package | — | `%LOCALAPPDATA%\EasyKey\update\` |
| Kill switch | — | `HKCU\Software\EasyKey2` `PassThrough` (DWORD) and `PassThroughFor` (the version it was set for) |
| Files still in use | — | `%ProgramFiles%\EasyKey.old\`, deleted at the next restart |
| Uninstall key | none | `HKLM\…\Uninstall\EasyKey` (Legacy looks for it) |
| Per-user data dir | — | `%LOCALAPPDATA%\EasyKey\` (never `%APPDATA%`, which roams) |
| Own words | — | `%LOCALAPPDATA%\EasyKey\private-dictionary.tsv` + `.bak`, `learned-words.tsv`; the hash key is not stored |

Folders are called EasyKey, because people see them. Someone may keep
Legacy, which is one file, in a folder of the same name: only folders named
like a version are removed from the install folder, and a copy of Legacy in
the data folder stays. Older copies of Legacy are called `EasyKey.exe` too, so
the Legacy guard goes by the folder: ours always runs from
`EasyKey\<version>\`. Registry entries keep `EasyKey2` for good.

## 8. Where typing is tested

`crates/easykey-tip/tests/typing.rs` presses real keys in real windows and
reads the text back. `tools/test_installer.py` and the `windows` workflow
prepare the computer for it.

| Place | TSF | Hook |
|---|:---:|:---:|
| Text boxes of Windows, with and without a text store | yes | yes |
| Web page, password field and address bar in Edge | yes | yes |
| 32-bit apps | yes | |
| Store apps | yes | |
| Notepad of Windows 11 | yes | by hand |
| While EasyKey Legacy runs, and after it ended | yes | yes |
| Beside the Vietnamese keyboards of Windows | | yes |

Not covered by a test: the sign-in screen and administrator prompts, which
no keyboard program reaches, and games that read the keyboard themselves,
where game mode keeps EasyKey out of the way.

---

## 9. What EasyKey Legacy relies on (R-TRANS-*)

- The installer writes
  `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\EasyKey`
  (64-bit view) as its last step, only after the text service is
  registered, and exits 0 only then. Legacy looks for this entry to see that
  a move finished. Uninstalling removes it first, so a half-removed EasyKey
  is never taken for an installed one.
- Legacy verifies the installer against `SHA256SUMS.txt` and the signer.
- Old copies of Legacy ask this repository for updates and must find none
  (R-NAME-4). `tools/package.py` refuses to make such a file.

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
  prompt. It holds its own file open across the install prompt. The
  elevated installer compares a read-only mapping of the file it opened
  with its running image (NtAreMappedFilesTheSame), then copies from that
  handle. This also works for a development build without a signature.
- The window has the Classic look all year and asks for no theme. The
  processor draws it, so no graphics driver can stop an installation.
- Elevated: versioned dir → COM, TSF profiles and categories through
  `regsvr32` → check from a new process → Start menu → older versions
  removed → Uninstall entry last. When registration fails, setup tries to
  register the previous keyboard again, even on a same-version reinstall.
  Only a first install without a previous keyboard removes registration.
- Per-user: `InstallLayoutOrTip` for the vi-VN profile, and once for the
  en-US profile where the user has that language, Run value, and the offer
  to remove Legacy's Run value (off unless ticked).
- No text service runs at the sign-in screen, so Windows types there with
  the layout behind the keyboard. `InstallLayoutOrTip` sets the US one under
  Vietnamese (`Keyboard Layout\Substitutes`). It reads the registered text
  services once per process: called again in a process that is older than the
  registration, it drops that layout. The shell checks it at every start.
- The sign-in and lock screens run as the system account, which has lists of
  its own (`HKU\.DEFAULT`). The elevated part sets the US layout under
  Vietnamese there too (`Keyboard Layout\Substitutes`). Without it Windows
  loads its own Vietnamese layout for that account, and the number row types
  ă â ê. That entry was found missing on a PC whose system account has only
  English: Windows writes the key anew from the languages of the account. So
  Vietnamese joins them, with the US layout, and leaves at uninstall
  (`sign_in.rs`).
- The shell adds the keyboard for other users of the PC at their first
  start, and keeps the Run value on its own version's folder.
- A file a host still holds is moved to `EasyKey.old` and listed for
  deletion at restart. Its old path is free at once.
- The user's keyboards must be removed before machine unregistration.
  Setup remembers which profiles were present and selected and keeps the
  user's preferences until the prompt succeeds. On cancellation it puts
  those profiles back and hides only keyboards it just brought back.
  Machine uninstall removes the Uninstall entry first, then reverses every step.
  Settings, shortcuts and own words are removed only when the person ticks
  that box.
- Uninstall never touches Legacy state.
- Registration state is verified from a fresh process.

## 11. Release pipeline and updater (R-UPD-*)

### 11.1 Release pipeline
- The shell and the text service lie in the setup program, compressed with
  LZMA2. It brings its own decompressor (`packed.rs`), so installing needs no
  compression API of Windows; a damaged file has an error of its own.
- Build → self-sign every PE with the pinned house identity →
  write `easykey-update.json` → sign its exact bytes with the same certificate
  → verify `easykey-update.json.sig` → include both in `SHA256SUMS.txt`.
  The signature is detached CMS (SHA-256). The JSON stays unchanged for 2.2.1.
- The manifest has its own file name (never `version.json`), and the
  installer asset is never named `EasyKey.exe` (R-UPD-6, R-NAME-4).
- The manifest carries `{version, url, sha256, size, signer_thumbprint,
  bad_versions[], notes{vi[], en[]}}`. The last two come from
  `docs/release.json`. `url` must be the exact release path for that
  version on GitHub or GitLab, else the package is refused. These fields are the x64 package; `arm64`
  holds `{url, sha256, size}` of the other.
- `.github/workflows/release.yml` does this for a `v2.*` tag and leaves a
  draft release. The steps for a person are in
  [`development.md`](development.md#release).
- Signing is self-signed. The key can be RSA, so a paid certificate
  only means signing again (R-PKG-5).

### 11.2 Updater
- Polls the manifest 20 s after startup and every 6 h, on GitHub and on
  GitLab. Both the shell and the elevated task fetch the JSON and signature
  from the same host (64 KiB each). Before parsing any fields, including notes
  and `bad_versions`, Crypt32 verifies the signature and EasyKey checks the
  signer’s SHA-256 certificate thumbprint against its compiled pins. No chain
  trust is needed. A mismatch gets one fresh pair in case publication fell
  between requests. Only verified answers count and the newest wins. Replay
  can hide an update or restore old instructions if no newer answer arrives.
  After a failure
  it looks again in 1, 5 and 30 minutes.
- A package that is missing, broken or not genuine on one host is fetched from
  the other; a lost connection gets three rounds.
- Downloads a newer package, verifies it, then shows the notice. Installs
  on click, after verifying again with the file locked against
  changes until the installer ends.
- "Install updates automatically" (off by default) needs administrator
  rights once: the setup program registers a scheduled task
  `EasyKey update <user SID>` that starts the installed setup program with
  the user's highest rights. The task takes no arguments. It reads the
  manifest itself and accepts only a newer version. The task ignores a
  second start. An exclusive lock under Program Files also covers other
  users' tasks. Each run downloads into a new folder there, without using
  the user's cache. Only verified downloads get the final file name.
  The task verifies again with a handle that denies writing and deletion,
  held until the child exits. The shell
  starts it after two minutes without a key or the mouse, with no window
  of its own open and no full-screen app. A version that did not install is
  offered as usual. Switching off leaves the task, so switching on again
  asks nothing; uninstalling deletes it.
- Verifies sha256 and the signer. `WinVerifyTrust` answers "untrusted
  root" for an intact file with the house certificate; the signer's
  SHA-256 thumbprint must then be one compiled into the shell and setup.
  The signed setup resource EASYKEY_PACKAGE_VERSION must equal the manifest
  version. On
  mismatch: delete the file, try the other host, then show why and change
  nothing.
- After the installation the setup program asks the old shell to quit, ends it
  if it hangs (only `<install folder>\<version>\EasyKey.exe` of this
  session), starts the new one and waits until it is there.
- The shell and setup log to `%LOCALAPPDATA%\EasyKey\update.log`.
  Elevated processes use `%ProgramFiles%\EasyKey\update.log` instead, and
  the elevated shell caches downloads under Program Files too. Each log
  is limited to 256 KB. The caller reports the task's result to the user.
- If `bad_versions` contains the running version: set `PassThrough=1`,
  stop the hook too, and prompt for the update. The next version, or a
  manifest that no longer lists this one, clears it.
- Fix-forward only.
- Update traffic carries no user content: no settings, no dictionary
  data, no counts (R-PRIV-1).

## 12. Privacy boundary

For everyone: [`privacy.md`](privacy.md).

| Data | Where it lives | Who reads it | Never |
|---|---|---|---|
| Keystrokes and the composition buffer | TIP or hook memory, per composition | engine | logged, persisted, sent |
| Settings | `HKCU\Software\EasyKey2` | shell (writer), TIP (snapshot) | sent |
| Per-app memory (image names) | 2.0 settings root | shell, TIP snapshot | sent, logged by name |
| Shortcut list | 2.0 settings root; while shortcuts are on also in the memory of every app the TIP is loaded in, as plain text, because the TIP types the replacement there | shell, engine | logged by content, sent |
| Own words | `%LOCALAPPDATA%\EasyKey\private-dictionary.tsv` | shell (plaintext), TIP (keyed hashes) | roamed, synced, sent, logged |
| Words taken back with Esc | `%LOCALAPPDATA%\EasyKey\learned-words.tsv`: the word and a count | shell (plaintext), TIP (keyed hashes) | roamed, synced, sent, logged; taken from a password field |
| Bundled dictionaries | install dir, read-only | TIP, engine | — (public data) |
| Update manifest/package | network | updater | carries any user content |

The residual, named: host processes hold the current composition, like
any IME. The same Windows user can read their own files, so the hashed
TIP snapshot protects crash dumps, not the user from themselves.
