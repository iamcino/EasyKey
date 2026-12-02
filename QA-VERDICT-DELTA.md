# QA Delta Verdict: EasyKey PR #100 Admissibility Revision (Line 2523 Fix)

**Verdict: PASS** (post-flush admissibility at line 2528 now consumes hook-entry `entryFlags` and `entryExtraInfo` via `consumePostFlushEntry`; zero post-flush decision-feeding live `keyboardData` reads remain)

- **PR**: `iamcino/EasyKey` #100 (`cd94e68`, fix `51b436d`, docs `cd94e68`; prior re-gate FAIL @ `ffa2849` / `e58985d`)
- **Branch**: `darius/qa-delta`
- **Date**: 2026-12-02 (Saigon)
- **QA Gate**: Darius

---

## 1. Line 2523 Fix Correctness

- **Entry capture (`EasyKey.cpp` lines 2472–2475)**: `const ULONG_PTR entryExtraInfo = keyboardData->dwExtraInfo;` is captured once at hook entry beside `entryVkCode` (2472), `entryScanCode` (2473), and `entryFlags` (2474), before `flushHeld` (2519).
- **`consumePostFlushEntry` (`EntryVkRead.h` lines 41, 61–87)**: `kEntryFlagInjected = 0x10` is defined without Windows headers; `PostFlushConsumption` adds `admitInjected` and `admitExtra`; `consumePostFlushEntry(entryVkCode, entryScanCode, entryFlags, entryExtraInfo)` sets `admitInjected = (entryFlags & kEntryFlagInjected) != 0` and `admitExtra = entryExtraInfo`.
- **Compile-time lock (`EasyKey.cpp` line 30)**: `static_assert(kEntryFlagInjected == LLKHF_INJECTED, "kEntryFlagInjected must be LLKHF_INJECTED");`.
- **Post-flush decision (`EasyKey.cpp` lines 2522, 2528)**: `postFlush = consumePostFlushEntry(entryVkCode, entryScanCode, entryFlags, (uint64_t)entryExtraInfo)` feeds `heldKeyAdmissible(postFlush.admitInjected, postFlush.admitExtra, s_rigAdmitInjected)` at line 2528.
- **Remaining post-flush decision reads**: **None.** No post-flush live `keyboardData` read feeding any control-flow, admissibility, or engine decision remains in `keyboardHookProcess`.

---

## 2. Exhaustive `keyboardData->` Re-Enumeration

Line-by-line comparison against the `QA-VERDICT-REGATE.md` (`e58985d`) baseline table: line shifts (+2/+3 at entry/pre-flush from adding `entryExtraInfo` at 2475 and comment edits; +5 at 2528+ from the 2-line comment at 2526–2527; +2 in `writeDebugKeyLog` from `static_assert` at line 30) are all accounted for.

| Line (Delta) | Baseline (`ffa2849`) | Expression | Position vs `flushHeld` (2519) | Judgment | Notes |
|---|---|---|---|---|---|
| 2472 | 2470 | `keyboardData->vkCode` | Pre-flush | **SAFE** | Entry capture `entryVkCode` |
| 2473 | 2471 | `keyboardData->scanCode` | Pre-flush | **SAFE** | Entry capture `entryScanCode` |
| 2474 | 2472 | `keyboardData->flags` | Pre-flush | **SAFE** | Entry capture `entryFlags` |
| 2475 | *(new)* | `keyboardData->dwExtraInfo` | Pre-flush | **SAFE** | Entry capture `entryExtraInfo` |
| 2476 | 2473 | `keyboardData->flags & LLKHF_INJECTED` | Pre-flush | **SAFE** | Physical keydown counter |
| 2479 | 2476 | `keyboardData->dwExtraInfo == EASYKEY_EXTRA_INFO` | Pre-flush | **SAFE** | Early return if own event |
| 2484 | 2481 | `keyboardData->dwExtraInfo == EASYKEY_REPLAY_RAW && (keyboardData->flags & LLKHF_INJECTED)` | Pre-flush | **SAFE** | Calls `flushHeld` at 2488, returns at 2489 |
| 2491 | 2488 | `keyboardData->dwExtraInfo == EASYKEY_REPLAY_ENGINE && (keyboardData->flags & LLKHF_INJECTED)` | Pre-flush | **SAFE** | Sets `isReplay = true` |
| 2508 | 2505 | `keyboardData->flags & LLKHF_INJECTED` | Pre-flush | **SAFE** | Navigation / char-key tracking |
| 2509 | 2506 | `isFocusNavigationKey(keyboardData->vkCode)` | Pre-flush | **SAFE** | Prior SAFE site |
| 2511 | 2508 | `isPrintableContentKey(keyboardData->vkCode)` | Pre-flush | **SAFE** | Prior SAFE site |
| **2528** | **2523** | `heldKeyAdmissible(postFlush.admitInjected, postFlush.admitExtra, s_rigAdmitInjected)` | Post-flush | **FIXED** | Consumes entry copies via `postFlush`; zero live `keyboardData` reads |
| 2654 (`writeDebugKeyLog` 2149–2150) | 2649 (2147–2148) | `keyboardData->vkCode`, `scanCode`, `flags`, `dwExtraInfo` | Post-flush | **DEBUG-ONLY (left as-is)** | Acceptable: guarded by `vDebugKeyLog`, feeds no decision, and keeps stale overwrites visible in the debug key log |

*(Commented-out `//LOG(... keyboardData->vkCode)` at lines 2671 and 2676, shifted from 2666 and 2671, are inactive.)*

---

## 3. Test Quality & Independent Suite Runs (`cd94e68`)

- **Test quality (`EntryVkReadTests`, 80/80)**: The 21 new checks (3 in `testPostFlushReplayW`, 12 in `testPostFlushAdmitPhysical`, 6 in `testPostFlushAdmitRigMarked`) lock admissibility consumption against live-slot overwrites with `LLKHF_INJECTED` + `EASYKEY_REPLAY_ENGINE` (`0x4F4B5245`) and `EASYKEY_REPLAY_RAW` (`0x4F4B5257`), asserting decision inequality (`fromEntryOff != fromLiveEngine`, `fromEntryOff != fromLiveRaw`, `fromEntryOn != fromLiveEngineOn`, and `fromEntry != fromLive` for `EASYKEY_RIG_MARKER` with switch on). They fail if the admissibility inputs are taken from the live slot.
- **MSVC Release `ctest` (13/13 passed, run locally on `cd94e68`)**:
  - `EngineTests` (3584/3584), `EngineStateTests` (94/94), `PacketDeliveryTests` (15/15), `OwnWindowInputTests` (2/2), `PasswordFocusTests` (29/29), `MixedContextTests` (7/7), `PendingRaceTests` (32/32), `HeldKeyQueueTests` (36/36), `HeldKeyAdmitTests` (25/25), `EntryVkReadTests` (80/80), `UpdateSignatureTests` (passed), `UpdateCleanupTests` (9/9), `HttpBodyTests` (19/19).
- **ASan+UBSan portable set (`clang++ 23.1.6` llvm-mingw, `-fsanitize=address,undefined -fno-sanitize-recover=all -g -O1`, 10/10 passed)**:
  - `EngineTests`: 3584/3584
  - `EngineStateTests`: 94/94
  - `PacketDeliveryTests`: 15/15
  - `OwnWindowInputTests`: 2/2
  - `PasswordFocusTests`: 29/29
  - `MixedContextTests`: 7/7
  - `PendingRaceTests`: 32/32
  - `HeldKeyQueueTests`: 36/36
  - `HeldKeyAdmitTests`: 25/25
  - `EntryVkReadTests`: 80/80
  - *(The three `/utf-8` targets — `UpdateSignatureTests`, `UpdateCleanupTests`, `HttpBodyTests` — are excluded under llvm-mingw and passed under MSVC.)*
- **CI run `46873474465` on `cd94e689bd89f5b84c48fd666468a947581736e2`**: green (`engine-tests-sanitize`, `engine-tests (ubuntu-latest)`, `engine-tests (windows-latest)`, `build`, `attest`).

---

## 4. Rig Admissibility & Profile2 Parity (`C:\projects\easykey-aaa\viktor-fix\logs\`)

- **SHA256 & line-count verification**: All 9 `diag-regate-*` files listed in `FIX-REPORT.md` (`cleanb-32`, `p2b-32`, `p2-stop2`) match the recorded line counts and SHA256 hashes identically.
- **Full 8-log rescan**:
  - `diag-regate-clean-32`: 31 PASS, 1 LOST (`ww.`), `hadmit=512` (0 skew), `otherSkew=0`, `flushEng=0`, `flushRaw=1` (`NormalUnconfirmed`), `TIMEOUT=19`, `replayW=1`.
  - `diag-regate-cleanb-32`: **32 PASS, 0 LOST**, `hadmit=512` (0 skew), `otherSkew=0`, `flushEng=4`, `flushRaw=0`, `TIMEOUT=16`, `replayW=4`.
  - `diag-regate-p2-32`: 29 PASS, 3 LOST (`ww.`), `hadmit=516` (0 skew), `otherSkew=0`, `flushEng=29`, `flushRaw=3` (`NormalUnconfirmed`), `TIMEOUT=3`, `replayW=51`.
  - `diag-regate-p2b-32`: 29 PASS, 3 LOST (`ww.`), `hadmit=516` (0 skew), `otherSkew=0`, `flushEng=29`, `flushRaw=3` (`NormalUnconfirmed`), `TIMEOUT=4`, `replayW=60`.
  - `diag-regate-p2c-32`: 29 PASS, 3 LOST (`ww.`), `hadmit=516` (0 skew), `otherSkew=0`, `flushEng=29`, `flushRaw=3` (`NormalUnconfirmed`), `TIMEOUT=3`, `replayW=61`.
  - `diag-regate-p2d-32`: 29 PASS, 3 LOST (`ww.`), `hadmit=516` (0 skew), `otherSkew=0`, `flushEng=29`, `flushRaw=3` (`NormalUnconfirmed`), `TIMEOUT=3`, `replayW=55`.
  - `diag-regate-p2e-32`: 29 PASS, 3 LOST (`ww.`), `hadmit=516` (0 skew), `otherSkew=0`, `flushEng=28`, `flushRaw=3` (`NormalUnconfirmed`), `TIMEOUT=6`, `replayW=60`.
  - `diag-regate-p2-stop2`: 31 PASS, 1 LOST (`ww.`), `hadmit=516` (0 skew), `otherSkew=0`, `flushEng=30`, `flushRaw=1` (`NormalUnconfirmed`), `TIMEOUT=2`, `replayW=60`.
- **Judgments**:
  - **(a) `hadmit` evidence**: Proves admissibility consumes entry values on the rig. `hadmit` ran 512/512 (clean) and 516/516 (each profile2 log) with 0 skewed reads, matching entry `inj=1` and `extra=4F4B5247` (`EASYKEY_RIG_MARKER`) on every held rig W.
  - **(b) Profile2 29/32 parity**: **PASS-able.** Every single loss across all five `stop99` profile2 runs (and `p2-stop2`) has `flushRaw == LOST` with `res=NormalUnconfirmed` following `TIMEOUT` — Residual 1, owned by PR #101 (already PASSed). PR #100 and PR #101 merge together per Cino's decision; literal 32/32 on profile2 without PR #101 does not block PR #100.

---

## 5. Verdict

**PASS.** PR #100 (`cd94e68`) is cleared for joint merge with PR #101 on Cino's word. Do not merge from QA.
