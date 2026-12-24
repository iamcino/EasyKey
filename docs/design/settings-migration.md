# Settings from EasyKey Legacy (planned)

**Not in 2.0.0.** Today the two programs keep their settings apart, and
the shortcut list can be typed again or loaded from a file
([`../spec.md`](../spec.md) §3.4). This page is the design for an import.
Requirements: `R-MIG-*` in [`../requirements.md`](../requirements.md) §3A.

## 1. Rules

- The person asks for it. It never runs by itself, and it can be done at
  any time after EasyKey is installed.
- It only reads Legacy: `HKCU\Software\EasyKey` is opened with `KEY_READ`.
  Whoever goes back to Legacy finds everything as it was.
- Rule M0: a value is read only once its format is known from comparing
  the registry before and after a change in Legacy's own window. Nothing is
  guessed, and nothing comes from its source.

## 2. What carries

| Item | Condition |
|---|---|
| Input method, encoding, mode, free mark placement | the value is one that is known; otherwise it is skipped and named |
| Shortcut list | merged; where both have an entry, the one in EasyKey stays |
| Mode and encoding per app | only known values |
| Other typing settings | only where the setting means the same in both |

What is known so far is in `corpus/legacy-registry-map.jsonl`. The formats
of the shortcut list and of the choices per app are not.

## 3. What never carries

| Item | Why |
|---|---|
| Start with Windows | the installer asks for it itself (R-PKG-7) |
| Run as administrator | a right that each program has to ask for |
| Update settings | they belong to the program that updates |
| Switch keys | shown as a hint; the person sets them again |
| Game list | names are shown; the paths may be out of date |
| Window positions and the like | not a preference |

## 4. Steps

1. **Read** the known values and make a plan: set, merge or skip, with a
   reason for each skip.
2. **Preview** in three groups: "Will be imported", "Kept as in EasyKey",
   "Not imported, and why". Cancel, Esc and X change nothing.
3. **Apply** so that a crash cannot leave half of it: write a backup, mark
   the import as running, write the values, mark it as done, tell the text
   service. If EasyKey starts and finds the mark "running", it puts the
   backup back and does not try again by itself.
4. **Undo** brings back the backup exactly and removes the shortcuts that
   the import added. Those edited since then stay, and the question says how
   many.

Importing again changes nothing that is already the same. Logs hold item
names and counts, never a shortcut, an app name or a value.

## 5. Check C-MIG

On Windows, with a prepared set of Legacy settings: nothing changes without
the person asking; each known item arrives; each item of §3 keeps its
default; a value out of range is skipped and named; an existing shortcut
wins; a second run changes nothing; a crash in the middle rolls back; undo
restores exactly; an attempt to write to Legacy fails; a marker word in the
shortcuts appears in no log.
