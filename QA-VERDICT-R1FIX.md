# QA Gate Verdict: EasyKey PR #101 (Residual-1 Timeout-Flush Fix)

**Verdict: PASS**

- **PR**: `iamcino/EasyKey` #101 (`viktor/residual1-fix` @ `2abde1f`, fix `12d1b9e`, characterization `3a8f776`, base `ef3f20c`)
- **Branch**: `darius/qa-r1fix`
- **Date**: 2026-12-02 (Saigon)
- **QA Gate**: Darius

---

## 1. Fix Correctness vs the Proven Mechanism

The proven mechanism (`R1-VERDICT.md` @ `14d0355`) was: (a) a pending timeout while keys were held cleared `PW_PENDING` and bumped `_probeGen` on that tick; (b) `HeldKeyQueue::poll` on the same tick saw `NormalUnconfirmed` with `heldWhilePending_ == true` and raw-flushed (`HeldRoute::Raw`), bypassing the engine; (c) the late not-password answer (`63 ms`, `94 ms`, `78 ms` later) saw `resultGen != _probeGen` and was dropped (`drop=1`).

Diff `12d1b9e` closes this exact ordering without opening a new loss path:

1. **Timeout tick (`EasyKey.cpp:1107-1119`, `PasswordState.cpp:41-62`):** `isPasswordRawActiveOnHookThread` computes `keysHeldForProbe = !s_heldKeys.empty() && s_heldKeys.heldWhilePending()` and passes it to `passwordAfterPendingTimeoutForAttempt`. When `currentState == kStatePending && now >= deadline` and `keysHeldForProbe` is true, `t.changesWord = true`, `t.nextState = kStateNormal`, `t.bumpGeneration = false`, and `t.answerStillInFlight = true`. Upon CAS success on `_passwordStateWord`, `_probeGen` is **not** bumped and `s_heldKeys.armAnswerInFlight(nowTick)` sets `answerInFlight_ = true` and `answerRetireAt_ = nowTick + kAnswerRetirementMs`. Empty-queue timeouts (`!keysHeldForProbe`) and callers omitting the parameter still set `bumpGeneration = true` and `answerStillInFlight = false` (preserving the generation 38 and 98 path).
2. **Same-tick `pollHeldKeys` (`EasyKey.cpp:1153-1157, 2530`, `HeldKeyQueue.cpp:72-108`):** `takeRetirementBump(heldResolutionNow(), now)` returns `false` because `now < answerRetireAt_`. `HeldKeyQueue::poll` enters `if (answerInFlight_)` with `NormalUnconfirmed` and `now < answerRetireAt_`, returning `HeldFlush()` (`HeldRoute::None`). The held keys remain queued.
3. **Late answer (`EasyKey.cpp:914-937`, `PasswordState.cpp:32-37`):** `applyPasswordProbeResultFromWorker` checks `resultGen != _probeGen` — since `_probeGen` was not bumped, `resultGen == _probeGen` and the answer is not dropped. For `!isPass` from `PW_NORMAL`, `publishNotPasswordGeneration(resultGen)` records `_resolvedNotPasswordGen = resultGen`. `wakeHeldKeysFromWorker()` posts `WM_TIMER` to the hook thread, where `pollHeldKeys` sees `HeldResolution::NotPasswordAnswered` and `HeldKeyQueue::poll` (`HeldKeyQueue.cpp:97-98`) executes `take(HeldRoute::Engine, now)`, clearing `answerInFlight_` and `heldWhilePending_`.
4. **Newer probe while `answerInFlight_` is true (`HeldKeyQueue.cpp:106-107`):** If a new focus event schedules a probe (`PW_PENDING` + `_probeGen` bump), `poll` receives `HeldResolution::Pending`, clears `answerInFlight_ = false` (retiring the older wait), and keeps the keys queued under `Pending` (bounded by `kMaxHoldMs` from `firstHoldTick_`).

## 2. Backstop Design

Trial r14 had hold start `261014609`, timeout `261014812`, and answer `261014875` (63 ms after timeout, hold age 266 ms > `kMaxHoldMs` = 250 ms).

- **Exemption from first-hold cap:** In `HeldKeyQueue::poll` (`HeldKeyQueue.cpp:93-110`), `if (answerInFlight_)` executes *before* `if (now - firstHoldTick_ >= kMaxHoldMs)`. Keys whose probe answer is in flight are therefore exempt from the first-hold cap.
- **250 ms retirement from timeout instant:** `armAnswerInFlight(now)` sets `answerRetireAt_ = now + kAnswerRetirementMs` (`kAnswerRetirementMs = kMaxHoldMs = 250`).
- **Single one-shot bump at retirement:** `pollHeldKeys(now)` (`EasyKey.cpp:1153-1157`) calls `s_heldKeys.takeRetirementBump(heldResolutionNow(), now)` before `s_heldKeys.poll(...)`. `takeRetirementBump` (`HeldKeyQueue.cpp:72-81`) returns `true` only when `answerInFlight_ && !held_.empty() && resolution == HeldResolution::NormalUnconfirmed && now >= answerRetireAt_`, clearing `answerInFlight_ = false`. `_probeGen.fetch_add(1)` fires once; a second poll sees `answerInFlight_ == false` and does not bump again.
- **Never-answers bound:** At `timeout + 250 ms`, `takeRetirementBump` bumps `_probeGen` (making any subsequent answer stale), and `poll` raw-flushes (`HeldRoute::Raw`) via `now - firstHoldTick_ >= kMaxHoldMs` / `NormalUnconfirmed` (`heldWhilePending_ == true`).
- **310 ms worst-case added latency:** Correctly derived and bounded on every path. In `HeldKeyQueue::poll` (`HeldKeyQueue.cpp:84-88`), if a prior replay is still in flight (`inFlight_ > 0`), `poll` waits at most `kInFlightTimeoutMs` (60 ms) from `lastInjectTick_` before clearing `inFlight_ = 0` and raw-flushing. Even if `now >= answerRetireAt_` while `inFlight_ > 0`, `takeRetirementBump` bumps `_probeGen` and retires `answerInFlight_` at `timeout + 250 ms`, and the raw flush occurs at most `kInFlightTimeoutMs` (60 ms) later, giving `250 + 60 = 310 ms` past the 60 ms timeout.

## 3. Password Safety (Absolute)

- **Unconfirmed resolution never engine-flushes:**
  - With `answerInFlight_ == true` and `NormalUnconfirmed` (`HeldKeyQueue.cpp:101-105`), `poll` only returns `HeldRoute::None` or `HeldRoute::Raw`.
  - With `answerInFlight_ == false` and `NormalUnconfirmed` (`HeldKeyQueue.cpp:118-123`), `poll` calls `take(heldWhilePending_ ? HeldRoute::Raw : HeldRoute::Engine, now)`. Every key held while `PW_PENDING` sets `heldWhilePending_ = true` in `admit()` (`HeldKeyQueue.cpp:31-32`), and `heldWhilePending_` is only cleared in `take()` when `held_` is drained. No key held for a pending probe can ever reach the engine on `NormalUnconfirmed`.
- **Password answer while armed raw-flushes:** When `answerInFlight_ == true` and `resolution == HeldResolution::Password` (`HeldKeyQueue.cpp:99-100`), `poll` returns `take(HeldRoute::Raw, now)`, and `takeRetirementBump` (`HeldKeyQueue.cpp:75`) returns `false` without bumping `_probeGen`.
- **Chord / click / overflow `take()` paths unchanged:** `takeRawForChord` (`HeldKeyQueue.cpp:52-57`) and `takeRawForClick` (`HeldKeyQueue.cpp:59-63`) both call `take(HeldRoute::Raw, now)` without bumping `_probeGen`, allowing an in-flight probe answer to still update `_passwordStateWord`.
- **Pinned by tests:** `Residual1TimeoutFlushTests` checks 1 (`f.route != HeldRoute::Engine`), 5 (`f.route != HeldRoute::Engine`), 6 (`tooLate.route == HeldRoute::Raw && tooLate.route != HeldRoute::Engine`), and 7 (password while armed raw-flushes without bump; unarmed `NormalUnconfirmed` raw-flushes).
- **Flagged paths:** None.

## 4. Test Quality & Independent Suite Runs

- **Normal suite (`cmake -S Sources/EasyKey/tests -B build/tests -G "Visual Studio 17 2022" -A x64`, `cmake --build build/tests --config Release`, `ctest --test-dir build/tests -C Release -V`) — 13/13 passed:**
  - `EngineTests`: 3584/3584
  - `EngineStateTests`: 94/94
  - `PacketDeliveryTests`: 15/15
  - `OwnWindowInputTests`: 2/2
  - `PasswordFocusTests`: 29/29
  - `MixedContextTests`: 7/7
  - `PendingRaceTests`: 32/32
  - `HeldKeyQueueTests`: 36/36
  - `HeldKeyAdmitTests`: 25/25
  - `Residual1TimeoutFlushTests`: 50/50
  - `UpdateSignatureTests`: 18/18
  - `UpdateCleanupTests`: 9/9
  - `HttpBodyTests`: 19 checks, 0 failures
- **ASan/UBSan suite (`build/tests-sanitize`, Ninja, `clang++` 23.1.7, `-DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS="-fsanitize=address,undefined -fno-sanitize-recover=all"`, `ctest --test-dir build/tests-sanitize -V` with `C:\Program Files\LLVM\lib\clang\23\lib\windows` on `PATH`) — 13/13 passed:**
  - Identical enumerated counts across all 13 suites, including `Residual1TimeoutFlushTests` 50/50, `HeldKeyQueueTests` 36/36, and `PendingRaceTests` 32/32.
- **Test contract & characterization (`3a8f776`):**
  - The 50 checks in `Residual1TimeoutFlushTests.cpp` lock: timeout with held keys (gen 75, no bump, armed, stays queued, not engine), empty queue (gen 38, bump, default-arg callers, stale-drop check), answer before timeout (gen 101, engine), answer 94 ms after timeout (gen 124, engine, gen unchanged), still-pending cap at `kMaxHoldMs`, r14 numbers (hold age 266 ms exempt from generic cap, answer engine-flushes both edges), never-answers retirement (one-shot bump at timeout+250, raw flush, stale post-retirement answer), password while armed (raw, no bump), unarmed `NormalUnconfirmed` (raw), `NotPasswordAnswered` at bound (engine, no bump), and `kAnswerRetirementMs + kInFlightTimeoutMs == 310`.
  - Characterization commit `3a8f776` genuinely locked the pre-fix behavior (timeout with held keys bumped `gen` and raw-flushed on the same tick; late answer at +94 ms saw an empty queue and stale generation) before `12d1b9e` retargeted the test to the fix contract.

## 5. Rig Evidence Integrity

Re-scanned all 6 rig/race/keylog files on disk; line counts and SHA-256 hashes match `FIX-REPORT-R1.md`:

| File | Lines | SHA-256 | Verified Result |
|---|---:|---|---|
| `omnibox-live/diag-r1fix-diag-p2b.log` | 218 | `15c19a1ccd8c7c094cf27b22c965e370d81b6b1db8c84bba49ff1a414a73ae6e` | `STOP passes=32 at r=32`, `DIAG-WWW DONE tag=r1fix-diag-p2b attempts=32 pass=32 lost=0 other=0` |
| `viktor-diag/logs/diag-r1fix-diag-p2b-race.txt` | 140 | `87749da142328dfe09892b844325b81a56c08e4d8e9cf2f8a59eaa37592e348b` | `TIMEOUT` 5, `route=engine` 24, `route=raw` 0, `RETIRE` 0, `WAIT` 0 |
| `viktor-diag/logs/diag-r1fix-diag-p2b-keylog.txt` | 435 | `f93ee7d66c7e5fddb9282989f2a6def90249f38d36767340884a7259d57a79c3` | Present, hash verified |
| `omnibox-live/diag-r1fix-diag-clean.log` | 203 | `04c712318c12bfcd1e6290a61e90e1393e0255deefeba5cdcf7a338d6f052bcf` | `STOP passes=32 at r=32`, `DIAG-WWW DONE tag=r1fix-diag-clean attempts=32 pass=32 lost=0 other=0` |
| `viktor-diag/logs/diag-r1fix-diag-clean-race.txt` | 80 | `dbf05a84092d1b64d6ea8757bbef05079a0936a11c2375e8214238b94f627e94` | `TIMEOUT` 5, `route=engine` 7, `route=raw` 0, `RETIRE` 0, `WAIT` 0 |
| `viktor-diag/logs/diag-r1fix-diag-clean-keylog.txt` | 470 | `f67923cfe1148b6f7020c1efb64e98c99ed539963fbfee1aec8db55b8a7d06f4` | Present, hash verified |

In `diag-r1fix-diag-p2b-race.txt` (gen 64, held-across-timeout):
- `TIMEOUT t=264715765 due=264715763 word0=00000002 dgen=64 gen0=64 gen=64 state=NORMAL`
- `ANSWER t=264715828 ansGen=64 curGen=64 drop=0 pass=0 word=00000000 state=NORMAL`
- `FLUSH t=264715828 route=engine n=2 res=NotPasswordAnswered word=00000000 state=NORMAL gen=64 vk=57d,57u`

Diagnostic instrumentation (`1810794` on `viktor/residual1-fix-diag`) is confirmed **absent** from the PR #101 diff (`git diff ef3f20c..HEAD`).
