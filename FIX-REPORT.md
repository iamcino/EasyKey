# Stale vk read fix

Date: 2026-12-02 (Saigon).

- Worktree: `C:\projects\easykey-aaa\viktor-fix`
- Fix branch: `viktor/stale-vk-fix`
- Base: `ef3f20c` (EasyKey 1.1.12)
- Specification: `OMNIBOX-DIAG-VERDICT.md` on `viktor/omnibox-residual-diag` @ `7aadf60` (Residual 2)
- Fix commit: `451e4f7353f64d1e2dabe60155b2b07dde8e8778`
- Diag-only commit: `1ea0f38908582386e6359db9051e781070f332a5` on `viktor/stale-vk-fix-diag`
- The diag-only commit is not in this PR. It is the trace used for the rig, on top of the fix.
- Traced binary: `Sources/EasyKey/win32/EasyKey/x64/Release/EasyKey.exe`
- SHA256: `7994e6220ffc89104f2d31f9c53f7b6df4abe25a9479762e32f60f09ca3b9fa6`
- Build: Release|x64, MSBuild, 0 warnings, 0 errors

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
