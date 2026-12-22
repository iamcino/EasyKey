# EasyKey — Behavior specification

This file holds behavior only. Requirements (`R-*`) are in
[`requirements.md`](requirements.md), mechanics in
[`architecture.md`](architecture.md).

Behavior of 1.x comes from watching the released program (1.3.8 and
1.3.9), never from its source; the cases are in
[`../corpus/`](../corpus/README.md). What was
not seen is marked **UNOBSERVED** and is not implemented from intuition.

---

## 1. Engine model (pure Rust crate)

The `easykey-engine` crate has no OS calls (R-ARCH-3).

- **Input:** `KeyEvent { key: char | Special(Back, Esc, Enter, Tab, Left, …), shift, caps }`
  plus a `Context { method: Telex|Vni|SimpleTelex, mode: V|EV|E,
  code_table, free_mark, smart_typing, modern_marks, shortcuts,
  surface: Tsf{boundaries}|Hook, password: bool }`.
- **State:** the current word buffer, holding the raw keys typed and
  the composed syllable.
- **Output:** an `Edit` (replace the last *n* visible chars with a
  string, or commit, or pass through). The TSF shell maps an `Edit`
  to a composition range update. The hook shell maps it to backspace
  ×n + SendInput.
- **Determinism:** the same context and the same key sequence always
  give the same output, independent of timing. Timing artefacts seen
  in 1.x fast injection (1.x §9 exclusions) are **not** behavior.
- **Corpus runner:** the checker gains an `--engine` mode. It feeds
  `keys` to the crate and compares the committed text with
  `expect_text`. Evidence-pending cases are still never executed.

---

## 2. Telex behavior (observed)

### 2.1 Vowel modifiers and d-stroke
- `aa ee oo → â ê ô`; `aw ow uw → ă ơ ư`; `dd → đ`.
- A modifier can apply across a following vowel: `muwu → mưu`.
- A repeated modifier cancels and leaves the literal letters:
  `meee → mee`, `maaa → maa`, `maww → maw`, `dddi → ddi`,
  `ddddi → dđi`.
- Tone-first ordering does not compose in strict mode: `mese`, `masa`,
  `moso` stay literal.

### 2.2 Tones
- `s f r x j` = acute, grave, hook, tilde, dot over `a e i o u y`. The
  30 bare and 30 modified cases are
  pinned.
- Same tone key twice removes the tone and leaves one literal letter:
  `mass → mas` … `majj → maj`.
- With free-mark OFF, unlike-tone chains stay literal: `masf`, `mafr`,
  `marx`, `maxj`, `majs`, `masfrxjsfrxj`.
- `z` after a toned vowel removes the tone and is consumed:
  `masz → ma`. After circumflex, d-stroke or breve it is literal:
  `meez → mêz`, `ddiz → điz`, `mawz → măz`. After an unaccented vowel
  it is literal: `maz`, `mazz`.
- With free-mark OFF, the tone comes only after the complete syllable:
  `macs → mác` … `machs → mách`. Tone-before-final stays literal:
  `masc`, `mast`, `masm`, `masp`, `masng`, `masnh`.
- Exceptions, still with free-mark OFF, with exactly one tone key in the word:
  - A syllable already marked by a Vietnamese letter (`ê ô â ă ơ ư đ`)
    takes the tone at once: `vieejt → việt`, `tieesng → tiếng`,
    `nguwowfi → người`.
  - An unmarked syllable with an onset is settled at the word break:
    `sasnh␠ → sánh␠`, `casch␠ → cách␠`. Until then it shows the keys.
    An apostrophe does not settle it (`hasn't`).
  - It stays literal when the tone and final spell an English cluster:
    `-st -sc -sp -rm -rn` (`test`, `form`). So `casc␠` (`các`) also
    stays literal until the dictionary layer (§4) can tell them apart.
  - A stop final (`c ch p t`) only accepts `s` or `j`.

### 2.3 Boundaries and commit
- Space, `. , ! ? : ; ( ) - /`, Enter and Tab commit the word and pass
  the boundary through literally: `tieengs. → tiếng.`
- A tone key or digit after a boundary starts a new word and never
  alters the committed one: `tiếng s`, `tiếng.s`, `tiếng1s`.
- Telex digits are always literal and never break composition:
  `tieengs1 → tiếng1`, `mas2 → má2`, `2mas → 2má`, `a1b`, `a1.5`,
  `2024`.

### 2.4 Editing
- Backspace during composition deletes one visible Unicode char:
  `tieengs⌫ → tiến`, `⌫⌫ → tiế`. `tiee⌫ngs → tings`.
- Arrow-left ends composition, and the text becomes committed Unicode:
  `tiếnsg`, `tiếsng`, `tiếg`.
- Esc during composition restores the raw keys:
  `tieengs{ESC} → tieengs`. Esc on raw or English text does
  nothing. The "Esc puts back keys" setting (default ON) controls this.
- **Re-edit after a committed boundary** (137 rows), starting from `tieengs␠⌫` (`tiếng`):
  - `s` → `tiêngs`, then space → raw `tieengs ` (same tone repeated →
    raw).
  - `f/r/x/j` replace the tone and commit: `tiềng`, `tiểng`, `tiễng`,
    `tiệng`.
  - `a/g/1/2/khong` append visually, then space restores raw:
    `tieengsa`, `tieengsg`, `tieengs1`, `tieengs2`, `tieengskhong`.
  - A second ⌫ → `tiến`, then `s` → `tiêns`, then space → `tieeng `.
  - A period boundary behaves the same as space.
  - 2.0 rule: backspace into a committed word **re-opens** it with its
    raw key history, and the normal rules then apply. The cases are in
    `cases-probe.jsonl` (gate C-REEDIT).
  - The 1.x fast-injection rows `tsssss`/`ggggg` are artefacts and are
    excluded.
  - VNI re-edit is UNOBSERVED.

### 2.5 Validity and English (smart typing ON)
- Invalid syllables restore raw ASCII: `hojcs`, `masb/masd/mash/masl/masv`,
  `zzzqqq`.
- 1.3.8 quirks recorded as observed: `mask → mák`, `aeus → aéu`,
  `aeos → aéo`, `uaes → uáe`, `was → ứa`, `zas` literal.
  The 2.0 disposition is §4.3.
- `fas` stays literal (`fas → fas`): 2.0 follows 1.3.9 here. `f` is not a Telex onset,
  so a tone key after `f`+vowel restores raw in smart typing, on both
  paths. A 2.0 case replaces the 1.3.8 one.
- English words stay literal when no valid Vietnamese syllable forms:
  `reset don't office passes insert xmas major fast faster type system
  paste case essay grass`.
- Note on the `vietnam`/`vietnamese` rows: the readback is
  `Vietnam`/`Vietnamese` (capitalised). The observation did not show
  whether the engine or the host made that change (**UNOBSERVED**).
  2.0 decision: the engine passes English words through unchanged
  (lowercase literal), pinned as a 2.0 row with `supersedes`. These
  rows still need a host without autocorrect (C-ENG).

### 2.6 Case
- Case propagates per letter through replacement:
  - `Tieengs → Tiếng`, `TIEENGS → TIẾNG`, `tIeEnGs → tIếnG`,
    `TiEeNgS → TiẾNg`.
  - `mEE → mÊ`, `ddUOWNGF → đƯỜNG`, `DDuowngf → Đường`.
  - CapsLock `tieengs → TIẾNG`.
- The case of a tone key does not matter: `maS → má`.

### 2.7 Simple Telex
Simple Telex composes like Telex for everything observed: `tieengs →
tiếng`, `maf → mà`, `hello`, all five tones, `maas mấ`, `maws mắ`,
`vieets viết`, `dduowngf đường`, `hoais hoái`. How it differs from
Telex is **UNOBSERVED** beyond this set. Any difference is observed
before it is implemented. Until then
Simple Telex = Telex in the engine.

---

## 3. VNI, placement, modes and features (observed)

### 3.1 VNI
- Digits `1-5` = acute, grave, hook, tilde, dot (30 pinned).
- `6` = circumflex on a/e/o; `7` = horn on o/u; `8` = breve on a;
  `9` = d-stroke after a single `d`.
- The tone composes before or after the modifier: `ma16`/`ma61 → mấ`.
  It also composes before or after a valid final: `ma1c`/`mac1 → mác`,
  `vie65t`/`vie6t5 → việt`.
- A modifier digit before the vowel stays literal: `m7u`, `m6o`. The
  exception is `d9u → đu`.
- A repeated digit cancels and leaves one literal digit: `ma66 → ma6`,
  `ma11 → ma1`, `d99i → d9i`.
- Tone replacement works, last digit wins: `ma12 → mà`,
  `ma1234512345 → mạ`.
- `0` removes the tone (`ma10 → ma`). Elsewhere it is literal:
  `ma60 → mâ0`, `d90i → đ0i`, `ma0`.
- Mid-word digits compose when the word is valid: `a1b → áb`,
  `a1.5 → á.5`, `ma1b → máb`. Leading and pure numbers stay literal:
  `1`, `12`, `2024`, `1a`, `m1a`, `a01`.
- **2.0 defect fix (R-COMPAT-2):** `tie61ng1 → tiếng`
  (`vni-defect-tie61ng1`, required pass). The 1.3.8 rows
  for this word and its capitals (`Tiêng1`, `TIÊNG1`, `TiÊnG1`) stay as the observed record. The 2.0
  expected values are `Tiếng`, `TIẾNG`, `TiẾnG`, added as 2.0 cases
  (gate C-VNI1).
  - The matrix {circ/no-circ} × {c t n m p ng nh ch} × tones 1-5
    is observed again. Every 1.3.8 cell that does not compose the tone
    becomes a 2.0 fix case. Every cell that composes is pinned as
    compat.

### 3.2 Tone placement (old style, default)
- Open diphthongs put the tone on the first vowel: `mái máo máu máy
  méo méu mía tíe mío míu hóa hóe hói dúa dúe dúi dúo húy`.
- Triphthongs put it on the middle vowel: `tiéu muói hoái hoáy quáy`.
- Closed syllables move it to the main vowel: `hoàn hoáng duán duóng
  tiến`. The pinned exception is unmodified `ie+n`: `tiens → tíen`.
- 102 cases in total. "Modern marks" ON (`hoà`, `thuý`) is
  **UNOBSERVED** as behavior; only the setting label is known. Probe
  it before implementing (gate C-MODERN).

### 3.3 Free-mark ON (setting "Đặt dấu tự do", default OFF)
- ON adds tone-before-final: `masc → mác`, `mast → mát`, `masn → mán`,
  `masm → mám`, `masp → máp`, `masng → máng`, `masnh → mánh`,
  `masch → mách`.
- ON adds unlike-tone replacement: `masf → mà`, `mafr → mả`,
  `marx → mã`, `maxj → mạ`, `majs → má`.
- ON adds tone words `reset → rết`, `test → tét`, `hojcs → hóc`.
- Repeat-cancel, valid and diphthong cases are unchanged. OFF reverts
  everything.
- Gate C-FREEMARK.

### 3.4 Shortcuts / macro
- The table is empty by default and persisted per user.
- Expansion happens on space, `. , ! :` and Enter. Tab does not
  trigger. Esc cancels the expansion.
- A shortcut matches only the exact lowercase whole word: `KO`, `Ko`,
  `kO` and `xko` stay literal.
- Active in V and EV modes. In E mode it is active only when "Also use
  shortcuts in English mode" is ON (default OFF).
- Example: `ko␠ → khong␠` (the table entry was `ko → khong`).
- UNOBSERVED: Delete, Import and Export in the table UI; the "Match
  capitalization" toggle behavior; the quick-typing rules (`cc → ch`,
  `f → ph`, `g → ng`), which are known only as settings labels.

### 3.5 Modes V / EV / E
- Alt+Z cycles V → EV → E → V. The mode persists across restart.
- E: no composition (`tieengs` literal). V: composes every word. EV:
  composes Vietnamese and keeps English words (`tieengs → tiếng` in
  V/EV).
- 2.0 EV adds the dictionary/context layer (§4). Exactly which words
  EV keeps as English in 1.x, beyond the observed set, is
  UNOBSERVED. 2.0 EV behavior is therefore defined by §4 and pinned
  by 2.0 cases.
- "Only 2 modes" removes EV from the cycle, the tray and Settings.
  The UI label is observed. The 2-mode cycle behavior is UNOBSERVED
  and is a probe before gate.

### 3.6 Per-app memory
- With "Remember per app" ON, each app restores its own mode on focus.
  Observed: A=EV and B=E restore across focus switches.
- With "Remember encoding per app" ON, each app restores its code
  table. Observed: A=TCVN3, B=VNI Windows.
- 2.0 keys app identity by executable image name, with the same
  semantics. 2.0 stores this in its own root. The 1.x byte encoding
  (V=0x21, EV=0x61, E=0x60) is **not** reused (R-NAME-5).

### 3.7 Code tables
- Output tables: Unicode (default), TCVN3 ABC, VNI Windows, Unicode
  combining.
- The per-table codepoints are pinned in `cases-probe.jsonl` (76 rows),
  gate C-CODETBL.
- The engine produces Unicode NFC. Conversion to the table is a pure
  function at the shell edge.
- The TSF path sends non-Unicode tables as the same code units that
  1.x produces. The host font interprets them.

### 3.8 Case / boundary interplay with shortcuts and password
These are covered by §3.4 and §3.10. Shortcuts never fire inside
password fields: 1.x leaves `ko␠` as `ko␠`.

### 3.9 Game mode (R-LIC-2)
- Observed surfaces: tray "Chế độ game" submenu with running-game
  candidates, Browse .exe and saved games; Settings Apps "Game mode"
  value row ("Keys go straight to the game; chat still types
  Vietnamese").
- The button interaction is **UNOBSERVED**.
- 2.0 contract until it is probed: for a listed game exe, the hook
  path does not rewrite keys, and the TSF path is unaffected because
  games rarely host a TSF store. The "chat still types Vietnamese"
  promise needs proof before ship (gate C-GAME).
- The port brings the owner's 1.x logic for list matching. Its
  behavior is pinned by the app-compat matrix.

### 3.10 Password fields (ported, R-LIC-2, R-PRIV-2)
- Observed: a native Win32 `Edit` with `ES_PASSWORD` auto-raws
  `tieengs`, `maf`, `as`, `maas` and macro `ko␠`.
- A WinForms subclass with the ES_PASSWORD bit composed normally. The
  1.x trigger is therefore not the style bit alone.
- 2.0 rule:
  - The TSF path uses the input scope (`IS_PASSWORD`) and the text
    store's password attribute.
  - The hook path checks the native control class plus the style. For
    fields without a window of their own (browsers, WPF, Electron) a
    worker thread asks UI Automation for the focused element's
    `IsPassword`. It reads no name, value or text.
  - While that answer is on its way, keys stay raw for at most 250 ms.
    An app that gives no answer then types normally.
  - On uncertain detection, 2.0 fails safe to **raw** ("Auto-raw in
    password fields", default ON).
- Known 2.0 difference to name: 2.0 *will* raw the WinForms case that
  1.x composed. This is a deliberate fail-safe change, pinned as a
  2.0 case.
- With the toggle OFF, both paths compose in password fields and the
  hook asks UI Automation nothing.
- The TSF path asks at the start of each word. A host that refuses the
  question gets raw keys.
- UNOBSERVED in 1.x: browser password fields; behavior with the toggle
  OFF. The 2.0 rules above are its own.

### 3.11 Mixed E-V (ported, R-LIC-2)
- Registry semantics observed in 1.x: (vLanguage, vMixedEnglish)
  V=(1,0), EV=(1,1), E=(0,1).
- 2.0 keeps the three-state model in its own settings root, not this
  encoding. The dictionary layer (§4) sits on top of it.

---

## 4. Dictionary layer (R-DICT-*)

### 4.1 Data
Three sorted text files in `crates/easykey-engine/data/`, written by
`tools/build_dict.py`:
- `vi-syllables.txt`: every valid syllable without its tone. The tone
  rule (a stop final takes only sắc or nặng) is code.
- `en-words.txt`: the English word list, with common names.
- `en-vi-pairs.tsv`: key sequences that are an English word and also give
  a Vietnamese one, with the reading to use when no word before decides.
  This column is reviewed by hand.

They are compiled into the TIP DLL. Windows shares its read-only pages
between host processes, so there is no file to open or map and nothing
is fetched at runtime.

### 4.2 Use
At each word break the engine has the raw keys, the composed word and
the language of the words before it in the same sentence. It works while
smart typing is on, outside E mode and password fields.
- (a) VI inventory: a composed word that is not a syllable reverts to
  raw. A shorthand without a vowel (`đc`, `đt`) stays.
- (b) An English word whose composed form is not a syllable stays
  literal, in V and EV.
- (c) Pairs: the language of the word before decides. A word that is
  both, such as `can`, passes the earlier language on. A full stop, Enter,
  arrow key or Backspace clears it.
  - In V mode, a tone typed last is kept after an English word:
    `file cos → file có`.
  - With no word before, the reviewed list decides. The default is
    Vietnamese when the tone key was typed last (`as → á`) and English
    when it is inside the word (`test`).
  - In EV mode a word settled as Vietnamese with nothing before it goes
    back to its keys when a clear English word follows after one space:
    `as far → as far`. This holds for a short reviewed list
    (`ENGLISH_BEFORE_ENGLISH`), because `sẽ check` and `tên file` are
    ordinary sentences. V mode never goes back to English.
  - The other way round, in V and EV: a word kept as English with nothing
    before it becomes its Vietnamese reading when a clear Vietnamese word
    follows after one space: `its khi → ít khi`. This too is a short
    reviewed list (`VIETNAMESE_BEFORE_VIETNAMESE`), because Vietnamese
    sentences borrow words such as `list` and `mix`.
- (d) A tone typed before the final (§2.2) is accepted for every
  syllable, including the clusters §2.2 leaves literal: `casc → các`,
  `phast → phát`, `nafy → này`.
- A lookup is a binary search with no allocation. C-PERF covers it.
- The language context is what was typed in this composition session. It
  is not read from the document, so it is empty after a click.

### 4.3 Disposition of 1.3.8 quirks
- `mask → mák`, `aeus → aéu`, `aeos → aéo`, `uaes → uáe`,
  `was → ứa`: on the TSF path with a dictionary, these stay raw. `ứa` is
  a syllable, so `was` is a pair, reviewed as English.
- On the hook path, which has no boundaries, they keep the 1.3.8
  syllable-gate behavior.
- Each one is pinned twice: the 1.x row (1.3.8 record) and a 2.0 row
  with `surface` set (gate C-DICT).
- `fas` is not in this class: it is literal on every path as in
  1.3.9 (§2.5), so no dictionary lookup is involved.
- This is the only class of intended divergence besides the VNI fix,
  password fail-safe and the 1.3.9 `fas` rule (R-COMPAT-1).

### 4.4 Sources
See R-DICT-6.
- **VI:** a syllable inventory generated from onset, rime and tone
  rules. No third-party word list is bundled.
- **EN:** SCOWL, words up to size 60 and names up to size 50. Its copyright and permission
  notices ship with the product.
- **EN-VI:** computed from the two sets above and the engine's own
  output. The reading used when there is no
  previous word has defaults (§4.2) and is still being reviewed.
- GPL and CC BY-SA word data is not bundled and is not a build input.
  It may be used to measure coverage.

### 4.5 Private dictionary (optional, R-PDICT-*)
Full design: [`design/private-dictionary.md`](design/private-dictionary.md).
- **Off by default.** While it is off, no file exists and nothing is
  loaded. Output equals the bundled dictionaries alone.
- **Kinds:**
  - `keep`: always as typed, in V and EV. Matches the raw key word.
  - `vi`: accept as Vietnamese. Matches the composed word.
  - `en`: English in EV only. Matches the raw key word.
- **Precedence at a boundary:** password raw > E mode > private
  dictionary > §4.2 rules (a)-(c) > syllable gate.
- **Matching:** whole word, NFC, case-insensitive. The typed case
  propagates on output (§2.6).
- **Surfaces:** full on TSF. On the hook fallback it is best effort on
  the engine word buffer, a named limitation.
- **Engine and storage:** the engine gets an immutable snapshot in
  `Context` and looks it up once per boundary. Storage, the hashed TIP
  snapshot and the privacy boundary are in
  [`architecture.md`](architecture.md) §6.3 and §13.

---

## 5. Settings

### 5.1 Settings model
- Every setting has a typed default. A missing, corrupt or
  out-of-range value falls back to the default and is logged without
  content.
- Defaults are the observed 1.x baseline from the registry: mode V, method Telex, code table Unicode, free-mark OFF,
  macro table empty.
- Defaults of 2.0: smart typing ON, Esc
  restore ON, raw-password ON, per-app mode ON, per-app encoding ON,
  auto-update ON (startup + 6 h), start with Windows ON, warn on other
  IME ON, modern marks OFF, only-2-modes OFF, shortcuts-in-English
  OFF.
- Changes apply immediately over IPC. No restart is needed.
- Storage locations and identifiers: [`architecture.md`](architecture.md) §7.

### 5.2 Settings migration from Legacy (opt-in, R-MIG-*)
Full design: [`design/settings-migration.md`](design/settings-migration.md).
- **Offered, never automatic:**
  - an onboarding toggle, shown only when a Legacy root exists, off by
    default;
  - Settings › Advanced › "Import from EasyKey Legacy…" at any time.
- **Preview first:** the preview lists "Will be imported", "Kept as in
  2.0" and "Not imported, and why". Cancel, Esc and X import nothing.
- **Carries,** once each encoding is pinned:
  - method, code table, V/EV/E mode and free-mark;
  - the shortcut list, merged, with 2.0 winning on collision;
  - per-app mode and code table;
  - typing toggles whose meaning is unchanged.
- **Never carries:** autostart, install data, update settings and
  channel, 1.6.0 pin, run-as-admin, hotkeys (shown as hints), UI
  state, and anything UNOBSERVED.
- **Apply:** backup → `applying` → apply → `applied`, with crash
  rollback on the next start. Changes take effect immediately over IPC.
- **Undo last import** restores the backup byte-exact. Legacy itself is
  never written, so it is always a working rollback.
- **Idempotent.** Logs carry counts only.

---

## 6. Tray and UI surfaces

### 6.1 Surfaces
- **Settings:** Typing, Shortcuts, Apps, Appearance, System, Advanced,
  plus a sidebar status card.
- **Tray:** native Win32 menu with 12 items (13 while the private
  dictionary is on: "Keep last word as typed", §4.5). Line 1 is the status
  ("Chrome · gửi chữ qua TSF"). The tray icon letter is V/EV/E.
- **Onboarding:** input method, switch keys, and a "Gõ thử" try field.
  When a Legacy settings root is detected, onboarding also shows the
  "Bring settings from EasyKey Legacy" toggle, off by default (§5.2).
- **Update notice and update error.**
- **Transition choice:** part of Legacy (R-UI-4).
- **Planned:** the Legacy import preview dialog, the
  Advanced rows "Import from EasyKey Legacy…" and "Undo last import",
  and the Typing › "Private dictionary" page with import and export.
  These are specified behaviorally in the two design docs.

### 6.2 Behavior contracts (tests, not screenshots)
- UX-IME-01: an Enter that confirms a composition never activates a
  default button, hotkey capture or onboarding Start.
- UX-DIALOG-01: focus trap, Esc/X follow the no-choice route, focus
  returns to the opener.
- UX-FOCUS-01, UX-ANNOUNCE-01: the status card and the "Typing in"
  row are UIA live status.
- UX-MOTION-01: follows the Windows animation setting.
- UX-ERROR-01: hex fields keep the typed text; a hotkey conflict
  names the owner app.

---

## 7. Acceptance corpus gates

Corpus files:
- `corpus/cases-1x.jsonl`: 1.3.8 record, 450 normative.
- `corpus/cases-frame.jsonl`: slots plus the VNI fix.
- `corpus/cases-2x.jsonl`: 2.0-specific fixes, surfaces and the password
  fail-safe. `corpus/cases-dict.jsonl`: the dictionaries.
- `corpus/cases-probe.jsonl`: observed on 1.3.9.

The row format and the checker are in
[`../corpus/README.md`](../corpus/README.md).

| Gate | Pass condition | Blocks |
|---|---|---|
| C-SHAPE | Current checker green (shape + evidence discipline) on every push | everything |
| C-1.x | All 450 1.x rows pass `--engine`, except rows named in a `supersedes` 2.0 row | engine done |
| C-VNI1 | `vni-defect-tie61ng1` + Title/ALLCAPS 2.0 rows pass; the §3.1 matrix observed again and pinned | engine done |
| C-FREEMARK | Free-mark ON/OFF rows pass | engine done |
| C-REEDIT | re-edit rows (Telex) pass; VNI re-edit probed or named UNOBSERVED | engine done |
| C-MACRO | Macro trigger/mode rows pass | engine done |
| C-CODETBL | 76 code-table rows pass (shell edge function) | shell done |
| C-ENG / C-DICT | 2.0 dictionary rows pass on `surface: tsf`; 1.x rows pass on `surface: hook` | dictionary done |
| C-MODERN, C-SIMPLE | Probe done; rows pinned or setting shipped hidden with named UNOBSERVED | engine done |
| C-SURFACE | App-compat matrix ([`architecture.md`](architecture.md) §9) every cell pinned or UNOBSERVED-with-proof; surface cases in corpus | TSF + hook done |
| C-PASSWORD | Native/WinForms/browser-UIA cells pinned; fail-safe raw proven; no composed text in logs | ported features done |
| C-GAME | Game mode button + list behavior probed and pinned | ported features done |
| C-PERF | Engine p99 per key < 50 µs on the corpus replay (CI, release build); TIP keystroke round-trip measured on Windows; idle tray 0 wakeups/s | release |
| C-MIG | Settings migration state cases on Windows with a seeded Legacy root: opt-in only, each pinned item imported, never-carry items at 2.0 defaults, out-of-range skipped, shortcut collision keeps 2.0, idempotent re-run, crash rollback, Undo byte-exact, Legacy write attempt fails, no shortcut text in logs (design `settings-migration.md` §8) | release |
| C-PDICT | Private dictionary: kinds on `surface: tsf`/`hook`, precedence (password, E mode) rows, off-by-default equality, import merge/replace/invalid, atomic write under crash, marker word absent from host crash dump, logs and network capture, lookup within C-PERF at 50 000 entries (design `private-dictionary.md` §10) | release |
| C-UX | UX-IME-01, DIALOG-01, FOCUS-01, ANNOUNCE-01, MOTION-01 behavior tests pass in the real Slint shell | release |
| C-PKG | Install → compose gate (`tieengs→tiếng` in Notepad via TSF) → update (good + tampered package) → uninstall residue census, in a disposable VM; SAC failure screenshot recorded as accepted scope | release |
| C-TRANS | 1.6.0 pin state machine cases (dismiss, legacy, moving-crash-finalize, moving-rollback, move_offered false) on Windows | 2.0 stable + move_offered true |

The C-PERF numeric threshold is a proposed starting bar. It is
never loosened to pass.
