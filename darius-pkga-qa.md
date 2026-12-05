# EasyKey audit fix Package A - QA (Darius)

- PR: #113 on branch `garen/audit-packet-fix` (commits `05af0f0` test, `e5e21c2` fix, base `6709317`)
- QA branch: `darius/qa-audit-pkga`
- Fixes covered: `A3-1`, `A10-2`, `A2-2` (from `darius-audit-qa.md`)

## Summary verdict table

| Item | Verdict | Notes |
|---|---|---|
| (a) Red/green + A3-1 repro | PASS | Red at `05af0f0` fails compile (`packetHonorable`, `restoreKeyIsCaps` undeclared). Green at `e5e21c2`: `PacketDeliveryTests` `22/22`, `EngineTests` `3606/3606`, `EngineStateTests` `94/94`. `packetHonorable(32, 32, 32)` and `canSelectForBackspaces(32, 32)` are `true`; `EasyKey.cpp:2852` loop sends all 32 backspaces. |
| (b) A10-2 Shift+CapsLock | PASS | `restoreKeyIsCaps(shiftDown, capsLockOn)` returns `shiftDown != capsLockOn` (`PacketDelivery.h:52-54`). Both `EasyKey.cpp:1993` (clipboard) and `EasyKey.cpp:2868` (step-by-step) use it. `handleMacro` (`2118`) left Shift-only for punctuation breaks. |
| (c) A2-2 SendBackspace guard | PASS | `EasyKey.cpp:1910` guards `IS_DOUBLE_CODE(vCodeTable) && !_syncKey.empty()`. Covers both empty-ledger paths (English-mode macro, Vietnamese mouse clear) while preserving the 2nd backspace when `_syncKey.back() > 1`. |
| (d) Diff audit + overflow path | PASS | Only `PacketDelivery.h`, `EasyKey.cpp` (4 sites), and `PacketDeliveryTests.cpp` changed. Overflow audit: `checkGrammar` caps at `<= 32`; `restoreRawKeys` caps at `32`; `checkMixedPhrase` with `fixLast` can emit `> 32`, which `packetHonorable` drops cleanly (`startNewSession()` + `return -1`). |
| (e) Live smoke | NOT REPRODUCED (build PASS, live input blocked) | `MSBuild` `Release|x64` built `EasyKey.exe` cleanly (exit `0`). `HKCU\Software\EasyKey` exported before and restored after. Automated Notepad `SendInput` smoke blocked on this seat because `GetForegroundWindow()` returned `0` (`FgHWND=0`), so `SendInput` did not deliver keystrokes to Notepad. |

Overall gate verdict: **PASS (code, unit tests, diff, and Release|x64 build verified; live Notepad input blocked on this seat by `FgHWND=0`, human/interactive smoke recommended if required before merge)**.

---

## (a) Red/green and A3-1 engine repro - PASS

- **Red (`05af0f0`)**: Built `PacketDeliveryTests` with `clang++ 23.1.6 -std=c++23`. Compilation failed as expected with 10 errors:
  - `PacketDeliveryTests.cpp:162-164`: `error: use of undeclared identifier 'packetHonorable'`
  - `PacketDeliveryTests.cpp:168`: `error: use of undeclared identifier 'restoreKeyIsCaps'`
- **Green (`e5e21c2`)**: Built and ran with `clang++ 23.1.6 -std=c++23`:
  - `PacketDeliveryTests`: `22/22 packet delivery tests passed`
  - `EngineTests`: `3606/3606 engine tests passed`
  - `EngineStateTests`: `94/94 engine state tests passed`
- **A3-1 repro (`a` + `s` + 31 `b` + `Esc`)**:
  - Engine output (`audit_repro_fixed.exe`): `code=1 (vWillProcess)`, `backspaceCount=32`, `newCharCount=32`.
  - Hook logic at `e5e21c2`:
    - `packetHonorable(32, 32, 32)` (`PacketDelivery.h:44-47`) is `true`.
    - `canSelectForBackspaces(32, 32)` (`PacketDelivery.h:34-36`) is `true` (Chromium autocomplete sends `Shift+Left`; non-Chromium sends `U+202F` and increments `backspaceCount` to `33`).
    - `EasyKey.cpp:2852`: `if (pData->backspaceCount > 0)` runs all `32` (or `33`) `SendBackspace()` calls, then sends all `32` replacement characters.
  - **Doubled-word outcome**: Gone by construction. Either the packet is inside `MAX_BUFF` and all backspaces + replacement characters are sent, or `!packetHonorable(...)` drops the entire packet at `EasyKey.cpp:2829-2832` (`startNewSession(); return -1;`).

---

## (b) A10-2: `a-s-s` under Shift+CapsLock - PASS

- `restoreKeyIsCaps(bool shiftDown, bool capsLockOn)` (`Sources/EasyKey/app-core/PacketDelivery.h:52-54`) returns `shiftDown != capsLockOn` (XOR).
- Verified in `PacketDeliveryTests.cpp:168`:
  - neither (`false, false`) -> `false` (lowercase)
  - Shift only (`true, false`) -> `true` (uppercase)
  - CapsLock only (`false, true`) -> `true` (uppercase)
  - Shift+CapsLock (`true, true`) -> `false` (lowercase)
- Both restore-key senders in `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp` use `restoreKeyIsCaps((_flag & MASK_SHIFT) != 0, (_flag & MASK_CAPITAL) != 0)`:
  - Clipboard path (`1993`): `keyCodeToCharacter(_keycode | (restoreKeyIsCaps(...) ? CAPS_MASK : 0))`
  - Step-by-step path (`2868`): `SendKeyCode(_keycode | (restoreKeyIsCaps(...) ? CAPS_MASK : 0))`
- Combined with the engine `a-s-s` restore packet (`code=3`, `backspaceCount=1`, `newCharCount=1`, `charData[0]=KEY_A`), Shift+CapsLock now retypes lowercase `s` (`as`), not `aS`.
- `handleMacro` (`EasyKey.cpp:2118`) was left Shift-only (`_flag & MASK_SHIFT ? CAPS_MASK : 0`), which is correct for punctuation macro breaks.

---

## (c) A2-2: `SendBackspace` guard - PASS

- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:1908-1919`:
  ```cpp
  static void SendBackspace() {
      SendInput(2, backspaceEvent, sizeof(INPUT));
      if (IS_DOUBLE_CODE(vCodeTable) && !_syncKey.empty()) { //VNI or Unicode Compound
          if (_syncKey.back() > 1) {
              SendInput(2, backspaceEvent, sizeof(INPUT));
          }
          _syncKey.pop_back();
      }
  }
  ```
- **Empty-ledger paths covered**:
  1. English-mode macro (`EasyKey.cpp:2774-2787` -> `handleMacro`): `_syncKey` is empty (or emptied after the 1st `SendBackspace` when `SendEmptyCharacter` pushed 1 entry). `SendBackspace` sends the primary backspace (`1909`) and skips `_syncKey.back()` / `pop_back()`.
  2. Vietnamese mode after `mouseHookProcess` calls `_syncKey.clear()` (`2948`): same safe skip.
- **Double-code behavior preserved**: When `IS_DOUBLE_CODE(vCodeTable)` (`2` or `3`) and `!_syncKey.empty()` with `_syncKey.back() > 1`, line `1915` still sends the second backspace and `1917` pops the ledger entry.

---

## (d) Diff audit - PASS

`git diff --stat 6709317..e5e21c2`:
- `Sources/EasyKey/app-core/PacketDelivery.h` (+19/-1)
- `Sources/EasyKey/tests/PacketDeliveryTests.cpp` (+30/-1)
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp` (+12/-5, four sites: `1910`, `1993`, `2829-2832` + `2852`, `2868`)

No unrelated files or behavior outside `A3-1`, `A10-2`, `A2-2` were touched.

**Overflow audit for `packetHonorable` (`EasyKey.cpp:2829-2832`)**:
- `checkGrammar` (`Engine.cpp:549, 595-603`): returns immediately when `_index >= MAX_BUFF`; `deltaBackSpace == 1` only occurs on `handleDelete`, which decrements `_index--` first, so `hBPC <= 31 + 1 = 32` (`<= MAX_BUFF`).
- `restoreRawKeys` (`Engine.cpp:1613-1634`): `_index <= 32`, `_stateIndex <= 32`.
- `checkMixedPhrase` with `mixedFixLast == 1` (`Engine.cpp:1590, 1605`): adds `1 + decision.lastShownCount` to `hBPC` and prepends `decision.lastText` + space to `text`, so a previous word + space + current word totaling `> 32` characters can emit `hBPC > MAX_BUFF` or `hNCC > MAX_BUFF`. On that case, `!packetHonorable(...)` calls `startNewSession()` and returns `-1` (consumes the triggering space/break key and resets the engine session instead of appending an un-erased replacement phrase).

---

## (e) Live smoke - NOT REPRODUCED (build PASS, live input blocked)

- **Build**: `MSBuild.exe /m /nologo /v:minimal /t:Rebuild /p:Configuration=Release /p:Platform=x64 Sources\EasyKey\win32\EasyKey\EasyKey.sln` succeeded with exit code `0`, producing `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`.
- **Registry**: Exported `HKCU\Software\EasyKey` before the test and restored it cleanly after.
- **Notepad `SendInput` smoke**: Launched `EasyKey.exe` and `notepad.exe` (`NotepadHWND=10617090`, `EditHWND=7277288`), but `GetForegroundWindow()` returned `0` (`FgHWND=0`) on this session even after `ShowWindow` + `SetForegroundWindow` + mouse click, so `SendInput` did not deliver keystrokes into Notepad (`After1`..`After4` were empty).
