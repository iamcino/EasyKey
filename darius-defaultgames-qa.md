# Darius QA Report — EasyKey PR (`viktor/default-games`, built-in default games)

- **Reviewer:** Darius (independent QA)
- **PR / Branch:** `viktor/default-games` @ `05bd43c9e1720553c3fa546d1133529ca7141e17` (base `9194deb`, EasyKey 1.1.14 + `armedExpired` guard)
- **Report Branch:** `darius/qa-defaultgames`
- **Overall Verdict:** **PASS**

---

## Summary Table

| Item | Description | Verdict |
|---|---|---|
| (a) | Branch HEAD, `ls-remote`, and SSH signatures | **PASS** |
| (b) | Clean MSBuild Rebuild (`Release\|x64`), fresh CMake + CTest, `EngineTests.exe` | **PASS** |
| (c) | Red check at `c5a199e` + restore branch tip | **PASS** |
| (d) | Code review of `git diff 9194deb..05bd43c` | **PASS** |
| (e) | Live rig proof (synthetic `TFTClient-Win64-Shipping.exe` & `LeagueClientUx.exe`, Settings menu, persistence, dedupe, regression smoke) | **PASS** |

---

## Item (a) — Branch HEAD & Signatures: **PASS**

- Local `HEAD`: `05bd43c9e1720553c3fa546d1133529ca7141e17`
- `git ls-remote origin refs/heads/viktor/default-games`: `05bd43c9e1720553c3fa546d1133529ca7141e17`
- `git ls-remote gitlab refs/heads/viktor/default-games`: `05bd43c9e1720553c3fa546d1133529ca7141e17`
- `git log -n 3 --show-signature --format="%H %s"`:
  - `05bd43c9e1720553c3fa546d1133529ca7141e17` — `Good "git" signature for bmt.cino@gmail.com with ED25519 key SHA256:6k8r791+8hcblovdwr9y+tcdrC+Fr+OgAyIAXPNUYcs` (`fix: show built-in games in the settings list`)
  - `3945a6e18d5122508af370782add8bd2f6d8369c` — `Good "git" signature for bmt.cino@gmail.com with ED25519 key SHA256:6k8r791+8hcblovdwr9y+tcdrC+Fr+OgAyIAXPNUYcs` (`fix: built-in match executables count as saved games`)
  - `c5a199eea9c33ee578e44e0fff0385be1bb22522` — `Good "git" signature for bmt.cino@gmail.com with ED25519 key SHA256:6k8r791+8hcblovdwr9y+tcdrC+Fr+OgAyIAXPNUYcs` (`test: characterize built-in default match executables`)

---

## Item (b) — Clean Build + Fresh Tests: **PASS**

- **MSBuild Rebuild** (`Sources\EasyKey\win32\EasyKey\EasyKey.sln`, `/t:Rebuild /p:Configuration=Release /p:Platform=x64`):
  - Exit code: `0`
  - Warnings / Errors: `0` (`MSBUILD_WARN_ERR=0`)
  - Output: `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`
- **Fresh CMake configure + build** (`Sources\EasyKey\tests` configured and built in `%TEMP%\easykey-darius-dg-tests`, `--config Release`):
  - Configure exit code: `0`
  - Build exit code: `0`
- **CTest** (`ctest --test-dir %TEMP%\easykey-darius-dg-tests -C Release --output-on-failure`):
  - Exit code: `0`
  - Result: **14/14** suites passed (`100% tests passed out of 14`, `40.94 sec`)
- **`EngineTests.exe` direct run** (`%TEMP%\easykey-darius-dg-tests\Release\EngineTests.exe`):
  - Exit code: `0`
  - Result: **3606/3606** engine tests passed

---

## Item (c) — Red Check at `c5a199e`: **PASS**

Checked out `c5a199e` (detached HEAD), rebuilt `EngineTests` target in `%TEMP%\easykey-darius-dg-tests` (`RED_BUILD_EXIT=0`), and ran `EngineTests.exe`:

- Exit code: `1`
- Count: `3601/3606 engine tests passed`
- Exact FAIL lines observed (the 5 default assertions):
  ```
  FAIL [default game: TFTClient-Win64-Shipping.exe is a game with an empty user list]
  FAIL [default game: League of Legends.exe is a game with an empty user list]
  FAIL [default game: a default switched off is not a game, and switching it back on makes it a game]
  FAIL [default game: a default left on stays a game when another is switched off]
  FAIL [default game: case insensitive matching holds for defaults]
  ```
- The other four new assertions (user-saved, unknown, `LeagueClientUx.exe`, `TFTClient.exe`) and all remaining 3601 tests passed.
- Branch tip restored to `viktor/default-games` (`05bd43c9e1720553c3fa546d1133529ca7141e17`).

---

## Item (d) — Code Review (`git diff 9194deb..05bd43c`): **PASS**

1. **`Sources/EasyKey/app-core/DefaultGames.h`:**
   - `defaultGameExe(0) = "TFTClient-Win64-Shipping.exe"`, `defaultGameExe(1) = "League of Legends.exe"`, `defaultGameExeCount() = 2`.
   - `LeagueClientUx.exe` (LoL lobby) and `TFTClient.exe` (bootstrapper) are absent.
   - `isGameApp(exe, userGames, disabledDefaults)`: returns `false` on empty `exe`; saved name in `userGames` wins (`return true`); non-defaults return `false`; defaults return `false` if present in `disabledDefaults` (case-insensitive via `isSameExe`), else `true`.
2. **`setGameApp` (`EasyKey.cpp:631-653`):**
   - For built-in exes (`defaultGameCanonicalName(exe) != nullptr`): erases matching entry from `_disabledDefaultGames`, pushes `canonicalDefault` when `!on`, and saves `disabledDefaultGames`. When `!on`, also erases matching entries from `_gameApps` and saves `gameApps`. When `on`, does not write into `_gameApps` / `gameApps`.
   - For non-default exes: erases matching entries from `_gameApps`, pushes `exe` when `on`, saves `gameApps` — identical to pre-change behavior.
3. **Registry serialization (`EasyKey.cpp:194-218, 547-548`):**
   - `loadExeNameList` / `saveExeNameList` use `EasyKeyHelper::getRegBinary` / `setRegBinary` with `\n` framing, `\r`/`\n` splitting, `MAX_PATH` bound, and `< 32 || == 127` control-char filtering — equivalent to the pre-change `gameApps` loop.
   - `disabledDefaultGames` absent or zero-length returns early, leaving `_disabledDefaultGames` empty (all built-ins on).
4. **Removal of `!_gameApps.empty() &&` in `commitForegroundWindow` (`EasyKey.cpp:2326`):**
   - Repo-wide search confirms no other `_gameApps.empty` check exists.
   - `getGameApps()` consumers: `SettingsWindow::showGameApps` (`SettingsWindow.cpp:1345`, filters out `isDefaultGameExe`) and `SystemTrayHelper.cpp:285, 662` (tray Game Mode saved-game list; running candidates use `isGameApp` via `GameCandidateFinder`).
5. **Settings menu (`SettingsWindow.cpp:1343-1470`):**
   - Command IDs: `1` (`canAdd`), `10..12` (top 3 candidates), `50` (Browse `.exe`), `100 + n` (`userOnly` saved games), `1000 + i` (`1000..1001` built-in rows). No ID collision.
   - Dedupe: `userOnly` excludes `isDefaultGameExe(name)`, so a saved duplicate of a built-in appears as one row (`1000 + i`).
   - Check state follows `isGameApp(exe)`.

---

## Item (e) — Live Rig Proof: **PASS**

Executed in interactive Session 2 (`SESSION=2`) via scheduled task (`/IT`) against `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`, using `SendInput` scan codes stamped with `dwExtraInfo = 0x4F4B5247` (`TestOnlyRigAdmitInjected = 1`, `vLanguage = 1`, `vCodeTable = 0`, `vInputType = 0`, `vUseSmartSwitchKey = 0`), with two synthetic Win32 `Edit`-child hosts (`FakeHost.cpp` compiled to `TFTClient-Win64-Shipping.exe` and `LeagueClientUx.exe`).

1. **Zero-setup TFT match host (`gameApps` absent, `disabledDefaultGames` absent):**
   - `STEP1_TFT_RAW=[dd] hex=[0064 0064 ]` — `dd` stays raw (combat engaged with no setup).
2. **Lobby host (`LeagueClientUx.exe`):**
   - `STEP2_LOBBY_COMPOSE=[đ] hex=[0111 ]` — `dd` composes `đ` (lobby stays a typing surface).
3. **Settings Game Mode menu + switch TFT off:**
   - Popup menu (`MN_GETHMENU`) showed both built-in rows present, marked `[built-in]`, checked:
     - `id=1000 checked=1 text=[TFTClient-Win64-Shipping.exe [built-in]]`
     - `id=1001 checked=1 text=[League of Legends.exe [built-in]]`
   - Clicked TFT row off (`STEP3_CLICK_TFT_OFF=1`): `disabledDefaultGames` recorded `TFTClient-Win64-Shipping.exe\n`.
   - Foregrounded `TFTClient-Win64-Shipping.exe` and typed `dd`: `STEP3_TFT_AFTER_OFF=[đ] hex=[0111 ]`.
4. **Restart persistence + switch back on:**
   - Restarted EasyKey, opened Game Mode menu: `id=1000 checked=0 text=[TFTClient-Win64-Shipping.exe [built-in]]`, `id=1001 checked=1 text=[League of Legends.exe [built-in]]`.
   - Typed `dd` in TFT host: `STEP4A_TFT_STILL_OFF=[đ] hex=[0111 ]` (off state persisted).
   - Clicked TFT row back on (`STEP4B_CLICK_TFT_ON=1`, `disabledReg=[<empty>]`, `gameAppsReg=[<empty>]`), typed `dd` in TFT host: `STEP4B_TFT_BACK_ON=[dd] hex=[0064 0064 ]` (raw again).
5. **Dedupe (`League of Legends.exe\n` written to `gameApps`, restarted EasyKey):**
   - `MENU[STEP5_DEDUPE] count=7` — exactly one League row (`id=1001 checked=1 text=[League of Legends.exe [built-in]]`), no duplicate `id=100` user row.
6. **Regression smoke:**
   - **Tray UIA:** `TRAY_UIA_NAME=[EasyKey - Bộ gõ Tiếng Việt - 1 running window]` (`trayUia=1`).
   - **Notepad (`vieejt`):** `STEP6_NOTEPAD=[việt] hex=[0076 0069 1EC7 0074 ]`.
   - **Password field (`C:\projects\easykey-aaa\omnibox-live\pw6.html` in Edge, `aadd`):** `STEP6_PW6_FOCUSED=1 STEP6_PW6=[pv:aadd]` (unprocessed raw).

---

## Cleanup & Registry Restore

- `HKCU\SOFTWARE\EasyKey` deleted and re-imported from pre-test backup; verified `gameApps`, `disabledDefaultGames`, and `TestOnlyRigAdmitInjected` are all absent.
- Scheduled tasks (`EasyKeyDariusDGQA`, `EasyKeyDariusStep6`) deleted and verified absent.
- No `EasyKey`, `RigRunner`, `Step6Runner`, `TFTClient-Win64-Shipping`, or `LeagueClientUx` processes left running; temporary build/test/rig directories removed.
