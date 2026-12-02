# Residual 1 verdict

Date: 2026-12-02 (Saigon).

- Worktree: `C:\projects\easykey-aaa\viktor-r1`
- Branch: `viktor/residual1-diag`
- Base: `d8f1abb` (stale-vk fix, PR #100)
- Diag-only commits, already on the branch: `0f162a2`, `615c290`
- This file is the phase-1 verdict. No product-code change is in it.
- Binary: `Sources/EasyKey/win32/EasyKey/x64/Release/EasyKey.exe`
- SHA256: `93F65655576484CA48B6AC1B6EE8F73080F9BFFEA0107FBAD2358D1AA1B3080C`
- Banner on both race logs: `DIAG start switch=1 debug=1 trace=residual1-timeout-raw`

## Trial shape

Profile2, the stop2 shape from the reproduction anchor (`omnibox-live/step-diag-www.ps1`): Ctrl+T, then `www.` with a 40 ms hold and 120 ms between keys, UIA read after every key, marker `0x4F4B5247`. `TestOnlyRigAdmitInjected` was 1 for the run and was absent after it. `vDebugKeyLog` was 1 before the run and 1 after the restore. Foreground was Chrome on every trial (`fgIsChrome=True`).

Stop rule for this package: 3 lost-W trials, or 64 clean trials. The sample stopped at 3 losses.

| shape | trials | `www.` | lost `ww.` | other |
|---|---|---|---|---|
| profile2 stop2 | 25 | 22 | 3 | 0 |

Lost trials are r=14, r=24, r=25. Each omnibox read is `w`, `wư`, `ww`, `ww.` (`logs/diag-r1-stop2-rig.log` lines 104–108, 164–168, 170–174). A pass reads `ư`, `w`, `ww`, `www.` (line 110–114 is the pass that follows r=14).

Race-log counts in the same 25-trial file: `TIMEOUT` 5, `FLUSH route=engine` 22, `FLUSH route=raw` 3, raw-replay lines 4. The 22 engine flushes are the 22 passes. The 3 raw flushes are the 3 losses. Two of the five timeouts fire on a Ctrl key-up with an empty hold queue and no flush; those trials still pass.

## First live trial (M1)

A one-trial process ran first, on the same binary, and passed `www.` with Chrome focused. Its race log is `logs/diag-r1-m1-race.txt` (51 lines, sha256 `450DD4F68AE619CFF9B980316686049AB64D99EC26D5275AE4CBFE504B93DB0B`). The rig log is `logs/diag-r1-m1-rig.log` (30 lines, sha256 `F7FD04A4EB738DB2EF1C7DD292E3A90F9333F275591853F27D6DC4D3640D4BCB`). The harness then aborted that process: copying the race log while EasyKey still had it open threw a sharing violation. The 25-trial sample above is a second process. Classification uses that sample.

## Captured races

Line numbers are `logs/diag-r1-stop2-race.txt`. `57` is W. `extra=4F4B5247` is the rig marker. `extra=4F4B5257` is the raw-replay tag. `extra=4F4B5245` is the engine-replay tag.

### r=14, generation 75, both edges held

The W down and the W up are admitted while PENDING, generation 75:

```
653: RACE t=261014609 ... entryVk=57 ... extra=4F4B5247 word=00000002 state=PENDING gen=75 admit=Hold path=held q=1
654: RACE t=261014671 ... entryVk=57 up=1 ... extra=4F4B5247 word=00000002 state=PENDING gen=75 admit=Hold path=held q=2
```

The timeout fires 2 ms after its deadline, clears PENDING, and bumps the generation 75 to 76. The raw flush is the same tick, before any answer for generation 75:

```
656: TIMEOUT t=261014812 due=261014810 word0=00000002 dgen=75 gen0=75 gen=76 state=NORMAL
657: FLUSH t=261014812 route=raw n=2 res=NormalUnconfirmed word=00000000 state=NORMAL gen=76 vk=57d,57u
658: RACE t=261014812 ... entryVk=57 ... extra=4F4B5257 ... path=replay why=replay-raw replay=1 ... cell=1 cell0=00000000 idx=0
659: RACE t=261014812 ... entryVk=57 up=1 ... extra=4F4B5257 ... path=replay why=replay-raw replay=1 ... cell=1 cell0=00000000 idx=0
660: ANSWER t=261014875 ansGen=75 curGen=76 drop=1 pass=0 word=00000000 state=NORMAL
```

The not-password answer for the held generation arrives 63 ms after the flush and is dropped. The raw replay leaves the engine cell empty (`cell0=00000000 idx=0`).

### r=24, generation 124, key-down only

The W down is held at t=261049406, generation 124, queue length 1 (line 1129). The timeout and the raw flush are the next lines, same tick. The answer for generation 124 is 94 ms later:

```
1130: TIMEOUT t=261049468 due=261049466 word0=00000002 dgen=124 gen0=124 gen=125 state=NORMAL
1131: FLUSH t=261049468 route=raw n=1 res=NormalUnconfirmed word=00000000 state=NORMAL gen=125 vk=57d
1132: RACE t=261049468 ... entryVk=57 ... extra=4F4B5257 ... path=replay why=replay-raw replay=1 ... cell=1 cell0=00000000 idx=0
1134: ANSWER t=261049562 ansGen=124 curGen=125 drop=1 pass=0 word=00000000 state=NORMAL
```

The physical W up is the line between the replay and that answer (line 1133). It is the rig key (`extra=4F4B5247`), `why=keyup-fallthrough`, and it is not in the flush (`n=1`, `vk=57d` only). The cell after the raw replay is empty.

### r=25, generation 129, key-down only

Same order. Hold at t=261052703, generation 129 (line 1162). Timeout and raw flush on the next tick. The answer for generation 129 is 78 ms later:

```
1163: TIMEOUT t=261052781 due=261052763 word0=00000002 dgen=129 gen0=129 gen=130 state=NORMAL
1164: FLUSH t=261052781 route=raw n=1 res=NormalUnconfirmed word=00000000 state=NORMAL gen=130 vk=57d
1166: RACE t=261052781 ... entryVk=57 ... extra=4F4B5257 ... path=replay why=replay-raw replay=1 ... cell=1 cell0=00000000 idx=0
1167: ANSWER t=261052859 ansGen=129 curGen=130 drop=1 pass=0 word=00000000 state=NORMAL
```

Line 1165 is the physical W up, again `why=keyup-fallthrough` and not part of the flush.

## What a pass does in the same log

A held W that is still queued when the not-password answer lands goes through the engine, and the cell is filled. One instance, generation 101:

```
935: ANSWER t=261035609 ansGen=101 curGen=101 drop=0 pass=0 word=00000002 state=PENDING
936: FLUSH t=261035609 route=engine n=2 res=NotPasswordAnswered word=00000000 state=NORMAL gen=101 vk=57d,57u
939: RACE t=261035609 ... entryVk=57 ... extra=4F4B5245 ... path=engine why=will-process replay=1 ... cell=1 cell0=01040055 idx=1
```

The answer is applied first (`drop=0`). The flush route is `engine`. The replay is `will-process` and the cell is `01040055` at index 1. That is the pass shape. The loss shape has the timeout and the raw flush first, and `drop=1` after.

## Timeouts that do not drop a W

Five `TIMEOUT` lines. Three are the losses above. The other two fire on Ctrl key-up with nothing held, and the next W is engine-flushed:

```
301: TIMEOUT t=260990343 due=260990310 word0=00000002 dgen=38 gen0=38 gen=39 state=NORMAL
302: RACE t=260990343 ... entryVk=A2 up=1 ... why=flag-key ... q=0
924: TIMEOUT t=261034687 due=261034669 word0=00000002 dgen=98 gen0=98 gen=99 state=NORMAL
925: RACE t=261034687 ... entryVk=A2 up=1 ... why=flag-key ... q=0
```

No `FLUSH` follows either line. A timeout with an empty queue does not lose the W. The loss requires the W to be sitting in the hold queue at the timeout tick.

## Mechanism

On all three losses the order is the same.

1. The W is admitted `Hold` while state is `PENDING` and the probe generation is the one just armed (75, 124, 129).
2. The pending timeout fires 2 ms, 2 ms, and 18 ms after the deadline on the three losses. That call clears PENDING to NORMAL and bumps the generation. The consumed resolution on the flush is `NormalUnconfirmed`.
3. On that same tick the held W is flushed `route=raw`. The raw replay does not enter the engine: `cell0=00000000 idx=0`. The omnibox therefore shows a literal `w` for key 1, then `wư` when the next W starts a new engine word.
4. The not-password answer for the generation the W was held under arrives 63 ms, 94 ms, and 78 ms later, and the line is `drop=1` because the timeout already bumped the generation.

The drop sits in that flush. `HeldKeyQueue::poll` takes `HeldRoute::Raw` for `NormalUnconfirmed` when `heldWhilePending_` is set (`HeldKeyQueue.cpp` 80–84). The timeout is what produces `NormalUnconfirmed`: `passwordAfterPendingTimeout` sets NORMAL and `bumpGeneration` (`PasswordState.cpp` 41–48), and `passwordResolution` returns `NotPasswordAnswered` only when the resolved generation equals the current probe generation (`PasswordState.cpp` 90–97). The bump happens before the answer, so the resolution is the unconfirmed one, and the keys that were held for the probe go raw.

The stale-answer line is the record of the answer that would have selected the engine route. It arrives after the raw flush and is discarded. It does not choose the route. The two empty-queue timeouts show that the generation bump alone, with nothing held, does not drop a W.

`fflush` runs on every diag line while `vDebugKeyLog` is on, and that can move a race. This sample still reproduced the loss three times in 25 stop2 trials, in the same `ww.` shape as the earlier 2-in-20 anchor. The race is not un-reproduced under the logging build.

## Smallest fix shape

Not implemented. Phase 1 stops at this verdict.

The change is the timeout-to-flush decision for printable keys that are still held. When the pending timeout clears PENDING, those keys should stay queued until the probe answer for the generation they were held under is applied, and the existing `NotPasswordAnswered` arm should engine-flush them. The generation bump has to wait until that decision; a bump before the answer is what makes the answer `drop=1` and skips the engine arm. `kMaxHoldMs` (250 ms) remains the backstop that raw-flushes a probe that never answers. The 60 ms pending timeout (`kPasswordPendingTimeoutMs`) is what fires while the answer is still 63–94 ms out on these three trials. The stale-drop comparison itself stays: it correctly ignores an answer for a generation that has already been retired.

## Logs

On disk under `logs/`. Not committed.

| path | lines | sha256 |
|---|---|---|
| `logs/diag-r1-stop2-race.txt` | 1190 | `b27a80508e10788cfaf0f344f782e37f525a2773992f379e59a9f61ce5943f35` |
| `logs/diag-r1-stop2-rig.log` | 178 | `a2fc6e5955a9d21ee914d91106274c622e653dc8a0e058b8a58268ca7cffc3f0` |
| `logs/diag-r1-stop2-keylog.txt` | 328 | `e95597769eb042565261c157aad2495f3e4f4a39a7b8704beb74e2a9a672f8a3` |
| `logs/diag-r1-m1-race.txt` | 51 | `450dd4f68ae619cff9b980316686049ab64d99ec26d5275ae4cbfe504b93db0b` |
| `logs/diag-r1-m1-rig.log` | 30 | `f7fd04a4eb738db2ef1c7dd292e3a90f9333f275591853f27d6dc4d3640d4bcb` |
