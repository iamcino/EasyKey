# QA Re-Gate Verdict: EasyKey PR #100 Widened (Post-Flush Entry Copies)

**Verdict: FAIL** (post-flush live reads of `keyboardData->flags` and `keyboardData->dwExtraInfo` remain at line 2523 in `keyboardHookProcess` after `flushHeld` at line 2516)

- **PR**: `iamcino/EasyKey` #100 (`ffa2849`, widening fix `68253b3`, docs `ffa2849`; prior gate PASS @ `d8f1abb` / `0ff29b4`)
- **Branch**: `darius/qa-regate`
- **Date**: 2026-12-02 (Saigon)
- **QA Gate**: Darius

---

## 1. Widening Diff Correctness & Exhaustive `keyboardData->` Enumeration

- **Entry capture (`EasyKey.cpp` lines 2468–2472)**: `entryVkCode`, `entryScanCode`, and `entryFlags` are captured once at hook entry immediately after `keyboardData = (KBDLLHOOKSTRUCT *)lParam;` and before `flushHeld(...)` at line 2516.
- **Six widened sites**: `postFlush = consumePostFlushEntry(entryVkCode, entryScanCode, entryFlags)` (line 2519) is consumed at:
  1. `held.vkCode = postFlush.heldVk` (line 2526, was 2521)
  2. `held.scanCode = postFlush.heldScan` (line 2527, was 2522)
  3. `held.flags = postFlush.heldFlags` (line 2528, was 2523)
  4. `isPrintableContentKey(postFlush.printableVk)` (line 2548, was 2543)
  5. `_keycode = (Uint16)postFlush.combatKeycode` (line 2603, was 2598)
  6. `_keycode = (Uint16)postFlush.chatKeycode` (line 2614, was 2609)
- **Two SAFE pre-flush sites (lines 2506, 2508; previously 2504, 2506)**: Untouched; both execute before `flushHeld` at line 2516.
- **Blocker — remaining post-flush live read at line 2523**:
  ```cpp
  if (!isReplay && heldKeyAdmissible((keyboardData->flags & LLKHF_INJECTED) != 0, (uint64_t)keyboardData->dwExtraInfo, s_rigAdmitInjected)
      && (!_game.inGame || _game.chatOpen)) {
  ```
  Line 2523 sits **after** `flushHeld(s_heldKeys.poll(heldResolutionNow(), nowTick));` (line 2516). When `flushHeld` flushes held keys via `SendInput(..., EASYKEY_REPLAY_ENGINE)` or `EASYKEY_REPLAY_RAW`, `SendInput` synchronously re-enters `keyboardHookProcess`, overwrites global `keyboardData` at line 2468 with the replayed key's `KBDLLHOOKSTRUCT*` (`LLKHF_INJECTED` set, `dwExtraInfo = EASYKEY_REPLAY_ENGINE` or `EASYKEY_REPLAY_RAW`), and returns without restoring `keyboardData`. Line 2523 then reads the overwritten `keyboardData->flags` (despite `entryFlags` already being captured at 2472) and `keyboardData->dwExtraInfo` (not captured at entry), causing `heldKeyAdmissible` to return `false` (`injected == true` and `extraInfo != EASYKEY_RIG_MARKER`). Any physical key (or rig-marked key) that triggers a flush at line 2516 is falsely rejected from `s_heldKeys.admit(...)`.

### Every `keyboardData->` read in `keyboardHookProcess` (lines 2463–2838)

| Line | Expression | Position vs `flushHeld` (2516) | Judgment | Notes |
|---|---|---|---|---|
| 2470 | `keyboardData->vkCode` | Pre-flush | **SAFE** | Entry capture `entryVkCode` |
| 2471 | `keyboardData->scanCode` | Pre-flush | **SAFE** | Entry capture `entryScanCode` |
| 2472 | `keyboardData->flags` | Pre-flush | **SAFE** | Entry capture `entryFlags` |
| 2473 | `keyboardData->flags & LLKHF_INJECTED` | Pre-flush | **SAFE** | Physical keydown counter |
| 2476 | `keyboardData->dwExtraInfo == EASYKEY_EXTRA_INFO` | Pre-flush | **SAFE** | Early return if own event |
| 2481 | `keyboardData->dwExtraInfo == EASYKEY_REPLAY_RAW && (keyboardData->flags & LLKHF_INJECTED)` | Pre-flush | **SAFE** | Line 2485 calls `flushHeld` then immediately returns at 2486 |
| 2488 | `keyboardData->dwExtraInfo == EASYKEY_REPLAY_ENGINE && (keyboardData->flags & LLKHF_INJECTED)` | Pre-flush | **SAFE** | Sets `isReplay = true` |
| 2505 | `keyboardData->flags & LLKHF_INJECTED` | Pre-flush | **SAFE** | Navigation / char-key tracking |
| 2506 | `isFocusNavigationKey(keyboardData->vkCode)` | Pre-flush | **SAFE** | Prior SAFE site (2504) |
| 2508 | `isPrintableContentKey(keyboardData->vkCode)` | Pre-flush | **SAFE** | Prior SAFE site (2506) |
| **2523** | `(keyboardData->flags & LLKHF_INJECTED) != 0` | **Post-flush** | **UNSAFE / BLOCKER** | Reads live `keyboardData->flags` after `flushHeld` (2516); `entryFlags` already exists at 2472 |
| **2523** | `(uint64_t)keyboardData->dwExtraInfo` | **Post-flush** | **UNSAFE / BLOCKER** | Reads live `keyboardData->dwExtraInfo` after `flushHeld` (2516); `dwExtraInfo` is not captured at entry |
| 2649 (via `writeDebugKeyLog` 2147–2148) | `keyboardData->vkCode`, `scanCode`, `flags`, `dwExtraInfo` | Post-flush | **DEBUG-ONLY** | Only executes when `vDebugKeyLog` is enabled; logs stale slot if a prior flush re-entered |

*(Commented-out `//LOG(... keyboardData->vkCode)` at lines 2666 and 2671 are inactive comments.)*

---

## 2. Test Quality & Independent Suite Runs

- **Test quality (`EntryVkReadTests`, 59/59)**: The 33 new checks (`testPostFlushReplayW`, `testPostFlushVkOnly`, `testPostFlushScanFlagsOnly`, `testPostFlushShiftEntry`) verify `consumePostFlushEntry(entryVk, entryScan, entryFlags)` against live-slot overwrites (`0xE6F6A73` / scan `0xE6` / flags `0x11`), vk-only vs scan/flags-only overwrite independence, and Left Shift (`0xA0` / scan `0x2A`) surviving a live-slot overwrite to W (`0x57` / scan `0x11`). They lock the pure `app-core` contract for the six `consumePostFlushEntry` fields, though they do not cover `heldKeyAdmissible` at Win32 line 2523.
- **MSVC `ctest` (13/13 passed, run locally on `ffa2849`)**:
  - `EngineTests`: 3584/3584
  - `EngineStateTests`: 94/94
  - `PacketDeliveryTests`: 15/15
  - `OwnWindowInputTests`: 2/2
  - `PasswordFocusTests`: 29/29
  - `MixedContextTests`: 7/7
  - `PendingRaceTests`: 32/32
  - `HeldKeyQueueTests`: 36/36
  - `HeldKeyAdmitTests`: 25/25
  - `EntryVkReadTests`: 59/59
  - `UpdateSignatureTests`: 18/18
  - `UpdateCleanupTests`: 9/9
  - `HttpBodyTests`: 19/19
- **ASan+UBSan portable set (Clang 23.1.6 llvm-mingw, `-fsanitize=address,undefined -fno-sanitize-recover=all -g -O1`, 10/10 passed)**:
  - `EngineTests` (3584/3584), `EngineStateTests` (94/94), `PacketDeliveryTests` (15/15), `OwnWindowInputTests` (2/2), `PasswordFocusTests` (29/29), `MixedContextTests` (7/7), `PendingRaceTests` (32/32), `HeldKeyQueueTests` (36/36), `HeldKeyAdmitTests` (25/25), `EntryVkReadTests` (59/59).
  - (`UpdateCleanupTests`, `HttpBodyTests`, and `UpdateSignatureTests` pass `/utf-8` in `CMakeLists.txt` and do not build under `llvm-mingw` clang.)

---

## 3. Rig Evidence Integrity (`C:\projects\easykey-aaa\viktor-fix\logs\`)

- **SHA256 & line-count verification**: All 9 `diag-widen-*` log files match the exact line counts and SHA256 hashes recorded in `FIX-REPORT.md`.
- **`widen-p2b-32` (profile2)**: `diag-widen-p2b-32-rig.log` **32/32** `PASS omnibox=[www.]` (0 lost). `diag-widen-p2b-32-race.txt`: 1409 `RACE` lines, 61 `replay=1` (`entryVk=57`), `flushEng=32`, `flushRaw=0`, `TIMEOUT=0`; site executions: `mask=258`, `esc=258`, `unset=155`, `escUp=155`, `held=516`, `hscan=516`, `hflags=516`, `print=258`, `combat=0`, `chat=0`; **0** skewed reads.
- **`widen-clean-32` (clean)**: `diag-widen-clean-32-rig.log` **32/32** `PASS omnibox=[www.]` (0 lost). `diag-widen-clean-32-race.txt`: 1356 `RACE` lines, 12 `replay=1` (`entryVk=57`), `flushEng=12`, `flushRaw=0`, `TIMEOUT=6` (none followed by raw flush); site executions: `mask=256`, `esc=256`, `unset=200`, `escUp=200`, `held=512`, `hscan=512`, `hflags=512`, `print=256`, `combat=0`, `chat=0`; **0** skewed reads.
- **Combat/chat zero-execution judgment**: `combat=0` and `chat=0` in both acceptance runs because the omnibox rig does not enter game mode. For those two specific sites (`postFlush.combatKeycode` at 2603 and `postFlush.chatKeycode` at 2614), `EntryVkReadTests` (59/59) plus code inspection of the uniform `consumePostFlushEntry` wiring (matching `heldVk`, `printableVk`, and `entryVkCode` in `updateModifierMaskOnly` at 2596) carry those two sites without requiring a separate game-mode rig run before merge — **once the line 2523 post-flush live read is fixed**.

---

## 4. Stop2 Separation (`widen-p2-stop2`)

- `diag-widen-p2-stop2-rig.log`: 19 trials, **17** `PASS omnibox=[www.]`, **2** `LOST omnibox=[ww.]` (trials 3 and 19).
- `diag-widen-p2-stop2-race.txt`: 806 `RACE` lines, 36 `replay=1` (`entryVk=57`), `flushEng=17`, `flushRaw=2`, `TIMEOUT=3`, **0** skewed reads; `mask=152`, `esc=152`, `unset=96`, `escUp=96`, `held=308`, `hscan=308`, `hflags=308`, `print=152`.
- Both losses are `TIMEOUT` followed by `FLUSH route=raw res=NormalUnconfirmed` (`vk=57d` at `t=265956843` and `vk=57d,57u` at `t=266006093`), confirming Residual 1 (owned by PR #101) with 0 skewed reads.

---

## 5. Verdict & Required Fix

**FAIL.** PR #100 must not be merged until line 2523 in `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp` stops reading `keyboardData->flags` and `keyboardData->dwExtraInfo` post-flush:
1. Capture `const ULONG_PTR entryExtraInfo = keyboardData->dwExtraInfo;` at hook entry (alongside `entryVkCode`, `entryScanCode`, `entryFlags` at lines 2470–2472).
2. Pass `(entryFlags & LLKHF_INJECTED) != 0` and `(uint64_t)entryExtraInfo` into `heldKeyAdmissible(...)` at line 2523 (or fold them into `consumePostFlushEntry` / `PostFlushConsumption` with unit coverage).
