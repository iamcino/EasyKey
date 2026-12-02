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
