# QA Gate Verdict: EasyKey PR #100 (Stale `vkCode` Read Fix)

**Verdict: PASS** (within PR #100's Residual 2 specification scope; 4 remaining same-class sites flagged below for Cino's widening vs follow-up decision)

- **PR**: `iamcino/EasyKey` #100 (`d8f1abb`, fix commit `451e4f7`, base `ef3f20c` / 1.1.12)
- **Branch**: `darius/qa-pr100`
- **Date**: 2026-12-02 (Saigon)
- **QA Gate**: Darius

## 1. Diff Audit (`451e4f7` vs `ef3f20c`)

- `Sources/EasyKey/app-core/EntryVkRead.h`: pure header defining `kEntryVkEscape = 0x1B`, `EntryVkConsumption`, and `consumeEntryVk(uint32_t entryVkCode)`.
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp`:
  - Adds `static_assert(kEntryVkEscape == VK_ESCAPE, ...)`.
  - Updates `updateModifierMaskOnly(WPARAM wParam, DWORD entryVkCode)` (called at line 2591) to consume `consumeEntryVk(entryVkCode)` for `SetModifierMask`, `UnsetModifierMask`, and both Escape comparisons.
  - Updates the four main-path sites (lines 2659–2676) to consume `consumeEntryVk(entryVkCode)` instead of `keyboardData->vkCode`.
- `Sources/EasyKey/tests/EntryVkReadTests.cpp`, `CMakeLists.txt`, `EasyKey.vcxproj`, `EasyKey.vcxproj.filters`: registers the new test target.
- No other behavior change. The diagnostic instrumentation (`viktor/stale-vk-fix-diag` @ `1ea0f38`) is **not** in PR #100.

## 2. Test Quality & Independent Suite Runs

- **Test quality (`EntryVkReadTests`, 26/26)**: Tests `consumeEntryVk(entry)` against a simulated `LiveKbSlot` overwrite (`0x57` -> `0x0E6F6A73`, `0x1B` -> `0x57`, `0x57` -> `0x1B`, `0xA0` -> `0x0E6F6A73`). It locks the pure `app-core` contract that `consumeEntryVk` returns the entry copy regardless of live-slot overwrites. Win32 hook wiring (`keyboardHookProcess`) is verified by diff inspection and live rig race logs.
- **MSVC `ctest` (13/13 passed)**:
  - `EngineTests`: 3584/3584
  - `EngineStateTests`: 94/94
  - `PacketDeliveryTests`: 15/15
  - `OwnWindowInputTests`: 2/2
  - `PasswordFocusTests`: 29/29
  - `MixedContextTests`: 7/7
  - `PendingRaceTests`: 32/32
  - `HeldKeyQueueTests`: 36/36
  - `HeldKeyAdmitTests`: 25/25
  - `EntryVkReadTests`: 26/26
  - `UpdateSignatureTests`: 18/18
  - `UpdateCleanupTests`: 9/9
  - `HttpBodyTests`: 19/19
- **ASan+UBSan portable set (Clang 23.1.6, `-fsanitize=address,undefined -fno-sanitize-recover=all -g -O1`, 10/10 portable targets passed)**:
  - `EngineTests` (3584/3584), `EngineStateTests` (94/94), `PacketDeliveryTests` (15/15), `OwnWindowInputTests` (2/2), `PasswordFocusTests` (29/29), `MixedContextTests` (7/7), `PendingRaceTests` (32/32), `HeldKeyQueueTests` (36/36), `HeldKeyAdmitTests` (25/25), `EntryVkReadTests` (26/26).

## 3. Rig Evidence Re-Scan (`C:\projects\easykey-aaa\viktor-fix\logs\`)

- `diag-p2-rig.log`: **32/32** `PASS omnibox=[www.]`
- `diag-clean-rig.log`: **32/32** `PASS omnibox=[www.]`
- `diag-p2-race.txt`: 1441 lines, 1408 `RACE` lines, 60 `replay=1` (all `entryVk=57`), **806** site checks (`mask`/`esc`/`unset`/`escUp`), **0** stale-read mismatches (120 replay site checks, 0 mismatches), `TIMEOUT=0`, `FLUSH route=engine` = 32, `FLUSH route=raw` = 0.
- `diag-clean-race.txt`: 1368 lines, 1354 `RACE` lines, 10 `replay=1` (all `entryVk=57`), **922** site checks, **0** stale-read mismatches (20 replay site checks, 0 mismatches), `diff_ptr_same_vk=6` (3 keydowns where `mask` and `esc` pointers differed from `entryKb` yet consumed `57`), `TIMEOUT=3`, `FLUSH route=engine` = 10, `FLUSH route=raw` = 0.

## 4. Residual 1 Separation (`diag-p2-stop2-*`)

- `diag-p2-stop2-rig.log`: 20 trials, 18 `PASS omnibox=[www.]`, 2 `LOST omnibox=[ww.]`.
- `diag-p2-stop2-race.txt`: 871 lines, 849 `RACE` lines, 37 `replay=1` (all `entryVk=57`), **510** site checks, **0** stale-read mismatches (66 replay site checks, 0 mismatches).
- Both losses are `TIMEOUT` (60 ms pending fallback) immediately followed by `FLUSH route=raw n=2 res=NormalUnconfirmed ... vk=57d,57u` (lines 369–370 and 848–849) and `replay-raw` (`extra=4F4B5257`).
- Confirmed: Residual 1 is a separate mechanism (pending-probe timeout fallback to raw flush) and carries zero stale-read mismatches; this fix neither causes nor masks it.

## 5. SAME-CLASS FLAG — Per-Site Judgment (`EasyKey.cpp`)

Call-order anchor in `keyboardHookProcess`:
- Line 2468: `keyboardData = (KBDLLHOOKSTRUCT *)lParam;`
- Line 2470: `const DWORD entryVkCode = keyboardData->vkCode;`
- Line 2514: `flushHeld(s_heldKeys.poll(heldResolutionNow(), nowTick));` -> calls `sendHeldKeys(...)` -> `SendInput(...)`, synchronously re-entering `keyboardHookProcess` on the hook thread, overwriting global `keyboardData` at line 2468, and returning without restoring `keyboardData`.

| Site (line) | Expression | Judgment | Call-order evidence |
|---|---|---|---|
| **2504** | `isFocusNavigationKey(keyboardData->vkCode)` | **SAFE** | Executes before `flushHeld` at 2514. Preceding calls (`commitForegroundWindow(..., true)` at 2498) do not inject keys or re-enter the hook; `keyboardData` still points to the current event's `lParam`. |
| **2506** | `isPrintableContentKey(keyboardData->vkCode)` | **SAFE** | Executes before `flushHeld` at 2514. Same branch as 2504; no nested injection/hook call has occurred since line 2468. |
| **2521** | `held.vkCode = keyboardData->vkCode;` | **SAME STALE-READ CLASS** | Sits after `flushHeld(...)` at 2514. If `flushHeld` at 2514 flushes queued keys via `SendInput`, the nested hook call overwrites `keyboardData` and does not restore it; line 2521 then reads the overwritten/stale slot instead of `entryVkCode`. (Adjacent `keyboardData->scanCode` at 2522 and `keyboardData->flags` at 2523 share this window.) |
| **2543** | `isPrintableContentKey(keyboardData->vkCode)` | **SAME STALE-READ CLASS** | Sits after `flushHeld(...)` at 2514 (and after the `isReplay` / `heldKeyAdmissible` block). On `isReplay` or fallthrough after a 2514 flush, `keyboardData` was overwritten by `SendInput` and never restored before line 2543. |
| **2598** | `_keycode = (Uint16)keyboardData->vkCode;` (game combat) | **SAME STALE-READ CLASS** | Sits after `flushHeld(...)` at 2514 (which runs unconditionally before the `!_game.inGame` admit guard at 2519). Line 2591 (`updateModifierMaskOnly(wParam, entryVkCode)`) already uses `entryVkCode`, while line 2598 still reads `keyboardData->vkCode`. |
| **2609** | `_keycode = (Uint16)keyboardData->vkCode;` (game chat) | **SAME STALE-READ CLASS** | Sits after `flushHeld(...)` at 2514; in game chat mode (`_game.chatOpen`), keys are held and flushed via 2514, so `SendInput` overwrites `keyboardData` before line 2609. (Main typing path at 2678 already uses `entryVkCode`.) |

### Recommendation

**Merge PR #100 as-is and open a follow-up package** for sites 2521 (plus adjacent `scanCode`/`flags` at 2522–2523), 2543, 2598, and 2609. PR #100 cleanly closes the exact Residual 2 modifier/Escape specification with verified rig (32/32 both profiles, 0 mismatches), local MSVC + ASan+UBSan, and green CI (`46804711104`). Widening PR #100 mid-gate would invalidate the existing traced rig and CI evidence for no gain over a targeted follow-up. *(The widening decision is Cino's.)*
