# EasyKey — Settings migration from EasyKey Legacy (design)

Requirements: `R-MIG-*` in [`../requirements.md`](../requirements.md) §3A.
Behavior summary and gate: [`../spec.md`](../spec.md) §5.2 and gate C-MIG (§7).
Mechanics in the component model: [`../architecture.md`](../architecture.md) §8.

## 0. Summary

- 2.0 **offers** an import. The user must opt in. It never runs by itself.
- 2.0 reads 1.x state to detect it, and to import it when the user asks.
  **It never writes, renames or deletes anything in Legacy.**

Unchanged: no forced migration (`R-TRANS-1`), the move choice and
channel pin (`R-TRANS-4..8`), and that 1.6.0 itself carries nothing.
The import runs inside 2.0, after 2.0 is installed. It is not part of
the 1.6.0 handoff.

## 1. Goals and non-goals

Goals:
- A user who moves can keep the settings that matter to them: method,
  mode, code table, their shortcut list and per-app memory. They do this
  with one explicit action and a preview of what will happen.
- Each import can be undone, and Legacy stays exactly as it was. The
  user can always go back to Legacy with their own settings.
- Clean-room: the migrator knows only value names and encodings that
  observation has pinned. Nothing comes from 1.x source.

Non-goals:
- No automatic or silent import, and no import "on first run unless
  declined".
- No two-way sync. No export from 2.0 back into Legacy. No writes to
  `HKCU\Software\EasyKey`.
- No import of installation, autostart, update-channel, elevation or
  transition state (§4).
- No import from Legacy into the private dictionary. Legacy has no
  observed user dictionary. See [`private-dictionary.md`](private-dictionary.md).

## 2. Source: what Legacy stores (as observed)

Root `HKCU\Software\EasyKey`, per user. This was observed on 1.3.6 and
1.3.9.0. Only the rows
marked *pinned* below may be read by the 2.0 migrator. Every other row
waits for the registry probe (§8).

| Legacy value | Meaning (observed) | Encoding status |
|---|---|---|
| `vInputType` | input method | **pinned** for `0` = Telex (baseline) and `2` = Simple Telex. The VNI value is **UNOBSERVED** |
| `vCodeTable` | output code table | **pinned** `0` Unicode, `1` TCVN3 ABC, `2` VNI Windows, `3` Unicode combining |
| `vLanguage`, `vMixedEnglish` | mode | **pinned** V=(1,0), EV=(1,1), E=(0,1)  |
| `vFreeMark` | free-mark placement | absent = OFF (baseline). The value written for ON is **UNOBSERVED** in the record |
| `macroData` | shortcut table | written when a shortcut is added. The byte format is **UNOBSERVED** |
| `smartSwitchKey` | per-app memory (mode and code table) | blob. Observed: grows from 2 to 6 entries; mode bytes V=0x21, EV=0x61, E=0x60. The full layout is **UNOBSERVED** |
| other settings (smart typing, Esc restore, modern marks, only-2-modes, quick typing, consonant rules, Alt+Z key, run as admin, start with Windows, warn other IME, auto-update, beep, switch notice, clipboard send, game list) | UI labels observed | value names and encodings **UNOBSERVED** |

Rule M0: an UNOBSERVED row is never guessed. Until the probe pins it, the
migrator treats it as "not carried, reason: format not verified". After
that, the row moves to §3 by a docs change that cites the probe
evidence.

## 3. What carries

Every carried item maps to a 2.0 setting in the 2.0 settings root
(`HKCU\Software\EasyKey2`, proposal in `architecture.md` §7). Each one
is validated by type and range. An out-of-range value is skipped and
reported. It is never clamped silently.

| Item | Legacy source | 2.0 target | Condition |
|---|---|---|---|
| Input method | `vInputType` | `InputMethod` = Telex / SimpleTelex / Vni | Telex and Simple Telex now. VNI after the probe pins its value |
| Code table | `vCodeTable` | `CodeTable` | values 0-3 |
| Typing mode | `vLanguage` + `vMixedEnglish` | `Mode` = V / EV / E | the pair must be one of the three observed pairs. Any other pair is skipped. If "only 2 modes" is ON in 2.0 and the source is EV, the source is imported as V and the preview says so |
| Free-mark | `vFreeMark` | `FreeMark` | absent → OFF now. ON after the probe pins the value |
| Shortcut list | `macroData` | 2.0 shortcut store | after the probe pins the format. Entries are merged (§5.3) |
| Per-app mode and code table | `smartSwitchKey` | 2.0 per-app table, keyed by image name | after the probe pins the layout. Only entries for the three observed mode bytes, and code tables 0-3, carry |
| Other user-facing typing and appearance toggles | value names | the matching 2.0 setting | only toggles whose 2.0 meaning is the same as the 1.x meaning. If a setting's meaning changes in 2.0, the setting stays at the 2.0 default and the preview says why |

## 4. What does not carry, and why

| Item | Why it never carries |
|---|---|
| Autostart (`Run\EasyKey`) | 2.0 owns its own `Run\EasyKey2` value from the installer. Touching Legacy's value is the installer's separate, explicit offer (`R-PKG-7`), not migration |
| Install location, image path, Uninstall data | installation facts, not preferences |
| Update settings and update channel, 1.6.0 pin state (`unset/legacy/moving/moved`) | channel state belongs to each product. Copying it could make the 2.0 updater act on a Legacy decision (`R-UPD-5`) |
| "Run as administrator" | an elevation choice. 2.0 asks for it on its own, with its own explanation. It is never inherited silently |
| Hotkey bindings | the 2.0 defaults and conflict check differ. The preview shows the Legacy binding as a hint, and the user sets it again in Settings |
| Game-mode app list | it holds executable paths. Paths are carried only if the probe pins the format *and* each path still exists. Otherwise the preview lists the names so the user can add them again. Default: not carried |
| Window positions, last-opened page, onboarding-done flags | UI state, not preferences |
| Anything UNOBSERVED (§2, rule M0) | clean-room: no guessed formats |

## 5. Flow

### 5.1 Where the offer appears (opt-in only)
- **Onboarding.** This appears only when 2.0 detects a Legacy settings
  root on the first run of 2.0 for this user. Onboarding shows an extra
  row, "Bring settings from EasyKey Legacy" / "Mang cài đặt từ EasyKey
  Legacy", as a toggle that is **off** by default. Leaving it off is a
  valid finish. Closing onboarding never imports anything.
- **Settings › Advanced › "Import from EasyKey Legacy…".** This is
  available at any time while a Legacy root exists, including long after
  onboarding.
- The offer never appears in a tray balloon, the update notice, or the
  1.6.0 transition dialog. 1.6.0 only says that the import exists.

### 5.2 Preview, then apply
1. **Read.** The migrator opens `HKCU\Software\EasyKey` read-only
   (`KEY_READ`, no `KEY_WRITE` ever requested) and reads each pinned
   value. It builds an *import plan*: a list of `{item, legacy_value
   summary, 2.0 target, action: set | merge | skip, reason}`.
2. **Preview dialog.** This is a kit dialog listing three groups:
   "Will be imported", "Kept as in 2.0", and "Not imported, and why". A
   shortcut list is shown as a count, with an expander to show the
   entries. Buttons: **Import** (primary) and **Cancel**. Esc, X and
   Cancel import nothing (UX-DIALOG-01).
3. **Apply** (two-phase, crash-safe):
   - a. Write a **backup** of every 2.0 value the plan touches to
     `%LOCALAPPDATA%\EasyKey2\migration\backup-<UTC timestamp>.json`
     (temp file + flush + rename). Then write
     `Migration\State=applying` and `Migration\Backup=<file>`.
   - b. Apply the plan to the 2.0 root, and the shortcut merge to the
     shortcut store.
   - c. Write `Migration\State=applied`, `Migration\AppliedAt`,
     `Migration\SourceVersion` (the Legacy image file version, if found)
     and `Migration\Items` (counts only).
   - d. Push the new settings over IPC. They take effect immediately and
     no restart is needed (`spec.md` §5.1).
4. **Crash finalize.** On the next shell start, if `State=applying`, the
   shell restores the backup, sets `State=rolled-back`, and offers the
   import again from Settings. It never re-applies by itself.

### 5.3 Shortcut merge rule
- 2.0 entries win on a key collision. The Legacy entry is shown in the
  preview as "skipped, already defined in 2.0", with both expansions
  side by side so the user can pick it by hand later.
- Keys are compared as the exact lowercase whole word, the same as the
  observed trigger rule (`spec.md` §3.4).
- Expansions are imported as text, unchanged. An entry whose key is
  empty, or longer than the 2.0 limit, is skipped and reported.

### 5.4 Idempotence
- Running the import again builds a fresh plan against the current 2.0
  state. Values already equal show as "already the same". Shortcuts
  already present are skipped. A second import never duplicates
  anything.
- The previous backup is kept until a newer import succeeds. Then only
  the newest backup is kept.

## 6. Rollback

There are three layers, from cheapest to strongest:
1. **Undo import.** Settings › Advanced shows "Undo last import
   (<date>)" while a backup exists. It restores exactly the values in
   the backup (two-phase, like apply) and removes the imported shortcut
   entries that the import added. Shortcuts the user has edited since
   the import are kept, and the confirmation says how many. Afterwards
   `State=undone`.
2. **Reset to defaults** (existing System row). This keeps the
   shortcut list, as the observed 1.x copy says, so it does not undo an
   imported shortcut list. The Undo row is the tool for that, and the
   copy says so.
3. **Legacy is untouched.** The importer never writes to Legacy, so the
   user can stop 2.0, start Legacy, and find every Legacy setting
   exactly as before. This is the rollback that always works.

Uninstalling 2.0 removes the migration backups together with the 2.0
settings, and only when the user opts in to settings removal (`R-PKG-6`,
`architecture.md` §10).

## 7. Safety, privacy, clean-room

- **Read-only on Legacy.** This is enforced by the access mask, and a
  test proves it: the C-MIG negative case opens the Legacy root with the
  migrator's code path and asserts that a write attempt fails.
- **No content in logs.** The migration log records item names, actions
  and counts. It never records shortcut keys or expansions, app names or
  values (`R-PRIV-2`).
- **On-device.** The import needs no network and sends nothing.
- **Double-composition guard is unchanged.** The import runs inside the
  2.0 shell and does not need Legacy to be running. If Legacy is running,
  the guard notice still shows (`R-ARCH-4`), and the import itself still
  works.
- **Clean-room.** The mapping table in §3 is built only from
  comparing the registry before and after a change in the 1.x UI. The
  probe records `{UI action, value name, before, after}` rows. No
  1.x source is opened, and no 1.x structure names beyond the observed
  value names are used.

## 8. Work and gate

- **Registry probe.** On a shipped 1.x build (1.5.1 or later),
  toggle each Settings control once in the 1.x UI. Diff
  `HKCU\Software\EasyKey` before and after, three repeats each, and
  restore the baseline byte-exact at the end. Outputs:
  `corpus/legacy-registry-map.jsonl`, plus the formats
  of `macroData` and `smartSwitchKey`, pinned from at least three
  known-content samples each. Each newly pinned item then moves into §3.
- **Migrator** (clean-room). Reader, plan builder,
  preview dialog, two-phase apply, finalize, Undo, and logs.
- **Gate C-MIG.** Every row is a state case (`expect_state`), run on
  Windows with a seeded Legacy root:
  - opt-in only: onboarding closed without the toggle leaves the 2.0
    root unchanged;
  - each pinned item imports to the right value;
  - each "does not carry" item stays at its 2.0 default;
  - an out-of-range value is skipped and reported;
  - a shortcut collision keeps the 2.0 entry;
  - a second run is idempotent;
  - a crash between a and c rolls back on the next start;
  - Undo restores byte-exact;
  - a Legacy root write attempt fails (negative case);
  - the log contains no shortcut text (negative case: seed a unique
    marker string and grep the log for it).

## 9. Open items

1. VNI `vInputType` value, `vFreeMark` ON value, and the `macroData` and
   `smartSwitchKey` formats: registry probe (rule M0 until then).
2. Whether the game-mode list carries (default: no, names shown only).
3. Standard-user accounts that stay on Legacy (requirements §13)
   are unaffected. The import exists only where 2.0 runs.
