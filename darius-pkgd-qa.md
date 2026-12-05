# EasyKey audit fix Package D - QA (Darius)

- PR: #115 on branch `garen/audit-heldkeys-gamecache` (commits `4ba3b2e` test, `ee5b86f` fix, base `6709317`)
- QA branch: `darius/qa-audit-pkgd`
- Fixes covered: `A2-1`, `A4-1`

## Summary verdict table

| Item | Verdict | Notes |
|---|---|---|
| (a) A2-1 red/green + trace | PASS | Red at `4ba3b2e` fails compile (`no member named 'requeueUnsent' in 'HeldKeyQueue'`). Green at `ee5b86f`: `HeldKeyQueueTests` `43/43`, `HeldKeyAdmitTests` `25/25`, `EngineTests` `3606/3606`, `EngineStateTests` `94/94`. `flushHeld` retries once, sets `_inputBypassedEngine = true`, requeues only `HeldRoute::Engine` once (`requeued_ = true`), next `poll` sends `Raw`, and `requeued_` resets only on a fresh burst when `held_.empty() && inFlight_ == 0`. |
| (b) A2-1 ordering, inFlight, cap | PASS | `requeueUnsent` (`HeldKeyQueue.cpp:129-140`) inserts at `held_.begin()` (ahead of keys typed meanwhile), decrements `inFlight_` guarded against underflow, and sets `firstHoldTick_ = now` so the 250 ms hard cap still bounds the requeued batch. |
| (c) A4-1 dead scan + game mode | PASS | `isCandidateEligibleCached` and `EnumChildWindows` scan removed (`EasyKey.cpp`). `GameModeState` discards `(void)candidateEligible` at `83` and `180`; both hook call sites pass `false`. `s_fgCandidateCache.exeIsGame` (`EasyKey.cpp:316-322`) is untouched and `EngineTests` (`3606/3606`) passes. |
| (d) Diff audit | PASS | Only `HeldKeyQueue.h`, `HeldKeyQueue.cpp`, `EasyKey.cpp`, and `HeldKeyQueueTests.cpp` changed. No unrelated behavior changes. |
| (e) Live smoke | NOT REPRODUCED (blocked on seat) | Automated `SendInput` GUI smoke is blocked on this seat (`GetForegroundWindow()` returns `0`, `FgHWND=0`, as observed in Package A); covered by unit tests and code trace. |

Overall gate verdict: **PASS (code, unit tests, and diff verified; live GUI smoke blocked on this seat by `FgHWND=0`)**.

---

## (a) A2-1 red/green and requeue trace - PASS

- **Red (`4ba3b2e`)**: `HeldKeyQueueTests` failed to compile with 3 errors (`no member named 'requeueUnsent' in 'HeldKeyQueue'` at `HeldKeyQueueTests.cpp:177, 183, 190`).
- **Green (`ee5b86f`)**: Built and ran with `clang++ 23.1.6 -std=c++23`:
  - `HeldKeyQueueTests`: `HeldKeyQueueTests: 43/43 passed`
  - `HeldKeyAdmitTests`: `HeldKeyAdmitTests: 25/25 passed`
  - `EngineTests`: `3606/3606 engine tests passed`
  - `EngineStateTests`: `94/94 engine state tests passed`
- **Hook trace (`Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:1167-1205`)**:
  - `sendHeldKeys` returns the `SendInput` count (`size_t`).
  - `flushHeld` calls `sent = sendHeldKeys(flush.keys, marker)`. On a short send (`sent < flush.keys.size()`), it retries the unsent tail once immediately (`resent = sendHeldKeys(tail, marker)`).
  - If `resent < tail.size()`, it erases the sent prefix, sets `_inputBypassedEngine = true`, and calls `s_heldKeys.requeueUnsent(tail, GetTickCount64())` only when `flush.route == HeldRoute::Engine`. A `HeldRoute::Raw` short send drops the tail after setting `_inputBypassedEngine = true`.
  - **Boundedness**: `requeueUnsent` sets `requeued_ = true` (`HeldKeyQueue.cpp:138`). On the next `poll(...)` (`98-120`), `requeued_ ? HeldRoute::Raw : HeldRoute::Engine` forces `HeldRoute::Raw`. Calling `requeueUnsent` a second time returns `false` (`130`). `requeued_` resets to `false` only when `held_.empty() && inFlight_ == 0` on a fresh burst `admit` (`29-33`).

## (b) A2-1 ordering, `inFlight_` accounting, and 250 ms cap - PASS

Verified in `Sources/EasyKey/app-core/HeldKeyQueue.cpp:129-140` and `HeldKeyQueueTests.cpp:167-192`:
- **Ordering**: `held_.insert(held_.begin(), keys.begin(), keys.end())` places the unsent tail at the head of `held_`, ahead of any keys admitted in the meantime.
- **`inFlight_` accounting**: `inFlight_ = inFlight_ >= keys.size() ? inFlight_ - keys.size() : 0` prevents unsigned underflow.
- **250 ms cap**: `firstHoldTick_ = now` resets the hold start tick to the requeue time, so `poll` still enforces the 250 ms cap on the requeued batch.

## (c) A4-1 dead scan and game-mode check - PASS

- Removed `isCandidateEligibleCached`, `EnumGameChildProc`, `isEligibleGameWindow`, and `ForegroundGameCandidateCache::eligible` from `EasyKey.cpp`.
- Both `GameModeState::onKeyboardBindingCheck` (`Sources/EasyKey/app-core/GameModeState.cpp:83`) and `GameModeState::onMouseBindingCheck` (`180`) discard `(void)candidateEligible`; both hook call sites (`EasyKey.cpp:2559, 2870`) pass `false`.
- `s_fgCandidateCache.exeIsGame` (`EasyKey.cpp:316-322`) and `GameModeState::onKeyboardBindingCheck` (`85`) are untouched, so saved-game combat entry continues to work.

## (d) Diff audit - PASS

`git diff --stat 6709317..ee5b86f`:
- `Sources/EasyKey/app-core/HeldKeyQueue.cpp` (+21/-1)
- `Sources/EasyKey/app-core/HeldKeyQueue.h` (+8)
- `Sources/EasyKey/tests/HeldKeyQueueTests.cpp` (+28)
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp` (+26/-68)

No unrelated files or behavior outside `A2-1` and `A4-1` were touched.

## (e) Live smoke - NOT REPRODUCED (blocked on seat)

Automated `SendInput` GUI smoke is blocked on this seat because `GetForegroundWindow()` returns `0` (`FgHWND=0`), as observed during Package A.
