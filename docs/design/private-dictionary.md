# EasyKey — Optional private dictionary (design)

Requirements: `R-PDICT-*` in [`../requirements.md`](../requirements.md) §7A.
Behavior summary and gate: [`../spec.md`](../spec.md) §4.5 and gate C-PDICT (§7).
Where it lives at runtime: [`../architecture.md`](../architecture.md) §6.3 and §13.

## 0. What it is

The private dictionary is a word list that the user owns, kept on their
own machine, that adjusts what the bundled dictionaries
(EN / VI / EN-VI, `R-DICT-*`) decide for particular words. It exists
because the bundled data cannot know a user's names, jargon, brands or
the loanwords they want composed.

The feature is **optional and off by default**. While it is off, no
file exists and nothing is loaded. 2.0 then behaves exactly as with the
bundled dictionaries alone.

## 1. Entry kinds

| Kind | Meaning at a word boundary | Example |
|---|---|---|
| `keep` | always leave the word as typed (raw keys, no composition), in V and EV modes | `mask`, `iphone`, a username |
| `vi` | accept the composed syllable or word as valid Vietnamese even when the bundled VI inventory rejects it | rare proper names, regional or loan syllables |
| `en` | treat the word as English in EV mode, so it is restored to literal, even if it is not in the bundled EN list | product names, technical terms |

- A word has at most one kind. Adding an existing word with a new kind
  replaces the kind, after a confirmation.
- `keep` is stronger than `en`: it also applies in V mode. `en` only
  acts in EV mode, the same as the bundled EN list.
- Entries are words, not shortcuts. Text expansion stays in the shortcut
  list (`spec.md` §3.4). The two features do not share storage.

## 2. Precedence

At a word boundary on the TSF path, the order is:

```
password field (fail-safe raw)  >  E mode (no composition)
  >  private dictionary  >  bundled EN / VI / EN-VI rules (spec §4.2)
  >  engine syllable gate
```

- The private dictionary can only *narrow or widen* what composes for
  one exact word. It never changes key maps, tone placement or the
  output code table.
- Password fields and E mode are above it on purpose. A private entry
  can never cause composition inside a password field.

## 3. Matching

- Normalisation: NFC, then Unicode lowercase. The case the user typed is
  kept on output, following the case rule (`spec.md` §2.6).
- `keep` and `en` entries match the **raw key word** (ASCII, what the
  user typed). `vi` entries match the **composed word** (for example
  `đắk`). This is how "`mask` stays `mask`" and "`Đắk` is valid" are
  both expressible.
- Whole word only. There is no prefix, substring or pattern matching.
- Limits: a word is 1-64 chars, and there are at most 50 000 entries.
  Import reports anything over these limits and does not truncate it.

## 4. Surfaces

- **TSF path: full support.** The TIP has the real word and boundary
  from the text store (`R-DICT-3`).
- **Hook fallback: best effort, named.** The engine's own word buffer
  is matched at the boundaries the hook path sees. Where those
  boundaries are wrong (rewrite races, focus moves), the entry may not
  apply. Corpus cases pin both surfaces (`surface: tsf` / `surface:
  hook`).
- **Engine purity is kept.** The engine crate receives an immutable
  lookup snapshot in its `Context`. It does no file I/O and no
  allocation per keystroke (`R-PERF-1`). The lookup runs once per word
  boundary, not once per key.

## 5. Storage and ownership

- **One file:** `%LOCALAPPDATA%\EasyKey2\private-dictionary.tsv`.
  - *Local*, not *Roaming*: roaming profiles copy `%APPDATA%` to domain
    servers, so they would take the words off the device.
  - The folder inherits the per-user profile ACL, so only this user,
    SYSTEM and admins can read it.
- **Format**, plain UTF-8 text that the user can read and own:
  ```
  # easykey2-private-dictionary v1
  # word<TAB>kind<TAB>note(optional)
  mask	keep
  đắk	vi	place name
  kubectl	en
  ```
  Lines starting with `#` are comments and blank lines are ignored.
  Unknown kinds are rejected on import, with a reason per line.
- **Writes are atomic.** The file is written as a temp file, flushed, and
  then renamed. The previous file is kept as `private-dictionary.bak`
  (one generation).
- **Single writer:** the shell process. The TIP never writes the file.
- **The user owns it.** The user can open, copy, edit or delete it
  outside EasyKey. The shell watches the file, reloads it when it
  changes, and on a parse error keeps the last good snapshot and shows
  the error with a line number. A bad file never disables typing.

## 6. Runtime distribution and the privacy boundary

- The shell parses the file and builds the snapshot. It sends the
  snapshot to TIP instances over the per-user IPC channel
  (`architecture.md` §6).
- **No plaintext in host processes.** The TIP runs inside every app the
  user types into. Those apps can crash, and Windows Error Reporting can
  upload their memory dumps. The snapshot the TIP receives therefore
  holds keyed hashes: SipHash-2-4 with a random 128-bit per-user key
  created when the feature is enabled, plus the entry kind. It does not
  hold the words. The TIP hashes the word at the boundary and looks it
  up.
  - This keeps a readable word list out of host dumps.
  - It is *not* a security boundary against the same user: the key and
    the file are readable by that user, and this is stated as such.
- **The privacy boundary, stated plainly:**
  - The private dictionary never leaves the device.
  - It is never sent over the network: no sync, no cloud, no telemetry,
    no counts in update requests.
  - It is never written to logs or crash reports by EasyKey, which logs
    counts only.
  - It is never read by any EasyKey component other than the shell
    (plaintext) and the TIP (hashed).
- **Residual, named:** the word currently being composed is held in the
  TIP's composition buffer in host memory, like any IME. That is not
  specific to this feature and cannot be removed.

## 7. Adding entries (explicit only)

- Settings › Typing › "Private dictionary" / "Từ điển riêng" page:
  - an on/off toggle;
  - a searchable list;
  - Add (word + kind), Edit, Delete;
  - Import…, Export…;
  - "Delete all".
- Quick add from the tray: "Keep last word as typed" / "Giữ nguyên từ
  vừa gõ". This adds the last committed raw word as `keep`, after a
  confirmation that shows the word. It is available only while the
  feature is on.
- **Words taken back with Esc are remembered, if the user allows it**
  (R-PDICT-9). They live in `learned-words.tsv`
  (`word<TAB>count`, at most 2 000), apart from this list, and only make
  EasyKey lean to English.
- **No other automatic learning.** EasyKey never adds words by itself from
  what the user types. Auto-learn would turn the file into a record of
  typed text. It is a non-goal, and adding it would need a new decision.

## 8. Import and export

- **Export** writes the v1 format to a path the user picks in the
  standard Save dialog. There is no clipboard export, no upload, and no
  default cloud folder.
- **Import** reads a v1 file the user picks:
  1. It validates every line (kind, length, NFC) and builds a plan:
     *add*, *replace kind*, *same, skip*, and *invalid* with a reason.
  2. A preview shows the counts per group, with an expander for the
     lines.
  3. The user chooses **Merge** (default) or **Replace all**. Replace
     all asks for a second confirmation and writes the `.bak` first.
  4. The write is atomic. Then the snapshot reloads.
- Import from Legacy: none. No Legacy user dictionary has been
  observed. Legacy shortcuts go to the shortcut list through
  [`settings-migration.md`](settings-migration.md), not here.

## 9. Lifecycle

- **Enable:** this creates the folder, the empty v1 file and the hash
  key.
- **Disable:** the snapshot is unloaded from the shell and from every
  TIP. The file is kept, so turning the feature back on restores the
  list. The page says this.
- **"Delete all":** this deletes the file, the `.bak` and the hash key,
  after confirmation.
- **Uninstall:** the private dictionary is removed only when the user
  opts in to removing settings and data. It is listed by name in that
  prompt.

## 10. Scope and gate

- Covers:
  - the file model, parser and validator;
  - the snapshot builder (hashed form);
  - IPC distribution;
  - engine `Context` lookup;
  - the Settings page and tray quick add;
  - import and export;
  - the lifecycle.
- **Gate C-PDICT:**
  - **Corpus cases** with a `private_dict` fixture field: each kind on
    `surface: tsf` and `surface: hook`, the precedence rows (password
    field and E mode win over a `vi` entry), case propagation, and the
    whole-word-only rule.
  - **Off by default:** a fresh install has no file and the same output
    as without the feature.
  - **Import:** merge and replace previews, invalid lines reported, a
    crash during the write leaves either the old or the new file, never
    a partial one.
  - **Privacy negative cases:**
    - Seed a unique marker word, then force a host crash dump with the
      TIP loaded, and grep the dump for the marker: zero hits.
    - Grep every EasyKey log for the marker: zero hits.
    - A network capture during enable, import and typing shows only the
      update-manifest traffic, with no marker.
  - **Performance:** the boundary lookup stays inside the C-PERF bar
    with 50 000 entries loaded.

## 11. Built so far

- Built: the file model, atomic write with backup, the hashed snapshot over
  IPC, the engine lookup on both paths, the Settings page (switch, list, add,
  remove, open folder), and R-PDICT-9.
- The key is new at every shell start and is not stored (§6 said per user).
- The shell reads the files at start and when the Words page opens. It does
  not watch them (§5), because of R-PERF-3.
- Not built: import and export with a preview, "Delete all", tray quick add,
  search in the list, and the crash-dump and network checks of C-PDICT.

## 12. Open items

1. Whether `keep` should also apply in E mode as a visual no-op. It is
   harmless, and the default here is "not needed".
2. Whether the tray quick add ships in 2.0.0 or later. Default: 2.0.0,
   off while the feature is off.
3. Wording for the page, tray item and confirmations.
