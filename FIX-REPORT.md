# Stale vk read fix

Date: 2026-12-02 (Saigon).

- Worktree: `C:\projects\easykey-aaa\viktor-fix`
- Fix branch: `viktor/stale-vk-fix`
- Base: `ef3f20c` (EasyKey 1.1.12)
- Specification: `OMNIBOX-DIAG-VERDICT.md` on `viktor/omnibox-residual-diag` @ `7aadf60` (Residual 2)
- Fix commit: `451e4f7353f64d1e2dabe60155b2b07dde8e8778`
- Widening commit: `68253b33946a93410b14a279992621d87195dbb9`
- Diag-only commit: `1ea0f38908582386e6359db9051e781070f332a5` on `viktor/stale-vk-fix-diag`
- Widening diag commit: `5949b9730b94fb136b7dabf2693516f7be4a4c09` on `viktor/stale-vk-widen-diag`
- Neither diag commit is in this PR.
- Traced binary for the first fix: `Sources/EasyKey/win32/EasyKey/x64/Release/EasyKey.exe`
- SHA256: `7994e6220ffc89104f2d31f9c53f7b6df4abe25a9479762e32f60f09ca3b9fa6`
- Widening traced binary: `C:\projects\easykey-aaa\viktor-widen-diag\Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`
- SHA256: `33b0fff83441256d134e173b8558c92431d073d86b3d407e1c7e482d8e8bf03e`
- Build: Release|x64, MSBuild, 0 warnings, 0 errors, for both binaries

## Per-site change

A nested keyup stores its own lParam in the global `keyboardData` and does not restore it. The four sites, and the same two reads in `updateModifierMaskOnly`, now consume the vk copied at hook entry. That copy is the one `_keycode` already stores. The consumption is `consumeEntryVk` in `app-core/EntryVkRead.h`. The Win32 layer passes `entryVkCode` in and does not re-read `keyboardData->vkCode` at these sites.

| site | before | after |
|---|---|---|
| `SetModifierMask` on keydown / syskeydown | `keyboardData->vkCode` | `sites.setModifierMask` |
| keydown Escape comparison | `keyboardData->vkCode == VK_ESCAPE` | `sites.keyDownEscape` |
| `UnsetModifierMask` on keyup / syskeyup | `keyboardData->vkCode` | `sites.unsetModifierMask` |
| keyup Escape comparison | `keyboardData->vkCode == VK_ESCAPE` | `sites.keyUpEscape` |
| `updateModifierMaskOnly` | the same two reads of `keyboardData->vkCode` | the same function, with `entryVkCode` passed in |

`EntryVkReadTests` locks the contract: a live slot overwritten to `0xE6F6A73` (the value the verdict recorded) does not change what the four sites consume when the entry vk is `0x57`. An entry Escape stays Escape if the live slot becomes W, and a live Escape does not make a W entry into Escape. A Left Shift entry stays Left Shift.

No other behavior change. No version bump.

## Tests

Normal build: MSVC, `cmake -S Sources/EasyKey/tests -B build/tests`, Release. `ctest` 13/13.

| suite | result |
|---|---|
| EngineTests | 3584/3584 |
| EngineStateTests | 94/94 |
| PacketDeliveryTests | 15/15 |
| OwnWindowInputTests | 2/2 |
| PasswordFocusTests | 29/29 |
| MixedContextTests | 7/7 |
| PendingRaceTests | 32/32 |
| HeldKeyQueueTests | 36/36 |
| HeldKeyAdmitTests | 25/25 |
| EntryVkReadTests | 26/26 |
| UpdateSignatureTests | 18/18 |
| UpdateCleanupTests | 9/9 |
| HttpBodyTests | 19/19 |

ASan+UBSan: clang 23.1.6 (llvm-mingw), `-fsanitize=address,undefined -fno-sanitize-recover=all`. The 10 portable suites passed with the same counts, including EntryVkReadTests 26/26. UpdateCleanupTests 9/9 and HttpBodyTests 19/19 also passed. UpdateSignatureTests did not link: mingw pulls `crtexewin` and wants `WinMain`. That target is outside this fix, passed 18/18 in the MSVC suite, and the ubuntu `engine-tests-sanitize` job does not build it.

## Rig

Harness: `C:\projects\easykey-aaa\omnibox-live\step-diag-www.ps1`, one scheduled task at a time, `/RU Garen /IT /RL HIGHEST`. Marker `0x4F4B5247`. `TestOnlyRigAdmitInjected` was set to 1 for each run and was absent after each run. `vDebugKeyLog` was 1 after the clean run's restore. The trace writes only while that flag is on.

Acceptance samples are 32 trials each (`-max 32 -stop 99`).

| profile | tag | trials | `www.` | lost | other | engine-replay W lines | reads ≠ entry vk | engine flushes | raw flushes | TIMEOUT |
|---|---|---|---|---|---|---|---|---|---|---|
| profile2 | `fix-p2-32` | 32 | 32 | 0 | 0 | 60 | 0 | 32 | 0 | 0 |
| clean | `fix-clean-32` | 32 | 32 | 0 | 0 | 10 | 0 | 10 | 0 | 3 |

On every engine-replay W line (`entryVk=57`, `extra=4F4B5245`, `replay=1`) the mask, Escape, unset, and keyup Escape fields are `57`.

Profile2, first engine replay of W (`logs/diag-p2-race.txt`). The mask and Escape reads are the entry vk:

```
RACE t=240063875 ... entryVk=57 ... extra=4F4B5245 ... path=engine why=will-process ... replay=1 ... mask=1:57/00000080C6D5F8F8 esc=1:57/00000080C6D5F8F8 ... cell=1 cell0=01040055 idx=1
```

Clean, three keydowns where the mask pointer is not the entry lParam. The consumed vk is still `57`, not `0xE6F6A73`. One of them (`logs/diag-clean-race.txt`):

```
RACE t=240250593 ... entryVk=57 entryKb=00000032DBF6F6C8 ... extra=4F4B5245 ... path=engine why=will-process ... replay=1 ... mask=1:57/00000032DBF6F218 esc=1:57/00000032DBF6F218 ... cell=1 cell0=01040055 idx=1
```

The other two keydowns in that log with a different mask pointer are the same pair of addresses and the same vk. The three clean TIMEOUT lines are not followed by a raw flush.

An earlier profile2 sample used the script's default `-stop 2` and stopped at 20 trials: 18 `www.`, 2 `ww.`. Both losses are `TIMEOUT` then `FLUSH route=raw res=NormalUnconfirmed vk=57d,57u`. That is residual 1 from the verdict, which this package does not change. It was reported separately and is not the acceptance sample. Those logs are `logs/diag-p2-stop2-*`.

## Logs

Kept on disk under `logs/`. Not committed.

| path | lines | sha256 |
|---|---|---|
| `logs/diag-p2-race.txt` | 1441 | `4de70624153ac075de1a3dcc6b1398f2624d5101aa302fdcd205feaeaf3f4798` |
| `logs/diag-p2-rig.log` | 214 | `63ff893a2504dbdb4736593ecdc8e05e69ae1f9be5dcf9d9e70f10b7db0307b3` |
| `logs/diag-p2-keylog.txt` | 407 | `52ee651864fcd271a656b4fc1fb772db7497dcefd69d09c4f7d8298778622ea6` |
| `logs/diag-clean-race.txt` | 1368 | `00ab1eaad656b27b59326fa66eb6c74ac58bc18940f0faeea476d908d0167ba2` |
| `logs/diag-clean-rig.log` | 200 | `da6b5cc2cf42405eb374c04c4e908396e59d26eb1aef44713885c68863a709bc` |
| `logs/diag-clean-keylog.txt` | 462 | `32cf3b110bb44d3be911396d64de843dee6d4f77871aee0dc7afbb015635f89d` |
| `logs/diag-p2-stop2-race.txt` | 871 | `d3691d1d226cd53c0fbc1517bc77329dfe984b4a2e89c364f1f346970fd01d74` |
| `logs/diag-p2-stop2-rig.log` | 140 | `03a76e8d918bf983ed17b7da53667c6abc56eb6078fa6600dcb42e873735406e` |
| `logs/diag-p2-stop2-keylog.txt` | 259 | `1570cae9c8b46c5304182aaaf29cd7953a457aae3091cf6e5241dbb5aed026f5` |

## Widening

Darius flagged six post-flush reads in the same class as the four sites above: the held vk, scan, and flags, the printable-content check, and the two game keycode stores. `flushHeld` at the hook's poll re-enters the hook through `SendInput` and does not restore `keyboardData`. The reads at 2504 and 2506 stay on the live slot. They run before that flush.

The hook now copies `scanCode` and `flags` once, beside `entryVkCode`. `consumePostFlushEntry` in `app-core/EntryVkRead.h` maps those copies to the six sites. The Win32 layer passes the copies in and does not re-read `keyboardData` there.

| site | before | after |
|---|---|---|
| held vk | `keyboardData->vkCode` | `postFlush.heldVk` |
| held scan | `keyboardData->scanCode` | `postFlush.heldScan` |
| held flags | `keyboardData->flags` | `postFlush.heldFlags` |
| printable-content check | `keyboardData->vkCode` | `postFlush.printableVk` |
| game-combat `_keycode` | `keyboardData->vkCode` | `postFlush.combatKeycode` |
| game-chat `_keycode` | `keyboardData->vkCode` | `postFlush.chatKeycode` |

`EntryVkReadTests` is 59/59. The original 26 checks are unchanged. The new checks overwrite a live slot to `0xE6F6A73` / scan `0xE6` / flags `0x11` after the entry copy is taken, and each of the six sites still consumes the entry copy. A vk-only overwrite does not move scan or flags. A scan/flags overwrite does not move the vk sites. A Left Shift entry stays Left Shift when the live slot becomes W.

No other behavior change. No version bump.

### Tests

Normal build: MSVC, `cmake -S Sources/EasyKey/tests -B build/tests`, Release. `ctest` enumerated every target. ctest 4.4.4 has no `--no-fail-fast` switch; the run did not pass `--stop-on-failure`. 13/13.

| suite | result |
|---|---|
| EngineTests | 3584/3584 |
| EngineStateTests | 94/94 |
| PacketDeliveryTests | 15/15 |
| OwnWindowInputTests | 2/2 |
| PasswordFocusTests | 29/29 |
| MixedContextTests | 7/7 |
| PendingRaceTests | 32/32 |
| HeldKeyQueueTests | 36/36 |
| HeldKeyAdmitTests | 25/25 |
| EntryVkReadTests | 59/59 |
| UpdateSignatureTests | 18/18 |
| UpdateCleanupTests | 9/9 |
| HttpBodyTests | 19/19 |

ASan+UBSan: clang 23.1.6 (llvm-mingw), `-fsanitize=address,undefined -fno-sanitize-recover=all`, same enumeration. The 10 portable suites passed with the same counts, including EntryVkReadTests 59/59. UpdateCleanupTests 9/9 and HttpBodyTests 19/19 also passed. UpdateSignatureTests did not build: that target passes MSVC `/utf-8` and clang treats it as a filename. It passed 18/18 in the MSVC suite. The ubuntu `engine-tests-sanitize` job does not build it.

CI on the widening commit `68253b3` was green: run `46860398821` (engine-tests windows and ubuntu, engine-tests-sanitize, build, attest).

### Rig

The trace is `5949b97` on `viktor/stale-vk-widen-diag`, built Release|x64, 0 warnings, 0 errors. It records the original four sites and the six widened sites the same way: the site ran, the consumed copy, and the live pointer. It does not re-read the slot for the value. The omnibox rig does not enter game mode, so the combat and chat sites did not execute. Every site that did execute matched its entry copy.

Harness: `C:\projects\easykey-aaa\omnibox-live\step-diag-www.ps1`, one scheduled task at a time, `/RU Garen /IT /RL HIGHEST`. The residual-1 package was on the desk first. This rig started after that harness had exited. `qwinsta` showed Garen Active on console. Marker `0x4F4B5247`. `TestOnlyRigAdmitInjected` was set to 1 for each run and was absent after each run. `vDebugKeyLog` was 1 after each restore.

Acceptance samples are 32 trials (`-max 32 -stop 99`).

| profile | tag | trials | `www.` | lost | other | engine-replay W lines | reads ≠ entry | engine flushes | raw flushes | TIMEOUT |
|---|---|---|---|---|---|---|---|---|---|---|
| profile2 | `widen-p2b-32` | 32 | 32 | 0 | 0 | 61 | 0 | 32 | 0 | 0 |
| clean | `widen-clean-32` | 32 | 32 | 0 | 0 | 12 | 0 | 12 | 0 | 6 |

Profile2 site executions: mask 258, esc 258, unset 155, escUp 155, held vk/scan/flags 516, print 258, combat 0, chat 0. Clean: mask 256, esc 256, unset 200, escUp 200, held vk/scan/flags 512, print 256, combat 0, chat 0. Skewed reads across those executions: 0.

Clean, one engine replay of W where the mask pointer is not the entry lParam. The consumed vk is still `57` (`logs/diag-widen-clean-32-race.txt`):

```
RACE t=265576906 ... entryVk=57 entryKb=000000E35AB1F578 ... extra=4F4B5245 ... path=engine why=will-process ... replay=1 ... print=1:57/000000E35AB1F578 ... mask=1:57/000000E35AB1F088 esc=1:57/000000E35AB1F088 ... cell=1 cell0=01040055 idx=1
```

The printable site on that line still points at the entry lParam. The mask and Escape sites point at the nested slot and consume `57`.

The six clean TIMEOUT lines are not followed by a raw flush.

A stop2-shape sample (`-max 32 -stop 2`, tag `widen-p2-stop2`) stopped at 19 trials: 17 `www.`, 2 `ww.`. Both losses are `TIMEOUT` then `FLUSH route=raw res=NormalUnconfirmed`. One is `n=1 vk=57d` at t=265956843. The other is `n=2 vk=57d,57u` at t=266006093. A third TIMEOUT is followed by an engine flush. Skewed reads in that log: 0. That is residual 1, which this package does not change.

An earlier profile2 sample, tag `widen-p2-32`, ran while that profile was still warm from the residual-1 package: 27 `www.`, 3 `ww.`, 2 other (`about:blank` and `wwww.`). It is not the acceptance sample. Its three `ww.` lines are also raw flushes after a pending timeout, and its skewed-read count was 0.

### Widening logs

Kept on disk under `logs/`. Not committed.

| path | lines | sha256 |
|---|---|---|
| `logs/diag-widen-p2b-32-race.txt` | 1442 | `cd02ecc1cb66301ada54282a159018f730955636cbb511616042cafa8771fd8d` |
| `logs/diag-widen-p2b-32-rig.log` | 213 | `6fa7f5bba9bc09d2787cfb5ce10671fb7a9e8d53502f023274af42ac9b4fae5a` |
| `logs/diag-widen-p2b-32-keylog.txt` | 420 | `3616fc696a948249fce4c1a566ab27ccdfaa2eecaf5ec31e74b3295b6ef7602c` |
| `logs/diag-widen-clean-32-race.txt` | 1375 | `d3ba1958d7de1fe2feff1d9c0d53df2771ebcf7b3d7261fc3c2e2335b9e8f501` |
| `logs/diag-widen-clean-32-rig.log` | 200 | `819bfbd4dd075e3d1cdaf5c4937f6807a32dedea4e6487bf02eeda2a132ef389` |
| `logs/diag-widen-clean-32-keylog.txt` | 458 | `312a705e850f538faae2d49d7c7bdf150672d406e7bd939b7975f93cd22d0acd` |
| `logs/diag-widen-p2-stop2-race.txt` | 829 | `8f3f0648fee7e4e129056b250194bec095358eccccdced1e786eb73bf87b0f70` |
| `logs/diag-widen-p2-stop2-rig.log` | 137 | `5a78ea6f69157769010a456cdaf65e45db59348c80dcac352cf11b0364680e6a` |
| `logs/diag-widen-p2-stop2-keylog.txt` | 252 | `c73fe65b8e19d747ec085152132afcbd426b6e892a086250f69a642c4c1b919b` |

## Admissibility re-gate

Darius re-gated the widening at `ffa2849` and failed it. After `flushHeld` at the hook poll, line 2523 still passed live `keyboardData->flags` and `keyboardData->dwExtraInfo` into `heldKeyAdmissible`. A flush via `SendInput` re-enters the hook, leaves a replay tag in the global, and does not restore it, so a physical key that triggers a flush was rejected from admit. `entryFlags` already existed. `dwExtraInfo` did not.

Fix commit: `51b436d1cddd783901a3f84cc6c42d1c6f7323c2`.

The hook now copies `dwExtraInfo` once, beside the other entry copies:

```cpp
const ULONG_PTR entryExtraInfo = keyboardData->dwExtraInfo;
```

`consumePostFlushEntry` takes that copy and sets `admitInjected` from the entry flags' injected bit (`kEntryFlagInjected`, `LLKHF_INJECTED`) and `admitExtra` from the entry extra. The decision is `heldKeyAdmissible(postFlush.admitInjected, postFlush.admitExtra, s_rigAdmitInjected)`. The Win32 layer does not re-read `keyboardData` there. A `static_assert` keeps `kEntryFlagInjected` equal to `LLKHF_INJECTED`.

### Every `keyboardData->` read in `keyboardHookProcess`

`flushHeld` for the poll is line 2519. The early raw-replay flush is line 2488 and returns at 2489.

| Line | Expression | Position vs poll `flushHeld` (2519) | Judgment | Notes |
|---|---|---|---|---|
| 2472 | `keyboardData->vkCode` | Pre-flush | **SAFE** | Entry capture `entryVkCode` |
| 2473 | `keyboardData->scanCode` | Pre-flush | **SAFE** | Entry capture `entryScanCode` |
| 2474 | `keyboardData->flags` | Pre-flush | **SAFE** | Entry capture `entryFlags` |
| 2475 | `keyboardData->dwExtraInfo` | Pre-flush | **SAFE** | Entry capture `entryExtraInfo` |
| 2476 | `keyboardData->flags & LLKHF_INJECTED` | Pre-flush | **SAFE** | Physical keydown counter |
| 2479 | `keyboardData->dwExtraInfo == EASYKEY_EXTRA_INFO` | Pre-flush | **SAFE** | Early return if own event |
| 2484 | `keyboardData->dwExtraInfo == EASYKEY_REPLAY_RAW && (keyboardData->flags & LLKHF_INJECTED)` | Pre-flush | **SAFE** | Line 2488 calls `flushHeld`, then returns at 2489 |
| 2491 | `keyboardData->dwExtraInfo == EASYKEY_REPLAY_ENGINE && (keyboardData->flags & LLKHF_INJECTED)` | Pre-flush | **SAFE** | Sets `isReplay` |
| 2508 | `keyboardData->flags & LLKHF_INJECTED` | Pre-flush | **SAFE** | Navigation / char-key tracking |
| 2509 | `isFocusNavigationKey(keyboardData->vkCode)` | Pre-flush | **SAFE** | Prior SAFE site |
| 2511 | `isPrintableContentKey(keyboardData->vkCode)` | Pre-flush | **SAFE** | Prior SAFE site |
| 2528 | `heldKeyAdmissible(postFlush.admitInjected, postFlush.admitExtra, ...)` | Post-flush | **FIXED** | Consumes the entry injected bit and `entryExtraInfo`. No live `keyboardData` read |
| 2654 via `writeDebugKeyLog` 2149–2150 | `keyboardData->vkCode`, `scanCode`, `flags`, `dwExtraInfo` | Post-flush | **DEBUG-ONLY, left as-is** | Runs only when `vDebugKeyLog` is on. It records the live slot. It does not feed a decision. Leaving it on the live slot keeps a stale overwrite visible in the key log |

Commented-out `//LOG(... keyboardData->vkCode)` at 2671 and 2676 are inactive.

### Tests

`EntryVkReadTests` is 80/80. The previous 59 checks are unchanged in what they lock. The new checks overwrite the live slot with `LLKHF_INJECTED` and `EASYKEY_REPLAY_ENGINE` (`0x4F4B5245`) or `EASYKEY_REPLAY_RAW` (`0x4F4B5257`) after the entry copy is taken. `heldKeyAdmissible` on the consumed entry inputs admits the physical key. The same function on the live slot rejects it. The inequality fails if the admissibility inputs come from the live slot. A rig-marked entry (`EASYKEY_RIG_MARKER`, switch on) stays admitted when the live slot becomes an engine replay.

Normal build: MSVC, `cmake -S Sources/EasyKey/tests -B build/tests`, Release. `ctest --test-dir build/tests -C Release --output-on-failure`, no `--stop-on-failure`. 13/13.

| suite | result |
|---|---|
| EngineTests | 3584/3584 |
| EngineStateTests | 94/94 |
| PacketDeliveryTests | 15/15 |
| OwnWindowInputTests | 2/2 |
| PasswordFocusTests | 29/29 |
| MixedContextTests | 7/7 |
| PendingRaceTests | 32/32 |
| HeldKeyQueueTests | 36/36 |
| HeldKeyAdmitTests | 25/25 |
| EntryVkReadTests | 80/80 |
| UpdateSignatureTests | 18/18 |
| UpdateCleanupTests | 9/9 |
| HttpBodyTests | 19/19 |

ASan+UBSan: clang 23.1.6 (llvm-mingw), flags on `EntryVkReadTests` were `-fsanitize=address,undefined -fno-sanitize-recover=all -g -O1 -DNDEBUG`. `ctest` of the 10 portable suites, the three `/utf-8` targets excluded because they do not build here. 10/10, same counts, including EntryVkReadTests 80/80. `UpdateSignatureTests`, `UpdateCleanupTests`, and `HttpBodyTests` pass `/utf-8` unconditionally in `CMakeLists.txt`. clang 23 treats that as a filename (`no such file or directory: '/utf-8'`), observed for `UpdateSignatureTests` and `UpdateCleanupTests`. They passed in the MSVC suite. The ubuntu `engine-tests-sanitize` job does not build them.

### Rig

The trace is `5cd82998f8bb08aa010015ffa50180519087c4a9` on `viktor/stale-vk-widen-diag`, not in this PR. Release|x64, `EasyKey.cpp` compiled with 0 warnings and 0 errors.

Binary: `C:\projects\easykey-aaa\viktor-widen-diag\Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`

SHA256: `ac5a793650619cf8a8a0dc51b8497c8b89a37d471eb9b5d997d4f20c88d62daa`

The race line gains `hadmit=<ran>:<injected>:<extra>/<live pointer>`. The site records the consumed entry copies and the live pointer. It does not re-read the slot for the value. It runs only when `!isReplay`, including when the decision rejects. A skewed read is a site that ran whose consumed value differs from the entry copy on that line.

Harness: `C:\projects\easykey-aaa\omnibox-live\step-diag-www.ps1`, one scheduled task at a time, `/RU Garen /IT /RL HIGHEST`. `qwinsta` showed Garen Active on console. Marker `0x4F4B5247`. `TestOnlyRigAdmitInjected` was set to 1 for each run and was absent after each run. `vDebugKeyLog` was 1 after each restore.

Clean acceptance is the second clean run, tag `regate-cleanb` (`-max 32 -stop 99`). 32/32 `www.`, 0 lost. An earlier clean run on the same binary was 31/32. Its one loss was `TIMEOUT` then `FLUSH route=raw res=NormalUnconfirmed vk=57d`. It is not the acceptance sample.

Profile2 with `-max 32 -stop 99` did not reach 32/32. Five runs (`regate-p2-32`, `regate-p2b-32`, `regate-p2c-32`, `regate-p2d-32`, `regate-p2e-32`) were each 29 `www.` and 3 `ww.`. Every `ww.` was `TIMEOUT` followed by `FLUSH route=raw res=NormalUnconfirmed vk=57d`. That is residual 1, owned by PR #101. Skewed reads in each of those race logs: 0. The admissibility site ran 516 times in each and consumed the entry injected bit and the entry extra every time.

The detailed profile2 sample is `regate-p2b-32`. Race lines 1397, of which 1360 are `RACE`. Engine-replay W lines (`entryVk=57`, `replay=1`): 60. Engine flushes 29, raw flushes 3, `TIMEOUT` 4 (one timeout is not followed by a raw flush). Site executions: mask 255, esc 255, unset 161, escUp 161, held 516, hscan 516, hflags 516, print 255, hadmit 516, combat 0, chat 0.

Clean acceptance site executions: mask 256, esc 256, unset 225, escUp 225, held 512, hscan 512, hflags 512, print 256, hadmit 512, combat 0, chat 0. Engine-replay W lines: 4. Engine flushes 4, raw flushes 0, `TIMEOUT` 16, none followed by a raw flush. Skewed reads: 0.

A held rig W, profile2 (`logs/diag-regate-p2b-32-race.txt`). `hadmit` consumed injected 1 and extra `4F4B5247`, the entry values, and the key was held:

```
RACE t=268022625 ... entryVk=57 entryKb=00000030853AF5B8 ... inj=1 extra=4F4B5247 ... admit=Hold path=held why=admit ... replay=0 ... hadmit=1:1:4F4B5247/00000030853AF5B8 ...
```

An engine replay of that W is a separate call (`replay=1`, extra `4F4B5245`). `isReplay` is set before the decision, so `hadmit` does not run. The mask site on that call still consumes entry `57`. On one such line the mask pointer is not the entry lParam (`logs/diag-regate-p2b-32-race.txt`):

```
RACE t=268094843 ... entryVk=57 entryKb=00000030853AF368 ... extra=4F4B5245 ... replay=1 ... hadmit=0:0:0/0000000000000000 ... mask=1:57/00000030853AEE28 esc=1:57/00000030853AEE28 ...
```

Stop2-shaped sample, tag `regate-p2-stop2` (`-max 32 -stop 2`). It ran all 32 trials because a second loss did not arrive: 31 `www.`, 1 `ww.`. The loss is `TIMEOUT` then `FLUSH route=raw res=NormalUnconfirmed vk=57d` at t=268632656. A second `TIMEOUT` is not followed by a raw flush. Engine-replay W lines: 60. Engine flushes 30, raw flushes 1. Skewed reads: 0. hadmit executions: 516, all equal to the entry injected bit and entry extra. Residual 1, which this package does not change.

### Admissibility logs

Kept on disk under `logs/`. Not committed.

| path | lines | sha256 |
|---|---|---|
| `logs/diag-regate-cleanb-32-race.txt` | 1369 | `4f24cf247a2e6d900ed58e3fd2adf581375542e0b3a0d23a601a9cda24724d0e` |
| `logs/diag-regate-cleanb-32-rig.log` | 200 | `2240981605211a136856d5138f20cf4f58c67357c1fba63a2f1ff2cbe06e4728` |
| `logs/diag-regate-cleanb-32-keylog.txt` | 482 | `1ccb78cf68612fdc7b36bc82c475db0472e146e7217ebedc7e19ca08d48d8099` |
| `logs/diag-regate-p2b-32-race.txt` | 1397 | `384ac7313bff19bede02e77d54dc3b84089393fb44107a213dc4a2436573acc6` |
| `logs/diag-regate-p2b-32-rig.log` | 213 | `b0008d013ea8bdd3bafc0962392861bb80a3c63617c61fc47a17510ee8f888b2` |
| `logs/diag-regate-p2b-32-keylog.txt` | 420 | `c2464a58724e6be5c1bb4a551e0c399498a8b41d461723cadfef0031cd22af66` |
| `logs/diag-regate-p2-stop2-race.txt` | 1426 | `ebf84bcd5b304fbe212f60f4a94d69edbbaa686c1c83ad6a114a78196df539d8` |
| `logs/diag-regate-p2-stop2-rig.log` | 214 | `217e5e6e96185c9f4a20d58646eab0cbced0151a525e54b6ec8ef6632520f889` |
| `logs/diag-regate-p2-stop2-keylog.txt` | 425 | `9fc0239243f71f76f2292e615a5d0862440f37ff92066511d60cb223def6c454` |
