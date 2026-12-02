# Residual 1 fix

Date: 2026-12-02 (Saigon).

- Worktree: `C:\projects\easykey-aaa\viktor-r1fix`
- Branch: `viktor/residual1-fix`
- Base: `ef3f20c` (master)
- Product commits: `3a8f776` characterization, `12d1b9e` the fix
- Verdict: `R1-VERDICT.md` on `viktor/residual1-diag` at `14d0355`
- The race-log instrumentation is local commit `1810794` on `viktor/residual1-fix-diag`. That branch is not in this PR.

## Mechanism

Cited from `R1-VERDICT.md`. Profile2 stop2, 25 trials, 22 `www.`, 3 `ww.` (r14, r24, r25). On each loss the W was held while `PENDING`. The 60 ms pending timeout (`kPasswordPendingTimeoutMs`) cleared `PENDING` and bumped the probe generation on that tick. `HeldKeyQueue::poll` then took `Raw` for `NormalUnconfirmed` because `heldWhilePending_` was set (`HeldKeyQueue.cpp` 80–84 on that branch). The raw replay left the engine cell empty (`cell0=00000000 idx=0`). The not-password answer arrived 63 ms, 94 ms, and 78 ms later and was `drop=1`.

r14 held both edges. Timeout `t=261014812` bumped generation 75 to 76 and flushed `route=raw n=2 vk=57d,57u` on the same tick. The answer for generation 75 was at `t=261014875`. Hold start was `t=261014609`, so the hold age at the answer was 266 ms, past `kMaxHoldMs` (250).

r24 and r25 flushed the key-down only. The physical W up was keyup-fallthrough, not part of the flush.

Empty-queue timeouts (generation 38 to 39, generation 98 to 99) bumped and flushed nothing. Those trials passed. The loss requires the W to be in the queue at the timeout tick.

A pass in the same log applied the answer first (`drop=0` while still `PENDING`) and flushed `route=engine` with `res=NotPasswordAnswered`.

The stale-drop comparison is `resultGen !=` the current probe generation. It stays.

## Design

When the pending timeout clears `PENDING` and printable keys are still held for that probe (the queue is non-empty and `heldWhilePending` is set), the state word becomes `NORMAL` and the probe generation is left as it is. `answerStillInFlight` is set. The hook arms the queue from that tick. The keys stay queued. The existing `NotPasswordAnswered` arm engine-flushes them once `publishNotPasswordGeneration` records the answer for the generation they were held under. The generation bump waits for that decision.

An empty queue still bumps, which is the generation 38 and generation 98 path. Callers that omit the new flag stay on that bump path.

A password answer still raw-flushes. An unconfirmed resolution never engine-flushes. Chord, click, and overflow still raw-flush through `take()`, and that path does not bump: the answer can still update the password state. The fast path that returns to the typing field still bumps and publishes the new generation as not-password, so keys held across that return engine-flush without an armed answer wait. A probe that is still pending (the worker has not armed a deadline) still raw-flushes at 250 ms from the first hold.

## Backstop and latency

Leaving the keys queued is not enough on its own. r14's hold age at the answer was 266 ms. The generic cap, measured from the first hold, would raw-flush those keys before a late answer and reproduce the loss through the backstop.

Keys whose answer is in flight are exempt from that first-hold cap. Retirement is measured from the timeout instant that left the generation unbumped, for `kAnswerRetirementMs` = `kMaxHoldMs` = 250 ms. At that bound, if the resolution is still `NormalUnconfirmed`, the hook bumps the probe generation once, so a later answer is stale, and the keys raw-flush. A probe that never answers still raw-flushes by that bound.

Worst-case added latency past the 60 ms timeout is 310 ms: 250 ms of retirement, plus at most `kInFlightTimeoutMs` (60 ms) of replay ordering when a replay is still in flight at the flush.

## Tests

`Residual1TimeoutFlushTests` was added first, against the pre-fix behavior, in `3a8f776`, and was green before the product change. `12d1b9e` retargeted it to the contract above. It is registered in `Sources/EasyKey/tests/CMakeLists.txt` and in the vcxproj, excluded from the product build, with the filters entry under app-core.

The 50 checks cover: timeout with both W edges held (generation 75: no bump, armed, still queued, route is not engine); empty queue (generation 38: bump, and `passwordResolution` of the old generation against the bumped one is `NormalUnconfirmed`); answer before the timeout (generation 101: engine); answer 94 ms after the timeout (generation 124: engine, generation unchanged); the still-pending cap at `kMaxHoldMs`; the r14 numbers (the generic cap falls before the answer, the key stays queued there, the answer engine-flushes both edges); a queue that never answers (one bump at timeout+250, route raw, a second poll does not bump again); password while armed (raw); unarmed `NormalUnconfirmed` (raw, the dropped-probe path). `kAnswerRetirementMs + kInFlightTimeoutMs` is asserted equal to 310.

Neighbor suites on the same builds: `HeldKeyQueueTests` 36/36, `PendingRaceTests` 32/32. `passwordAfterPendingTimeout` without the new flag still bumps. `poll(NormalUnconfirmed)` without `armAnswerInFlight` still raw-flushes.

Normal suite, MSVC VS 2022, Release, `ctest --test-dir build/tests -C Release`, 2 Dec 2026 17:00–17:01. CMake 4.4.4 rejects `--no-fail-fast` as an unknown argument. `--stop-on-failure` was not passed, and the default runs every test. 13/13 passed: EngineTests 3584/3584, EngineStateTests 94/94, PacketDeliveryTests 15/15, OwnWindowInputTests 2/2, PasswordFocusTests 29/29, MixedContextTests 7/7, PendingRaceTests 32/32, HeldKeyQueueTests 36/36, HeldKeyAdmitTests 25/25, Residual1TimeoutFlushTests 50/50, UpdateSignatureTests 18/18, UpdateCleanupTests 9/9, HttpBodyTests 19 checks 0 failures.

ASan/UBSan, same 13 tests, `build/tests-sanitize`, Ninja, `clang++` (`C:/Program Files/LLVM/bin/clang++.exe`), `-fsanitize=address,undefined -fno-sanitize-recover=all`, 2 Dec 2026 17:05. 13/13 passed, including Residual1TimeoutFlushTests 50/50. The three updater targets compile `/utf-8` only under MSVC, so the clang driver accepts the suite. The ASan runtime DLL is `C:\Program Files\LLVM\lib\clang\23\lib\windows\clang_rt.asan_dynamic-x86_64.dll`; that directory has to be on `PATH` or the tests exit `0xc0000135`.

## Rig

Harness: `omnibox-live/step-diag-www.ps1`. Ctrl+T, then `www.` with a 40 ms hold and 120 ms between keys. Marker `0x4F4B5247`. `TestOnlyRigAdmitInjected` was 1 for each run and absent after it. `vDebugKeyLog` was restored to 1. The runs were scheduled tasks as `garen`, interactive session 2. Banner: `DIAG start switch=1 debug=1 trace=residual1-fix-deferred-bump`.

| shape | trials | pass | lost | other |
|---|---|---|---|---|
| profile2, tag `r1fix-diag-p2b` | 32 | 32 | 0 | 0 |
| clean, tag `r1fix-diag-clean` | 32 | 32 | 0 | 0 |

Both rig logs end `STOP passes=32 at r=32`, then `DIAG-WWW DONE ... attempts=32 pass=32 lost=0 other=0`. Every trial's key1 read was `ư` with Chrome focused, and the final omnibox was `www.`.

Profile2 race log, generation 64, the held-across-timeout case. The timeout left the generation unbumped. The answer for that generation arrived 63 ms later, `drop=0`, and both W edges engine-flushed:

```
TIMEOUT t=264715765 due=264715763 word0=00000002 dgen=64 gen0=64 gen=64 state=NORMAL
ANSWER t=264715828 ansGen=64 curGen=64 drop=0 pass=0 word=00000000 state=NORMAL
FLUSH t=264715828 route=engine n=2 res=NotPasswordAnswered word=00000000 state=NORMAL gen=64 vk=57d,57u
```

That is the r14 interval (63 ms) with the answer applied and the route engine. The other four profile2 timeouts bumped (empty queue) and were not followed by a flush; the answers after them are `drop=1`. The stale comparison is the same inequality.

Counts in the profile2 race log: `TIMEOUT` 5, `route=engine` 24, `route=raw` 0, `RETIRE` 0, `WAIT` 0. Clean: `TIMEOUT` 5, `route=engine` 7, `route=raw` 0, `RETIRE` 0, `WAIT` 0. No clean-profile timeout left the generation unbumped. The passes there are the answer-before-timeout engine flushes and keys that reached the engine after an empty-queue timeout.

No trial reached the retirement bound. The late answer above was 63 ms after the timeout, inside the 250 ms window, so the race log has no `RETIRE` line. The bound itself is the unit test on the r14 numbers: at the old first-hold cap the key stays queued, and a queue that never answers bumps once at timeout+250 and raw-flushes.

Two earlier samples are not the acceptance. `r1fix-p2-stop2` ran the fix binary without the race log and scored 30 pass, 1 lost (`ww.`, Chrome focused), 1 other (focus left Chrome). `r1fix-diag-stop2` on the instrumented build scored 31 pass, 1 lost: key1 was `ư`, then `fgIsChrome` went false, and that race log also had `route=raw` 0. The acceptance samples are the two 32/32 runs above.

## Logs

On disk. Not committed. Race and key logs are the script's copies under `C:\projects\easykey-aaa\viktor-diag\logs`. Rig logs are the harness files, which include the `DIAG-WWW DONE` line; the script's copy of those was taken one step earlier and ends at `STOP passes=32`.

| path | lines | sha256 |
|---|---|---|
| `viktor-diag/logs/diag-r1fix-diag-p2b-race.txt` | 140 | `87749da142328dfe09892b844325b81a56c08e4d8e9cf2f8a59eaa37592e348b` |
| `omnibox-live/diag-r1fix-diag-p2b.log` | 218 | `15c19a1ccd8c7c094cf27b22c965e370d81b6b1db8c84bba49ff1a414a73ae6e` |
| `viktor-diag/logs/diag-r1fix-diag-p2b-keylog.txt` | 435 | `f93ee7d66c7e5fddb9282989f2a6def90249f38d36767340884a7259d57a79c3` |
| `viktor-diag/logs/diag-r1fix-diag-clean-race.txt` | 80 | `dbf05a84092d1b64d6ea8757bbef05079a0936a11c2375e8214238b94f627e94` |
| `omnibox-live/diag-r1fix-diag-clean.log` | 203 | `04c712318c12bfcd1e6290a61e90e1393e0255deefeba5cdcf7a338d6f052bcf` |
| `viktor-diag/logs/diag-r1fix-diag-clean-keylog.txt` | 470 | `f67923cfe1148b6f7020c1efb64e98c99ed539963fbfee1aec8db55b8a7d06f4` |
