# Omnibox residual diagnostic verdict

Date: 2026-12-02 (Saigon). Diagnostic only. No shipped behavior change.

- Worktree: `C:\projects\easykey-aaa\viktor-diag`
- Branch: `viktor/omnibox-residual-diag`
- Base: `ef3f20c` (EasyKey 1.1.12)
- Instrumentation: `0bb739e` (`diag: trace the omnibox race and the stale vk reads`)
- Binary: `C:\projects\easykey-aaa\viktor-diag\Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`
- SHA256: `0E57A547B466BA745ED10CC4532A891D140DF5ACEA93DB6552914BBB76FE337F`
- Build: Release|x64, MSBuild exit 0

The trace writes only while `vDebugKeyLog` is on. That value was already `1` in `HKCU\SOFTWARE\EasyKey` before this package and was left at `1`. `TestOnlyRigAdmitInjected` was set to `1` for each run and was absent after each run.

Harness: `C:\projects\easykey-aaa\omnibox-live\step-diag-www.ps1`, the step11 rig. One scheduled task at a time, `/RU Garen /IT /RL HIGHEST`. Marker `0x4F4B5247` on every scan-code `SendInput`. UIA after every key, screenshot included, hwnd re-read each rep. Each trial is Ctrl+T, then `www.`, then Ctrl+W. Profile2 user-data-dir `C:\projects\chrome-rig\profile2` (Restore pages bubble was present; its Close button was invoked). Clean user-data-dir `C:\projects\chrome-rig\clean-diag-clean`.

Timing: every race line is `fflush`'d on the hook thread, and the existing debug key log is on as well. That moves the race. All 64 trials below are this diagnostic build. They are the count for this package.

## Residual 1 — lost W (`ww.`)

**Status: not reproduced.**

Stop rule met: 32 passing `www.` trials on each profile, and no lost-W trial in the log.

| profile | trials | final `www.` | lost (`ww.` and the other short-w shapes) | other |
|---|---|---|---|---|
| profile2 | 32 | 32 | 0 | 0 |
| clean | 32 | 32 | 0 | 0 |

Outcome lines are `TRIAL r=N result=PASS omnibox=[www.]` in:

- `logs/diag-p2-rig.log` (sha256 `68ad1256489331ab8d8886dd13d33652af78071fa7dad8cf0b475bf8a553face`)
- `logs/diag-clean-rig.log` (sha256 `6428c3888a592896ce9b3f367b798a4b40d1c96c659b1098394e88ad618b0b40`)

On every trial the first-key UIA sample is `ư` and the value at the dot is `www.`. That first sample is the engine holding the lone `w` (buffer cell `0x01040055` after the replayed W). The following keys finish the word. The historical loss ended at `ww.`

What the race log shows instead of a loss: the first W is often held while the probe is `PENDING`, then flushed through the engine on `NotPasswordAnswered`. There is no raw flush in either log.

Profile2, first such pair (`logs/diag-p2-race.txt`):

```
52: RACE ... entryVk=57 ... state=PENDING gen=19 admit=Hold path=held why=admit ...
54: FLUSH t=228587625 route=engine n=2 res=NotPasswordAnswered ... vk=57d,57u
57: RACE ... entryVk=57 ... extra=4F4B5245 ... path=engine why=will-process ... replay=1 ... cell=1 cell0=01040055 idx=1
```

Profile2 flushes: 31, all `route=engine`, all `res=NotPasswordAnswered`, zero `route=raw`, zero `TIMEOUT`.

Clean flushes: 13, all `route=engine`, all `res=NotPasswordAnswered`, zero `route=raw`. Clean also has 7 `TIMEOUT` lines (the 60 ms pending fallback). None of them is followed by a raw replay. The W flushes that did happen are the engine lines above, for example `logs/diag-clean-race.txt` line 476: `FLUSH t=228809781 route=engine n=1 res=NotPasswordAnswered ... vk=57d`.

Race logs:

- `logs/diag-p2-race.txt` — 1433 lines, sha256 `924ef0ced8af6243c9838cc62c0e07b8edc747f8c7a156f9220e8aade23ad1ff`
- `logs/diag-clean-race.txt` — 1378 lines, sha256 `8c714810d6e3e094eb6a57f799f0efb6e8c3d099d4bb29d7168d222e059ba3b5`

No fix shape. The loss was not captured, so this package does not name a change that would close it.

## Residual 2 — stale vk at SetModifierMask and the Escape comparison

**Status: stale read proven. A modifier vk or Escape vk from that read: not reproduced.**

The two sites still read `keyboardData->vkCode` after a nested keyup can overwrite that global. `_keycode` already uses the entry copy. These trials asked whether the later read ever returns a modifier vk or `VK_ESCAPE` (`0x1B`).

Across both logs the keydown sites were reached 514 times each (`mask` 258 + 256, `esc` 258 + 256). Four hook calls read a vk other than the entry vk. All four are engine replays of W (`entryVk=57`, `extra=4F4B5245`, `replay=1`). On each call both sites read the same value, `0xE6F6A73`. That value is outside the modifier set (`0x10`, `0x11`, `0x12`, `0xA0`–`0xA5`, `0x5B`, `0x5C`). It is not `0x1B`. `SetModifierMask` takes the low 16 bits, `0x6A73`, which is also outside that set. The keyup sites (`UnsetModifierMask`, keyup Escape) had no vk mismatch in these trials.

The pointer at the stale read is the nested physical W keyup's `lParam`. While that keyup was inside its own hook call, the same address still held vk `0x57`. The replay's line is written after the keyup returns, and the read is then `0xE6F6A73`.

Clean, the first of the three (`logs/diag-clean-race.txt`). The keyup and the replay share `t=228809781`. The keyup's `entryKb` is the address both stale reads use:

```
477: RACE t=228809781 ... msg=0101 entryVk=57 entryKb=000000B64FFCEF58 ... up=1 ... extra=4F4B5247 ... path=raw why=keyup-fallthrough ... unset=1:57/000000B64FFCEF58 escUp=1:57/000000B64FFCEF58
480: RACE t=228809781 ... msg=0100 entryVk=57 entryKb=000000B64FFCF408 ... up=0 ... extra=4F4B5245 ... path=engine why=will-process ... replay=1 ... mask=1:E6F6A73/000000B64FFCEF58 esc=1:E6F6A73/000000B64FFCEF58 ... cell=1 cell0=01040055 idx=1
```

The same pair, same vk, same pointer relationship:

| log | keyup line | replay line | tick |
|---|---|---|---|
| `logs/diag-clean-race.txt` | 477 | 480 | 228809781 |
| `logs/diag-clean-race.txt` | 564 | 567 | 228816281 |
| `logs/diag-clean-race.txt` | 1211 | 1214 | 228864109 |
| `logs/diag-p2-race.txt` | 458 | 461 | 228616703 |

On the replay line the engine still ran on the entry vk (`why=will-process`, `code=1`). The omnibox for every trial, including these, ended `www.`

Smallest fix shape, not implemented here: at `SetModifierMask` and the Escape comparison, use `entryVkCode` (the copy taken at hook entry, the one `_keycode` already stores). Do the same for `UnsetModifierMask` and the keyup Escape comparison, and pass that copy into `updateModifierMaskOnly`, which has the same two reads on the game path. These trials did not enter the game path.

## Logs

Kept on disk under `logs/`. Not committed.

| path | sha256 |
|---|---|
| `logs/diag-p2-race.txt` | `924ef0ced8af6243c9838cc62c0e07b8edc747f8c7a156f9220e8aade23ad1ff` |
| `logs/diag-p2-rig.log` | `68ad1256489331ab8d8886dd13d33652af78071fa7dad8cf0b475bf8a553face` |
| `logs/diag-p2-keylog.txt` | `47742f36a61ce5fbdc4c6d9534e2965731838ff7e29b9e4965391b77982d6df5` |
| `logs/diag-clean-race.txt` | `8c714810d6e3e094eb6a57f799f0efb6e8c3d099d4bb29d7168d222e059ba3b5` |
| `logs/diag-clean-rig.log` | `6428c3888a592896ce9b3f367b798a4b40d1c96c659b1098394e88ad618b0b40` |
| `logs/diag-clean-keylog.txt` | `c20657e36ec6b5ce961720196f832a634548073a0f8954b321a64909304b772f` |
