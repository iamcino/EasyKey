# Darius QA Report — EasyKey PR #103 (TFT Game-Mode Fix)

- **Reviewer:** Darius (independent QA)
- **PR / Branch:** PR #103, `viktor/tft-game-mode` @ `ce8877caeccfcc9be851f97dc0a30e61783d4ddf` (base `b92a202`, release 1.1.13)
- **Report Branch:** `darius/qa-tft`
- **Overall Verdict:** **PASS**

---

## Summary Table

| Item | Description | Verdict |
|---|---|---|
| (a) | Branch HEAD & SSH signatures | **PASS** |
| (b) | Clean MSBuild Rebuild (Release x64) + fresh CMake / CTest + EngineTests | **PASS** |
| (c) | Code review against owner policy | **PASS** |
| (d) | Live mechanism proof on rig (synthetic filter-rejected game window) | **PASS** |
| (e) | Regression smoke (Vietnamese typing, password field, tray & lifecycle) | **PASS** |

---

## Item (a) — Branch HEAD & Signatures: **PASS**

- Local `HEAD`: `ce8877caeccfcc9be851f97dc0a30e61783d4ddf`
- `git ls-remote origin viktor/tft-game-mode`: `ce8877caeccfcc9be851f97dc0a30e61783d4ddf`
- `git log -n 4 --show-signature --oneline`:
  - `ce8877c` — Good "git" signature for `bmt.cino@gmail.com` with ED25519 key `SHA256:6k8r791+8hcblovdwr9y+tcdrC+Fr+OgAyIAXPNUYcs` (`fix: a saved game enters combat when the lobby filter rejects it`)
  - `6030a84` — Good "git" signature for `bmt.cino@gmail.com` with ED25519 key `SHA256:6k8r791+8hcblovdwr9y+tcdrC+Fr+OgAyIAXPNUYcs` (`test: characterize the same-pid TFT window switch`)
  - `398c3c9` — Good "git" signature for `bmt.cino@gmail.com` with ED25519 key `SHA256:6k8r791+8hcblovdwr9y+tcdrC+Fr+OgAyIAXPNUYcs` (`test: characterize the TFT roll key staying with the typing engine`)

---

## Item (b) — Clean Build + Fresh Tests: **PASS**

- **MSBuild Rebuild** (`Sources\EasyKey\win32\EasyKey\EasyKey.sln`, `Release|x64`):
  - Exit code: `0`
  - Warnings: `0 Warning(s)`
  - Errors: `0 Error(s)`
  - Output: `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`
- **Fresh CMake configure, build, and CTest** (`Sources/EasyKey/tests`, built in `%TEMP%\easykey-qa-tests`, `-C Release`):
  - `ctest -C Release --output-on-failure`: **14/14** suites passed (`100% tests passed out of 14`, 47.32s).
  - `EngineTests.exe` (run from writable build directory): **3590/3590** engine tests passed.
- **Note on Linux ASan/UBSan & GitHub CI:** Not re-run locally (Windows rig only).

---

## Item (c) — Code Review Against Owner Policy: **PASS**

Reviewed `git diff b92a202..ce8877c` across `Sources/EasyKey/app-core/GameModeState.cpp`, `Sources/EasyKey/app-core/GameModeState.h`, `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp`, and `Sources/EasyKey/tests/EngineTests.cpp`.

1. **Non-saved-game windows stay out of combat:**
   - `updateForegroundCandidateCache` (`EasyKey.cpp:328-335`) sets `s_fgCandidateCache.exeIsGame = true` only when `(_game.processId != 0 && pid == _game.processId)` or `isGameApp(exeNameOfProcessId(pid))`.
   - `GameModeState::onKeyboardBindingCheck` (`GameModeState.cpp:85, 112-166`) and `onMouseBindingCheck` (`GameModeState.cpp:197-228`) gate combat adoption on `matchesGame = pidMatches || candidateExeIsGame`. A Chrome-shaped non-game window (`different pid, exeIsGame = false`) has `matchesGame == false` and falls through to Case C (`leaveGame()`).
   - `commitForegroundWindow` (`EasyKey.cpp:2298-2365`) only produces `Decision::CommitGame` when `isGame = !_gameApps.empty() && isGameApp(exe)` is true.

2. **All saved-game entry paths enter combat:**
   - **Keyboard Case A** (`GameModeState.cpp:116-144`): `foregroundId == windowId` enters combat when `pidMatches || candidateExeIsGame` without consulting `candidateEligible`.
   - **Keyboard Case B** (`GameModeState.cpp:148-159`): `foregroundId != 0 && matchesGame` adopts and calls `enterGame()` without `candidateEligible`.
   - **Keyboard Case C** (`GameModeState.cpp:161-166`): only reached when `!matchesGame`.
   - **Mouse check** (`GameModeState.cpp:200-228`): Case A and Case B both use `matchesGame` without `candidateEligible`.
   - **Foreground commit** (`EasyKey.cpp:2333-2346`): `Decision::CommitGame` calls `bindGameWindow(root, true)` and `_game.forceInGame()` unconditionally.
   - **Tray bind** (`EasyKey.cpp:610-655`): `setGameApp(exe, true, candidateHwnd)` binds foreground immediately or arms `candidateHwnd`/`lastFg`/`found` so subsequent key/mouse/foreground events enter combat regardless of the lobby filter.

3. **4-argument `GameModeState` overloads (`GameModeState.h:93-97, 110-114`):**
   - Pass `fgPid = foregroundPidMatches ? (processId != 0 ? processId : 1) : 0`, `candidateEligible = foregroundPidMatches`, and `candidateExeIsGame = false`.
   - Since `(void)candidateEligible` is ignored and `pidMatches = (processId != 0 && foregroundPid != 0 && foregroundPid == processId)`, combat follows the PID match identically to pre-PR behavior. Legacy tests in `EngineTests.cpp` retain their exact meaning.

4. **Side effects of removing `BypassedLobby` (`EasyKey.cpp:2333-2346`):**
   - `CommitGame` now uniformly calls `EasyKeyHelper::setLastStableApp(exe, true)`, `bindGameWindow(root, true)`, `_game.forceInGame()`, and `if (fromHook && s_rawInputWindow) PostMessage(s_rawInputWindow, WM_DEFERRED_FOREGROUND, (WPARAM)hwnd, 0);`.
   - `applyProfileForApp` is no longer called for filter-rejected saved games (matching the eligible game path: games in combat do not apply/save Vietnamese typing profiles).
   - `fromHook == false` (`winEventProcCallback` at `EasyKey.cpp:2930`) does not call `SystemTrayHelper::updateData()`, matching the pre-existing eligible `CommitGame` path.

5. **Mouse check asymmetry (`GameModeState.cpp:169-231`):**
   - `onMouseBindingCheck` adopts on `matchesGame` but does not leave combat on a non-game foreground (`!matchesGame`). Confirmed pre-existing (`b92a202` had the same structure); keyboard Case C (`onKeyboardBindingCheck:161-166`) and `CommitApp` -> `onForegroundChangedAway` (`EasyKey.cpp:2353`) remain the leave paths.

---

## Item (d) — Live Mechanism Proof on Rig: **PASS**

Executed in interactive Session 2 via scheduled task (`/IT`) using `SendInput` scan codes stamped with `dwExtraInfo = 0x4F4B5247` (`HKCU\SOFTWARE\EasyKey\TestOnlyRigAdmitInjected = 1`), Vietnamese Telex (`vLanguage = 1`, `vCodeTable = 0`, `vInputType = 0`, `vUseSmartSwitchKey = 0`), against `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`.

**Rig note:** Windows 11 Store `notepad.exe` uses `Microsoft.UI.Content.DesktopChildSiteBridge` / `InputSiteWindowClass` rather than a classic Win32 `Edit` child, so `EnumGameChildProc` does not reject Win11 Notepad (`eligible = true`). To prove the `eligible = false` (filter-rejected) path live as well, we ran the full 4-step matrix against **both** Win11 Notepad and a synthetic Win32 host (`FakeGameTrueEdit.exe`) containing a real visible enabled `Edit` child (`Edit(vis=True,dis=False)`), reading text back via UIA and `WM_GETTEXT`.

1. **Saved game in `gameApps` + foregrounded, type `dd` twice:**
   - `FakeGameTrueEdit.exe` (`Edit(vis=True,dis=False)`): `TD1a = [dd]`, `TD1b = [dd]` (combat engaged despite visible enabled `Edit` child).
   - `notepad.exe`: `D1a = [dd]`, `D1b = [dd]`.
2. **Press `Enter` (open game chat), type `dd`; press `Esc` (cancel chat), type `dd`:**
   - `FakeGameTrueEdit.exe`: `Enter` + `dd` -> `[đ]` (`TD2a`); `Esc` + `dd` -> `[dd]` (`TD2b`).
   - `notepad.exe`: `Enter` + `dd` -> `[đ]` (`D2a`); `Esc` + `dd` -> `[dd]` (`D2b`).
3. **Switch to another app (`cmd.exe`) and back, type `dd`:**
   - `FakeGameTrueEdit.exe`: `TD3 = [dd]` (combat returns).
   - `notepad.exe`: `D3 = [dd]`.
4. **Control (remove exe from `gameApps`, restart EasyKey, foreground, type `dd`):**
   - `FakeGameTrueEdit.exe`: `TD4 = [đ]` (non-game surface unchanged).
   - `notepad.exe`: `D4 = [đ]`.

**What the rig cannot see:** Actual Riot/TFT client (`League of Legends.exe` / TFT match window) is not installed on this machine; proved via the synthetic `Edit`-child window mechanism above.

---

## Item (e) — Regression Smoke: **PASS**

- **Normal Vietnamese typing in Notepad (non-game):** `vieejt` -> `[việt]` (`E1`).
- **Password field (`C:\projects\easykey-aaa\omnibox-live\pw6.html` in Chrome):** typing `aadd` into the password field produced `[pv:aadd]` in the mirror (`E2`, unprocessed raw).
- **App lifecycle & tray:** `EasyKey` ran cleanly, tray UIA element `'EasyKey'` detected (`E3b = True`). (Note: `CloseMainWindow()` does not close EasyKey because its main/message window is hidden as a tray app; process terminated cleanly via cleanup.)

---

## Cleanup & Registry Restore

- `HKCU\SOFTWARE\EasyKey` deleted and re-imported from pre-test backup (`easykey-reg-backup.reg`).
- Verified `TestOnlyRigAdmitInjected` and `gameApps` are absent from `HKCU\SOFTWARE\EasyKey`.
- Scheduled task `EasyKeyDariusQA` deleted; no `EasyKey`, `FakeGameTrueEdit`, or test `notepad` processes left running; `%TEMP%\easykey-qa-tests` removed.
