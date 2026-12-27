# The user's own words (private dictionary)

Requirements: `R-PDICT-*` in [`../requirements.md`](../requirements.md) §7A.
Behavior in short: [`../spec.md`](../spec.md) §4.5. Its check is C-PDICT (§10).
Where it lives at runtime: [`../architecture.md`](../architecture.md) §6.3 and §12.

In the windows it is called "Từ riêng" / "Words". Parts marked *Planned* are
not in 2.0.0.

## 0. What it is

The private dictionary is a word list that the user owns, kept on their
own machine, that adjusts what the bundled dictionaries
(EN / VI / EN-VI, `R-DICT-*`) decide for particular words. It exists
because the bundled data cannot know a user's names, jargon, brands or
the loanwords they want composed.

The feature is **optional and off by default**. While it is off, no
file exists and nothing is loaded. EasyKey then behaves exactly as with the
bundled dictionaries alone.

## 1. Entry kinds

| Kind | Meaning at a word boundary | Example |
|---|---|---|
| `keep` | always leave the word as typed (raw keys, no composition), in V and EV modes | `mask`, `iphone`, a username |
| `vi` | accept the composed syllable or word as valid Vietnamese even when the bundled VI inventory rejects it | rare proper names, regional or loan syllables |
| `en` | treat the word as English in EV mode, so it is restored to literal, even if it is not in the bundled EN list | product names, technical terms |

- A word has at most one kind. Adding an existing word with a new kind
  replaces the kind.
- The Words page offers `keep` ("As typed") and `vi` ("Vietnamese"). `en` is
  only for the file.
- `keep` is stronger than `en`: it also applies in V mode. `en` only
  acts in EV mode, the same as the bundled EN list.
- Entries are words, not shortcuts. Text expansion stays in the shortcut
  list (`spec.md` §3.4). The two features do not share storage.

## 2. Precedence

At a word boundary the order is:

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

- **One file:** `%LOCALAPPDATA%\EasyKey\private-dictionary.tsv`.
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
- **Writes are atomic.** The file is written as a temp file, flushed, and
  then renamed. The previous file is kept as `private-dictionary.bak`
  (one generation).
- **Single writer:** the shell process. The TIP never writes the file.
- **The user owns it.** The user can open, copy, edit or delete it
  outside EasyKey. The shell reads it at start and when the Words page
  opens; it does not watch the file (R-PERF-3). On a parse error it keeps
  the last good snapshot. A bad file never disables typing.

## 6. Runtime distribution and the privacy boundary

- The shell parses the file and builds the snapshot. It sends the
  snapshot to TIP instances over the per-user IPC channel
  (`architecture.md` §6).
- **No plaintext in host processes.** The TIP runs inside every app the
  user types into. Those apps can crash, and Windows Error Reporting can
  upload their memory dumps. The snapshot the TIP receives therefore
  holds keyed hashes: SipHash-2-4 with a random 128-bit key, new at every
  start of the shell and never stored, plus the entry kind. It does not
  hold the words. The TIP hashes the word at the boundary and looks it
  up.
  - This keeps a readable word list out of host dumps.
  - It is *not* a security boundary against the same user, who can read
    the file.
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

- Settings › Words: a switch, the list, add and remove, and load and save
  (§8). While a line of the file cannot be read, a button opens its folder.
- *Planned:* search in the list, "Delete all", and "Keep last word as
  typed" in the tray, which adds the last word as `keep` after showing it.
- **Words taken back with Esc are remembered, if the user allows it**
  (R-PDICT-9). They live in `learned-words.tsv`
  (`word<TAB>count`, at most 2 000), apart from this list, and only make
  EasyKey lean to English.
- **No other automatic learning.** EasyKey never adds words by itself from
  what the user types. Auto-learn would turn the file into a record of
  typed text. It is a non-goal, and adding it would need a new decision.

## 8. Import and export

Settings › Words, "Use on another computer":

- **Save** writes the v1 format to a path the user picks in the standard
  dialog. There is no clipboard export, no upload, and no default cloud
  folder.
- **Load** reads a file the user picks, up to 16 MB: a v1 file, or one word
  on each line. A word without a kind is `vi` if it has Vietnamese letters
  and `keep` otherwise. Of two lines for one word the first counts.
  1. An empty list takes the words at once.
  2. Otherwise a question shows how many words the file and the list have and
     how many lines cannot be read. **Add** keeps what the list says
     about a word it has; **Replace all** takes the file alone. Esc does
     nothing.
  3. The write is atomic and keeps the `.bak`. Then the snapshot reloads.

## 9. Lifecycle

- **On:** the shell makes the folder and the file with the first word, and
  turns the switch on: a word entered is there to be used. Who turns it off
  later keeps it off.
- **Off:** the snapshot is unloaded from the shell and from every TIP. The
  file is kept, so turning it on again restores the list.
- **Uninstall:** the files are removed only when the person ticks "Delete my
  settings and shortcuts too".

## 10. Check C-PDICT

- **Cases** with a `private_dict` field: each kind on `surface: tsf` and
  `surface: hook`, the order of §2, capitals, whole words only.
- **Off by default:** a new install has no file and types as without the
  feature.
- **Writing:** a crash leaves the old or the new file, never half of one.
- **Speed:** the lookup stays inside C-PERF with 50 000 entries.
- *Planned:* a marker word that must not appear in a crash dump of a host
  app, in a log or in network traffic.
