# Darius QA Report — EasyKey PR #105 (`armedExpired` never-bound guard)

- **Reviewer:** Darius (independent QA)
- **PR / Branch:** PR #105, `viktor/armed-expired-guard` @ `b199b3be4d944dbf07abc3c970e74a22d97acf4d` (base `d8ee6bf`, release 1.1.14)
- **Report Branch:** `darius/qa-armed`
- **Overall Verdict:** **PASS**

---

## Summary Table

| Item | Description | Verdict |
|---|---|---|
| (a) | Branch HEAD, `ls-remote`, and SSH signatures | **PASS** |
| (b) | Clean MSBuild Rebuild (`Release\|x64`), fresh CMake + CTest, `EngineTests.exe` | **PASS** |
| (c) | Red check at `6bce3e4` + restore branch tip | **PASS** |
| (d) | Code review of `git diff d8ee6bf..b199b3b` | **PASS** |
| (e) | Live smoke on rig (game-mode `notepad.exe`, control, Vietnamese, `pw6.html`, tray/lifecycle) | **PASS** |

---

## Item (a) — Branch HEAD & Signatures: **PASS**

- Local `HEAD`: `b199b3be4d944dbf07abc3c970e74a22d97acf4d`
- `git ls-remote origin refs/heads/viktor/armed-expired-guard`: `b199b3be4d944dbf07abc3c970e74a22d97acf4d`
- `git log -n 3 --show-signature --format=fuller`:
  - `b199b3be4d944dbf07abc3c970e74a22d97acf4d` — `Good "git" signature for bmt.cino@gmail.com with ED25519 key SHA256:6k8r791+8hcblovdwr9y+tcdrC+Fr+OgAyIAXPNUYcs` (`fix: a never-bound game state is not armed-expired`)
  - `6bce3e43413da9c8913727b193766bf32d636345` — `Good "git" signature for bmt.cino@gmail.com with ED25519 key SHA256:6k8r791+8hcblovdwr9y+tcdrC+Fr+OgAyIAXPNUYcs` (`test: characterize a never-bound state as not armed-expired`)

---

## Item (b) — Clean Build + Fresh Tests: **PASS**

- **MSBuild Rebuild** (`Sources\EasyKey\win32\EasyKey\EasyKey.sln`, `/t:Rebuild /p:Configuration=Release /p:Platform=x64`):
  - Exit code: `0`
  - Warnings: `0 Warning(s)`
  - Errors: `0 Error(s)`
  - Time elapsed: `00:00:43.03`
  - Output: `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`
- **Fresh CMake configure + build** (`Sources\EasyKey\tests` configured and built in `%TEMP%\easykey-darius-armed-qa`, `--config Release`):
  - Exit code: `0`
- **CTest** (`ctest --test-dir %TEMP%\easykey-darius-armed-qa -C Release --output-on-failure`):
  - Exit code: `0`
  - Result: **14/14** suites passed (`100% tests passed out of 14`, `12.39 sec`)
- **`EngineTests.exe` direct run** (`%TEMP%\easykey-darius-armed-qa\Release\EngineTests.exe`):
  - Exit code: `0`
  - Result: **3597/3597** engine tests passed

---

## Item (c) — Red Check at `6bce3e4`: **PASS**

Checked out `6bce3e4` (detached HEAD), rebuilt `EngineTests` target in `%TEMP%\easykey-darius-armed-qa`, and ran `EngineTests.exe`:

- Exit code: `1`
- Count: `3596/3597 engine tests passed`
- Exact FAIL lines observed:
  ```
  FAIL [game: never-bound state at the TTL is not expired and still adopts] expiredBefore=0 expiredAtTtl=1 expiredLater=1 keyInGame=0 keyConfirmed=0 keyWindow=0 keyPid=0 keyRebind=0 keyUseFg=0 keyCleared=1 clearedInGame=0 clearedWindow=0 clearedPid=0 clearedRebind=0 clearedCleared=1 mouseInGame=0 mouseWindow=0 mousePid=0 mouseCleared=1 awayCleared=1 awayAny=1
  FAIL [game: never-bound state at the TTL is not expired and still adopts]
  ```
- All adoption paths (`keyCleared=1`, `clearedCleared=1`, `mouseCleared=1`, `awayCleared=1`) were cleared as expected on the pre-fix code, while the other six new assertions (and all remaining 3596 tests) passed.
- Branch tip restored to `viktor/armed-expired-guard` (`b199b3be4d944dbf07abc3c970e74a22d97acf4d`).

---

## Item (d) — Code Review (`git diff d8ee6bf..b199b3b`): **PASS**

1. **All three `armedExpired` call sites covered; no bypass path:**
   - `GameModeState::onKeyboardBindingCheck` (`GameModeState.cpp:97`)
   - `GameModeState::onMouseBindingCheck` (`GameModeState.cpp:186`)
   - `GameModeState::onForegroundChangedAway` (`GameModeState.cpp:239`)
   - Repo-wide search confirms no other `armedExpired`, `kArmedTtlMs`, or `lastForegroundTick` expiry path exists in `GameModeState` or `EasyKey`.
2. **TTL and `confirmed` semantics unchanged:**
   - `kArmedTtlMs = 10 * 60 * 1000` (600,000 ms) is unchanged (`GameModeState.h:44`).
   - `armedExpired(now)` (`GameModeState.h:59-62`) is `lastForegroundTick != 0 && !confirmed && (now < lastForegroundTick || (now - lastForegroundTick) >= kArmedTtlMs)`.
   - Backward-tick expiry (`now < lastForegroundTick`) remains intact for armed binds (`lastForegroundTick != 0 && !confirmed`); confirmed binds (`confirmed == true`) never expire.
3. **Tick-0 edge:**
   - A `bind()` at tick `0` stores `lastForegroundTick = 0` and therefore never expires under the new guard.
   - `EasyKey.cpp:1556` passes `GetTickCount64()` to `_game.bind(...)`. `GetTickCount64()` is `0` only during the first millisecond of OS uptime, before an interactive user session and tray application can be running and binding a game window. **Acceptable** (no flag).
4. **Diff scope:**
   - `git diff d8ee6bf..b199b3b --stat`: `Sources/EasyKey/app-core/GameModeState.h` (`+5/-2`) and `Sources/EasyKey/tests/EngineTests.cpp` (`+118`) only.
   - TFT combat paths from PR #103 are untouched; no version, changelog, or workflow files were modified.

---

## Item (e) — Live Smoke on Rig: **PASS**

Executed in interactive Session 2 via scheduled task `EasyKeyDariusArmedQA` (`/IT`) against `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`, using `SendInput` scan codes stamped with `dwExtraInfo = 0x4F4B5247` (`HKCU\SOFTWARE\EasyKey\TestOnlyRigAdmitInjected = 1`), Vietnamese Telex (`vLanguage = 1`, `vCodeTable = 0`, `vInputType = 0`, `vUseSmartSwitchKey = 0`), with pre-test registry backup and post-test restore:

- **Launch & Tray:** `EK_LAUNCH_1=True`, tray UIA element `'EasyKey'` detected (`TRAY_PRESENT=True`).
- **Notepad in `gameApps` + foregrounded (`dd`):** `E1_GAME_NOTEPAD=[áádd]` — `dd` stayed raw (combat engaged after the guard change). *(Note: Win11 Notepad displayed a pre-existing tab buffer `áá` before the newly typed `dd`.)*
- **Control (`notepad.exe` removed from `gameApps`, EasyKey restarted, `dd`):** `E2_CONTROL_NOTEPAD=[ááddđ]` — `dd` composed into `đ`.
- **Normal Vietnamese typing in non-game Notepad (`vieejt`):** `E3_VIET_NOTEPAD=[việt]`.
- **Password field (`C:\projects\easykey-aaa\omnibox-live\pw6.html` in Microsoft Edge, `aadd`):** `E4_PASSWORD_MIRROR=[pv:aadd]` (unprocessed raw).

---

## Cleanup & Registry Restore

- `HKCU\SOFTWARE\EasyKey` was deleted and re-imported from the pre-test backup (`REG_RESTORED=True`).
- Verified `TestOnlyRigAdmitInjected` and `gameApps` are absent from `HKCU\SOFTWARE\EasyKey`.
- Scheduled task `EasyKeyDariusArmedQA` was deleted and verified absent.
- No `EasyKey` process (`CLEANUP_EK_PROCS=0`) or test Notepad/Edge windows were left running, and `%TEMP%\easykey-darius-armed-qa` was removed.
