# EasyKey — Behavior specification

This file holds behavior only. Requirements (`R-*`) are in
[`requirements.md`](requirements.md), mechanics in
[`architecture.md`](architecture.md).

"1.x" is EasyKey Legacy, "2.0" is this product. Behavior of 1.x comes from
watching the released program (1.3.8 and 1.3.9); the cases are in
[`../corpus/`](../corpus/README.md). What was not seen there is marked
**UNOBSERVED**, and the text says what 2.0 does.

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
  in 1.x fast injection are **not** behavior.
- **Corpus runner:** the checker with `--engine` feeds `keys` to the crate
  and compares the committed text with `expect_text`. Evidence-pending
  cases are never executed.

---

## 2. Telex behavior (observed)

### 2.1 Vowel modifiers and d-stroke
- `aa ee oo → â ê ô`; `aw ow uw → ă ơ ư`; `dd → đ`.
- A modifier can apply across a following vowel: `muwu → mưu`.
- A repeated modifier cancels and leaves the literal letters:
  `meee → mee`, `maaa → maa`, `maww → maw`, `dddi → ddi`,
  `ddddi → dđi`.
- Fast typing overlaps keys, so the key of a mark may come after the rest
  of the syllable, before or after the tone, and up to two may:
  `hauaf → hầu`, `loixo → lỗi`, `chamaj → chậm`, `nguoiwf → người`,
  `dungsd → đúng`, `dodoj → độ`. Only with the dictionary layer (§4), and
  only if the result is a syllable and the keys as typed give none. The same
  key once more takes the mark back: `hauaa → haua`.
- A `w` after `au` or `eu` marks the vowel before the `u`, because `aư` and
  `eư` do not exist: `cauw → câu`, `keuwf → kều`.
- `w` with no letter to mark is `ư`, and `ww` alone is a plain `w`. After
  `q`, and in a longer word with `ww` in front, the keys stay: `qwen`, `wwe`,
  `www.google.com`. The `u` of `qu` takes no horn: `quow → quơ`, VNI `quo7 → quơ`.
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
  With the dictionary (§4) the last tone key counts, when that gives a
  Vietnamese syllable and the keys are no English word: `masf → mà`,
  `toansf → toàn`; `cars` stays. The letters after the tone may stand
  between the two: `caafns → cấn`, `vieejst → viết`.
- `z` after a toned vowel removes the tone and is consumed:
  `masz → ma`. After circumflex, d-stroke or breve it is literal:
  `meez → mêz`, `ddiz → điz`, `mawz → măz`. After an unaccented vowel
  it is literal: `maz`, `mazz`.
  With the dictionary the word then goes on as if the tone had never been
  typed: `toanszf → toàn`. An English word keeps its `z`.
- With free-mark OFF, the tone comes only after the complete syllable:
  `macs → mác` … `machs → mách`. Tone-before-final stays literal:
  `masc`, `mast`, `masm`, `masp`, `masng`, `masnh`.
- Exceptions, still with free-mark OFF, with exactly one tone key in the word:
  - A syllable already marked by a Vietnamese letter (`ê ô â ă ơ ư đ`)
    takes the tone at once: `vieejt → việt`, `tieesng → tiếng`,
    `nguwowfi → người`.
  - An unmarked syllable with an onset is settled at the word break:
    `sasnh␠ → sánh␠`, `casch␠ → cách␠`. Until then it shows the keys.
    An apostrophe does not settle it (`hasn't`), but an English word shows
    its keys there: `won't`, `what's`, `week's`. The last word of a quotation
    in a Vietnamese sentence stays: `'có thể'`.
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
  `tieengs⌫ → tiến`, `⌫⌫ → tiế`. The word goes on from
  what is left: `tieegn⌫⌫ngs → tiếng`, `tieengs⌫⌫nf → tiền`. 1.3.8 typed
  the rest without marks. After Esc the rest stays without marks.
  No keys would show `toá`, which is what `toán⌫` leaves, or `cof`: such a
  rest stays as it is, and marks work again from the next letter (`n` makes
  it `toán`) or the next Backspace (`coffee⌫⌫⌫⌫⌫heets → chết`).
- Arrow-left ends composition, and the text becomes committed Unicode:
  `tiếnsg`, `tiếsng`, `tiếg`.
- Esc during composition restores the raw keys:
  `tieengs{ESC} → tieengs`. Esc on raw or English text does
  nothing. The "Esc puts back keys" setting (default ON) controls this.
- Esc right after the space or sign that ended a word takes that word
  back too: `vieetj␠{ESC} → vieetj␠`. Once, only if the word changed, and
  only while that text still stands before the caret. Otherwise Esc is
  the host's.
- Deleting a whole word with Backspace ends it: what is typed next
  composes again (`c⌫chaof → chào`).
- **The host gets every key EasyKey has no use for.** Backspace and Esc
  with nothing to delete or restore, Enter and Tab (after the word is
  settled), arrows, Home, Delete, function keys and Ctrl, Alt or Win
  chords. Any of them but a bare modifier ends the word, which stays as
  it is shown; only Enter and Tab count as a word break. Backspace right
  after `tiếng␠` deletes the space and opens the word again, provided
  the host still has that text before an empty selection.
- **Back into a finished word.** Backspace over the space or sign after a
  word opens it again, with its keys, in Telex and VNI (check C-REEDIT).
  From `tieengs␠⌫` (`tiếng`):
  - `f/r/x/j` replace the tone: `tiềng`, `tiểng`, `tiễng`, `tiệng`. The next
    space keeps that, and the word can be opened once more.
  - `s` takes the tone away: `tiêngs`. The next space keeps that too.
  - Other marks change as well: `muons␠⌫o` is `muốn`.
  - A second ⌫ → `tiến`, then `f` → `tiền`.
- **The tone already there, typed again with its letters**, stays:
  `dieeux⌫ux` is `diễu`. Pressed once more, or with no letter in between,
  the key takes the tone away. Keys that spell an English word are left out
  (`bast⌫is` is `basis`).
- **Backspace first, then letters.** Where Backspace went to the host and a
  word of up to seven letters ends at the caret, the next letter goes on with
  that word: `tiến|⌫` and `ngf` is `tiềng`, `em đan|` and `g` is `đang`. A
  word without marks does so only if it reads as Vietnamese in its place, so
  English text can be edited. Inside a word nothing is taken over.
- **At the end of a word with marks** a key that changes one of them does so,
  although the word was finished before: after a click or an arrow the text
  service reads what stands before the caret. `tiếng|` and `f` is `tiềng`. A
  key that would only stand after the word (`tiếng|` and `s`) starts anew,
  and so does any key after a word without marks (`car|` and `s`).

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
- `vietnam` and `vietnamese` pass through unchanged. 1.3.8 was seen giving
  `Vietnam` and `Vietnamese`, perhaps through autocorrect of the host.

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
`vieets viết`, `dduowngf đường`, `hoais hoái`. The one difference: `w`
is a letter there unless a vowel comes before it. `w`, `tw` and `window`
stay, `uw ow aw` still give `ư ơ ă`.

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
- With the dictionary (§4), `6 7 8 9` may also come after the letters that
  follow theirs, if that gives a Vietnamese syllable: `tieng61 → tiếng`,
  `nguoi72 → người`, `duong972 → đường`. `win7` and `office365` stay.
- A repeated digit cancels and leaves one literal digit: `ma66 → ma6`,
  `ma11 → ma1`, `d99i → d9i`.
- Tone replacement works, last digit wins: `ma12 → mà`,
  `ma1234512345 → mạ`.
- `0` removes the tone (`ma10 → ma`). Elsewhere it is literal:
  `ma60 → mâ0`, `d90i → đ0i`, `ma0`. With the dictionary the word goes on
  after it: `toan102 → toàn`.
- Mid-word digits compose when the word is valid: `a1b → áb`,
  `a1.5 → á.5`, `ma1b → máb`. Leading and pure numbers stay literal:
  `1`, `12`, `2024`, `1a`, `m1a`, `a01`.
- **2.0 defect fix (R-COMPAT-2):** `tie61ng1 → tiếng`
  (`vni-defect-tie61ng1`, required pass). The 1.3.8 rows
  for this word and its capitals (`Tiêng1`, `TIÊNG1`, `TiÊnG1`) stay as the observed record. The 2.0
  expected values are `Tiếng`, `TIẾNG`, `TiẾnG`, added as 2.0 cases
  (check C-VNI1).

### 3.2 Tone placement (old style, default)
- Open diphthongs put the tone on the first vowel: `mái máo máu máy
  méo méu mía tíe mío míu hóa hóe hói dúa dúe dúi dúo húy`.
- Triphthongs put it on the middle vowel: `tiéu muói hoái hoáy quáy`.
- Closed syllables move it to the main vowel: `hoàn hoáng duán duóng
  tiến`. The pinned exception is unmodified `ie+n`: `tiens → tíen`.
- 102 cases in total.
- "Modern marks" (default OFF) puts the tone on the last vowel of open
  `oa oe uy`: `hoà`, `hoè`, `thuý`. In 1.x this is UNOBSERVED (check
  C-MODERN).

### 3.3 Free-mark ON (setting "Đặt dấu tự do", default OFF)
- ON adds tone-before-final: `masc → mác`, `mast → mát`, `masn → mán`,
  `masm → mám`, `masp → máp`, `masng → máng`, `masnh → mánh`,
  `masch → mách`.
- ON adds unlike-tone replacement: `masf → mà`, `mafr → mả`,
  `marx → mã`, `maxj → mạ`, `majs → má`.
- ON adds tone words `reset → rết`, `test → tét`, `hojcs → hóc`.
- Repeat-cancel, valid and diphthong cases are unchanged. OFF reverts
  everything.

### 3.4 Shortcuts / macro
- The table is empty by default and persisted per user.
- Expansion happens on space, Enter and `. , ! ? : ; ) " } ] >`. Tab, `(`,
  `-`, `/` and an apostrophe (`it's`) do not trigger. Esc cancels the
  expansion.
- Signs around the short form stay: `{ko} → {không}`, `_ko_ → _không_`,
  `[ko]`, `<ko>`, `*ko*`, `~ko~`. Not `@ko`, `#ko` and `$ko`, which are names.
- A short form may hold such signs itself: `k/c`, `a-b`, `:)`, `->`.
- A shortcut matches only the exact lowercase whole word: `KO`, `Ko`,
  `kO` and `xko` stay literal.
- Active in V and EV modes. In E mode it is active only when "Also use
  shortcuts in English mode" is ON (default OFF).
- Example: `ko␠ → khong␠` (the table entry was `ko → khong`).
- "Match capitalization" (default OFF): `Ko␠ → Không␠`, `KO␠ → KHÔNG␠`;
  `kO` stays literal. An entry that is written with capitals itself wins.
- The table is saved to and loaded from a text file, one `ko:không` on
  each line (UTF-8 or UTF-16; `;` starts a note). A table that has entries
  is not touched before the person chose between adding and replacing;
  adding keeps the entries that are there.

#### 3.4.1 Abbreviated consonants
Three settings, default OFF, for Telex and VNI.
- **Quick typing:** `cc gg kk nn pp qq tt` for `ch gi kh ng ph qu th`
  before the vowel, `nn cc` for `ng ch` after it.
- **First consonants:** `f j w` for `ph gi qu`.
- **Last consonants:** `g h k` for `ng nh ch`.
- The full form is used only if it is a real Vietnamese syllable, and
  each letter keeps the capital of the key that stands for it.
- An English word stays as typed (`dog`, `book`, `accept`, `inn`). With a
  tone key it can be both (`fair`, `phải`): V mode reads Vietnamese
  unless the word before is English, EV mode reads English unless the
  word before is Vietnamese.
- This is settled at the word break. A doubled first consonant shows its
  full form as soon as a vowel follows.
- Legacy, run on the same keys, also writes `achept`, `bing`, `bôch`,
  `och`: 2.0 differs there on purpose.

#### 3.4.2 A capital at the start of a sentence
One setting, default OFF.
- After `.`, `?` or `!` and a space, and after a line break. Opening
  quotes and brackets may stand in between.
- Not after an abbreviation (`v.v.`, `tp.`, `ths.` and others in the
  engine), not in a word that has capitals of its own (`iPhone`),
  not where EasyKey has seen no text yet.
- A click may lead into the middle of a sentence after Enter. The text
  service reads the text before the caret first, the hook forgets the line
  break with the click.
- Deleting the capital and typing the letter again keeps it small, and
  Esc takes the capital back with the word.

### 3.5 Modes V / EV / E
- Alt+Z cycles V → EV → E → V. The mode persists across restart.
- E: no composition (`tieengs` literal). V: composes every word. EV:
  composes Vietnamese and keeps English words (`tieengs → tiếng` in
  V/EV).
- Which words EV keeps as English is decided by the dictionaries (§4) and
  pinned by 2.0 cases.
- The icon of EasyKey in the taskbar shows the mode.
- "Only 2 modes" removes EV from the cycle and the window. The switch keys
  go V → E → V, and an app or default left on EV becomes V.
- The switch keys are one to four modifiers and a key (`Alt+Z`), or two
  modifiers or more alone (`Ctrl+Alt+Shift`). Those count when the first is
  let go, and only if no other key, mouse button or wheel was used meanwhile.
- After the switch keys a short notice names
  the new mode, the input method and the encoding near the bottom of the
  screen in use (on by default; in English mode it names the way back) and a
  short sound tells the modes apart (off by default). The notice never
  takes the focus or a click, and stays away while a game, a film or a presentation
  has the whole screen.
- Where an app runs as administrator and EasyKey does not, a notice says so
  once for each app.
- While Japanese, Chinese or Korean is chosen in Windows for the app in front, the
  hook leaves its keys alone.

### 3.6 Per-app memory
- With "Remember per app" ON, each app restores its own mode on focus.
  Observed: A=EV and B=E restore across focus switches.
- The code table is remembered by the same switch (1.x had a second
  one). Observed: A=TCVN3, B=VNI Windows.
- The switch keys, and "Encoding here" on the Apps page, choose for the
  app in front. The first page chooses the default: for every app without
  a choice of its own, and for the app the person came from. A first-seen app starts
  from the default (V, Unicode until changed).
- With the switch OFF, every app uses the default.
- EasyKey's own windows, the taskbar and the task switcher are not apps:
  the app that was in front before them stays "in front".
- An app is known by the name of its program file.

### 3.7 Code tables
- Output tables: Unicode (default), TCVN3 ABC, VNI Windows, Unicode
  combining.
- The per-table codepoints are pinned in `cases-probe.jsonl` (76 rows),
  check C-CODETBL. Unicode combining is Unicode with "Unicode tổ hợp" on
  (Typing page). The rows cover only some letters. For the others VNI
  Windows follows the published set: ẳ ẵ ặ are `aú aü aë`, í ì ỉ ĩ ị
  are `í ì æ ó ò`, ỵ is `î`.
- "Convert text" turns text between the tables. It
  recognises the old table by which reading gives Vietnamese words.
- The convert keys (none at first, Typing page) turn the copied text into
  Unicode in place and say from which table, or why nothing was done.
- The engine produces Unicode NFC. Conversion to the table is a pure
  function at the shell edge.
- The TSF path sends non-Unicode tables as the same code units that
  1.x produces. The host font interprets them.

### 3.8 Case / boundary interplay with shortcuts and password
These are covered by §3.4 and §3.10. Shortcuts never fire inside
password fields: 1.x leaves `ko␠` as `ko␠`.

### 3.9 Game mode
- In a listed game nothing of EasyKey touches a key, on
  either path, until the chat is open. Enter opens the chat and typing goes
  on in the mode of that app; the next Enter, Esc or a click closes it.
  Alt+Enter and Ctrl+Enter do not count. For games that open the chat with
  another key, the switch keys open it too.
- A chat command (`/w`) stays as typed up to the space after it.
- A list entry is an exe name, or a full path for that one file. "Use here"
  on the Apps page chooses for the app in front: type, game or off.
- Off: EasyKey leaves every key alone there, the switch keys too. KeePass,
  KeePassXC, Bitwarden and 1Password are off from the start; League of
  Legends and TFT are games from the start.
- In English mode outside games the hook also leaves every key alone,
  unless shortcuts are on in English mode.

### 3.10 Password fields (R-PRIV-2)
- Observed in 1.x: a native Win32 `Edit` with `ES_PASSWORD` keeps
  `tieengs`, `maf`, `as`, `maas` and the shortcut `ko␠` as typed. A
  WinForms box with the same style bit composed.
- 2.0 rule:
  - The TSF path uses the input scope (`IS_PASSWORD`) and the text
    store's password attribute.
    A browser moves the focus in another process and still speaks for the
    field from before right after Tab. Until it names another kind of
    field, or for 100 ms, keys stay raw there, 1000 ms on a computer with
    less than a quarter of its time idle. The next key puts the marks right.
  - The hook path checks the native control class plus the style. For
    fields without a window of their own (browsers, WPF, Electron) a
    worker thread asks UI Automation for the focused element's
    `IsPassword`. It reads no name, value or text.
  - While that answer is on its way, keys stay raw. A busy app is
    asked again for 1 s, or 10 s when its window has answered before
    or belongs to a browser. One
    that still names the field from before the Tab or click, or has not
    told of a move, is asked again for 200 ms, or 1 s when it was slow.
    After Tab it is asked for 800 ms, or 3 s when it was slow, and another
    field must keep the focus for 400 ms, or 1 s, before it counts. A
    computer with less than a quarter of its time idle counts as slow.
    If it is no password field, the next key puts the marks right. In a
    password field the keys are forgotten.
    An app that gives no answer then types normally.
  - After Enter, or when the app in front tells of a focus move, keys stay
    raw until the app has answered again, but for 300 ms at most. A later
    answer still counts. Moves that an app tells of by itself do this at most
    three times in two seconds, until the next Enter, Tab or click.
  - On uncertain detection, 2.0 fails safe to **raw**. There is no
    setting that turns this off.
- 2.0 keeps the WinForms case raw too, on purpose. It is pinned as a 2.0
  case.
- The TSF path asks at the start of each word. A host that refuses the
  question gets raw keys.

### 3.11 Mixed mode
- V, EV and E are three states of one setting, for the default and for each
  app (§3.6). What EV does with a word is in §4.

---

## 4. Dictionary layer (R-DICT-*)

### 4.1 Data
Three sorted text files in `crates/easykey-engine/data/`, written by
`tools/build_dict.py`:
- `vi-syllables.txt`: every valid syllable without its tone. The tone
  rule (a stop final takes only sắc or nặng) is code.
- `en-words.txt`: the English word list, with common names and a few
  words written in capitals or without their apostrophe (`usa`, `didnt`).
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
  So does a name from the Central Highlands: a syllable with an onset
  that ends in `k` where Vietnamese has `c`, if its keys are no English word:
  `Pék`, `Búk`, `Đak Pơ`, but `desk`.
- (b) An English word whose composed form is not a syllable stays
  literal, in V and EV. With smart typing off, EV mode still looks for English
  words, and a word that cannot be one syllable shows its keys.
- (c) Pairs: the language of the word before decides. A word that is
  both, such as `can`, passes the earlier language on. A full stop, Enter,
  arrow key or Backspace clears it. `the` always counts as English.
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
  - The setting "Correct the word before once it is clear" (default on)
    turns both directions off.
  - A Vietnamese sentence borrows English words. Those whose Vietnamese
    reading is rare or no word at all stay English after a Vietnamese word
    too: `bài test`. This is a reviewed list (`BORROWED`), with the words
    that make each one Vietnamese all the same: `bánh tét`, `hai lít`. V mode
    does so only for pairs that are English there on their own.
  - An English word that would be a syllable only with a late mark key (§2.1)
    stays as typed (`manga`). After a Vietnamese word a reviewed
    list (`LATE_VIETNAMESE`) is read as Vietnamese: `có there → có thể`. It
    shows its keys until the word break. In V mode the most common of them are
    Vietnamese with no word before them too, and at once: `theme → thêm`,
    `these → thế`, `there → thể`, `did → đi`. With free mark placement on, V
    mode does so for the whole list at the word break. After an English word
    they stay English: `change theme`. Two things hold for `theme` alone: in V
    mode it is `thêm` after English words that Vietnamese sentences borrow
    (`test thêm`, `add thêm`), unless the sentence is English before that, and
    `dark theme` or `đổi theme` stays in every mode. In EV mode with no language settled
    yet, chat shorthand (`ko`, `đc`, `k`, `em`) and a word that is Vietnamese
    without doubt are enough: `ko theme → ko thêm`, `theme vaof → thêm vào`.
- An English word after a `/` that starts a word is a command and stays as
  typed: `/theme`, `/gif`. `và/hoặc` is as before.
- Letters are never moved: a word that is in neither dictionary shows its
  keys when two tone keys far apart cancelled each other (`Haskell`).
  A doubled key still takes its mark back (`tetss → tets`).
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
  with `surface` set (check C-DICT).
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
  output. The reading used when there is no previous word is reviewed by
  hand (§4.2).
- GPL and CC BY-SA word data is not bundled and is not a build input.
  It may be used to measure coverage.

### 4.5 Private dictionary (optional, R-PDICT-*)
Full design: [`design/private-dictionary.md`](design/private-dictionary.md).
- **Off by default.** While it is off, no file exists and nothing is
  loaded. Output equals the bundled dictionaries alone.
- **Kinds:**
  - `keep`: always as typed, in V and EV. Matches the raw key word.
  - `vi`: accept as Vietnamese. Matches the composed word.
  - `en`: English in EV only. Matches the raw key word. Only in the file;
    the Settings page offers the other two.
- **Words taken back with Esc** (R-PDICT-9, its own setting, off by
  default) act as `lean`: when the keys read both ways, English, unless the
  word before is Vietnamese.
- **Precedence at a boundary:** password raw > E mode > private
  dictionary > §4.2 rules (a)-(c) > syllable gate.
- **Matching:** whole word, NFC, case-insensitive, and the place
  of the tone mark does not count (`hoà`, `hòa`). The typed case
  propagates on output (§2.6).
- **Surfaces:** full on TSF. On the hook fallback it is best effort on
  the engine word buffer, a named limitation.
- **Engine and storage:** the engine gets an immutable snapshot in
  `Context` and looks it up once per boundary. Storage, the hashed TIP
  snapshot and the privacy boundary are in
  [`architecture.md`](architecture.md) §6.3 and §12.

---

## 5. Settings

### 5.1 Settings model
- Every setting has a typed default. A missing, corrupt or
  out-of-range value falls back to the default and is logged without
  content.
- Defaults: mode V, Telex, Unicode, an empty shortcut list.
  - On: smart typing, Esc puts back keys, correct the word before, choices
    per app, notice after switching, start with Windows, warn of another
    Vietnamese keyboard, choose EasyKey as the keyboard, check for updates.
  - Off: free mark placement, modern marks, only 2 modes, Unicode combining,
    shortcuts in English mode, match capitalization, abbreviated consonants,
    capital at the start of a sentence, own words, words taken back with
    Esc, sounds, run as administrator, install updates automatically.
  - Language, light or dark follow Windows ("Auto"). The material is
    porcelain unless the installer was told otherwise.
- "Choose EasyKey as the keyboard" (R-ARCH-6): when an app comes to the
  front, and when the switch keys lead to Vietnamese or Mixed. Not in games
  nor where EasyKey is off. Where the user has English (United States), ENG
  goes with the English mode and VIE with the other two, both ways: choosing
  one in Windows changes the mode. In the taskbar and the list of
  Windows EasyKey carries an E under ENG and a V under VIE, in the theme in
  use; choosing another theme redraws them at once. After the person leaves EasyKey for
  another keyboard, only they, or the switch keys, bring it back.
- Changes apply immediately over IPC. No restart is needed.
- Storage locations and identifiers: [`architecture.md`](architecture.md) §7.

### 5.2 Settings from EasyKey Legacy
Settings › System and the welcome window offer it where a newer Legacy has
left a copy of its settings. It shows what will change, changes it when asked,
and can be undone. Legacy itself is never changed:
[`design/settings-migration.md`](design/settings-migration.md).

---

## 6. Tray and UI surfaces

### 6.1 Surfaces
- **Material:** the windows, the tray icon and the sounds are porcelain,
  glass, paper or ink, light or dark. The installer asks for it first, and
  Appearance changes it.
- **Season:** from 1 December to 6 January a Christmas theme is one more
  choice, and a Tết theme from 1 December to a week after the lunar new year. Afterwards the material from before comes back. An update in the
  season shows it while it installs and then asks which theme to keep.
- **Window:** 440 wide, in the Classic look 480, no sidebar. The first page shows and changes the
  mode, the switch keys, the input method and the encoding, and leads to
  Shortcuts, Convert text and Settings (Typing, Words, Apps, Appearance,
  System, About). Nothing to click is on the title bar, where Windows takes
  the clicks. Esc goes back, and closes the window on the first page.
- **Tray:** a click on the icon opens a small panel beside it with the
  modes, Convert text and the way to the window. It closes with Esc and when
  it loses the focus. The menu has three rows: open, update and exit. The icon is a V
  for Vietnamese, E and V for Mixed and an E for English; the tooltip names
  the mode, the input method and the encoding. System hides the icon for who
  wants only the logo of the keyboard in the taskbar; EasyKey then opens from
  the Start menu, or from the desktop, where System can put a shortcut.
- **Onboarding:** input method, switch keys, the icon in the tray, a
  shortcut on the desktop, and a "Gõ thử" try field,
  with the version and copyright at the bottom. It opens when EasyKey is
  started by hand and has not been set up yet; never on a start with
  Windows, a silent install or an update. "Start typing" leaves EasyKey
  in the tray, "Settings" does the same and opens Settings, closing the
  window keeps EasyKey running and onboarding for the next start by hand.
- **New version:** an arrow on the tray icon, and a block in the panel, on
  the first page and on the System page with what is new, "Update" and
  "Later". The menu of the icon has "Check for updates", which opens the panel
  to say how it went, and "Update to x.y.z" once there is one. It never opens
  a window by itself. A file that is not genuine is named there and cannot
  be installed. Only update information signed by a pinned certificate
  can supply release notes or stop typing on a bad version.
- **Glass:** the desktop shows, blurred, through Settings and the welcome
  window on Windows 11. They are solid without a graphics card and where
  transparency effects are off in Windows. The panel, "Convert text" and the
  box for the keys are always solid.
- **Drawing:** the graphics card draws Settings and the welcome window,
  through Direct3D 12. Its driver starts with the first window, not with
  EasyKey. The processor draws the panel by the tray, "Convert text" and the
  box for the keys, which have to open at once, and everything where there is
  no card, or an Intel one with a driver before 31.0.101.3000, which
  squeezes windows. If the card does not start, EasyKey opens again and the processor
  draws. A driver may keep its memory until the program ends, so once the
  windows are closed and nobody has touched the computer for two minutes,
  EasyKey starts anew in the tray.
- **Installer:** one window with the five themes and one box: start with
  Windows, in place of EasyKey Legacy where that one does so now. The
  material is also the icon in the Start menu.

### 6.2 Behavior contracts (tests, not screenshots)
- UX-IME-01: an Enter that confirms a composition never activates a
  default button, hotkey capture or onboarding Start.
- UX-DIALOG-01: focus trap, Esc/X follow the no-choice route, focus
  returns to the opener.
- UX-FOCUS-01, UX-ANNOUNCE-01: the status card and the "Typing in"
  row are UIA live status.
- UX-MOTION-01: follows the Windows animation setting.
- UX-ERROR-01: a hotkey conflict
  names the owner app.

---

## 7. Checks

The typing cases, their format and their checker are in
[`../corpus/README.md`](../corpus/README.md). How to run everything is in
[`development.md`](development.md).

| Check | Passes when |
|---|---|
| C-SHAPE | every case has the right shape and names its evidence |
| C-1.x | all 450 cases of 1.x pass, except those a 2.0 case replaces |
| C-VNI1 | `tie61ng1` and its capitals give `tiếng` |
| C-FREEMARK | free mark placement, on and off |
| C-REEDIT | going back into a finished word (Telex) |
| C-MACRO | shortcuts: what triggers them, in which mode |
| C-CODETBL | the 76 code table cases |
| C-DICT | the dictionary cases on the TSF path, the 1.x cases on the hook path |
| C-MODERN | modern marks |
| C-SURFACE | real keys in real windows: text boxes with and without a text store, Edge and its address bar, 32-bit apps, Store apps; beside the Vietnamese keyboards of Windows |
| C-PASSWORD | password fields stay raw, natively and in the browser |
| C-GAME | game mode: keys go through, the chat opens and closes |
| C-PERF | 99 of 100 keys take under 50 µs in the engine, and no key takes over 5 ms when one is held down or vowels are jumbled |
| C-PDICT | own words: every kind on both paths, off by default, the order of §4.5 |
| C-UX | the UX rules of §6.2, in the real windows |
| C-PKG | install, update, a broken and a tampered package, uninstall without leftovers |

A bar is never loosened to pass.
