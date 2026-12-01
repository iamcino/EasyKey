# Darius QA Report — EasyKey Omnibox Fix (PR #98)

**Verdict: PASS**

Verified independently from branch `garen/omnibox-uu-fix` at `0ec773c9209e52fc36f685226462618b7b288950` in `C:\projects\easykey-aaa\claude-omnibox`.

---

## (a) Branch HEAD & Commit Signatures

- Local `HEAD`: `0ec773c9209e52fc36f685226462618b7b288950`
- Remote `git ls-remote origin garen/omnibox-uu-fix`: `0ec773c9209e52fc36f685226462618b7b288950`
- All 14 commits on `garen/omnibox-uu-fix` (`5f1fd66` .. `0ec773c`) verified via `git log -n 15 --oneline --show-signature`:
  - Every commit carries `Good "git" signature for bmt.cino@gmail.com with ED25519 key SHA256:6k8r791+8hcblovdwr9y+tcdrC+Fr+OgAyIAXPNUYcs`.

## (b) Clean MSVC Release x64 Build

- Built `Sources\EasyKey\win32\EasyKey\EasyKey.sln` with `/t:Rebuild /p:Configuration=Release /p:Platform=x64`.
- Exit code: `0` (zero warnings, zero errors).
- Output binary: `C:\projects\easykey-aaa\claude-omnibox\Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`
  - Size: `686080` bytes
  - Timestamp: `2026-12-01 07:56:45`

## (c) CTest Suite (Fresh Configure)

Configured fresh from `Sources/EasyKey/tests` with Visual Studio 17 2022 (`x64`) and built `Release`. Ran `ctest -C Release --output-on-failure`:

**12/12 passed (100% tests passed out of 12, Total Test time = 31.24 sec):**

1. `EngineTests` — Passed (3.22 sec)
2. `EngineStateTests` — Passed (3.02 sec)
3. `PacketDeliveryTests` — Passed (1.13 sec)
4. `OwnWindowInputTests` — Passed (2.89 sec)
5. `PasswordFocusTests` — Passed (3.38 sec)
6. `MixedContextTests` — Passed (1.54 sec)
7. `PendingRaceTests` — Passed (1.72 sec)
8. `HeldKeyQueueTests` — Passed (1.89 sec)
9. `HeldKeyAdmitTests` — Passed (3.11 sec)
10. `UpdateSignatureTests` — Passed (3.01 sec)
11. `UpdateCleanupTests` — Passed (3.05 sec)
12. `HttpBodyTests` — Passed (3.23 sec)

## (d) Live Omnibox Typing (Interactive Desktop)

- Executed via one-shot scheduled task (`/RU Garen /IT /RL HIGHEST`), `SendInput` scan codes with `dwExtraInfo = 0x4F4B5247` and `HKCU\SOFTWARE\EasyKey\TestOnlyRigAdmitInjected = 1`.
- Browser used: **Chrome for Testing** (`C:\projects\chrome-rig\chrome-win64\chrome.exe`), clean profile (Brave is not installed on this rig).
- EasyKey configuration during test: EV mode (`vLanguage = 1`), mixed English-Vietnamese ON (`vMixedEnglish = 1`), `vAllowConsonantZFWJ = 1`.
- Registry values before test (and restored after): `vLanguage = 0x1`, `vMixedEnglish = 0x1`, `vThemeMode = 0x2`, `vUiLanguage = 0x2`, `vCodeTable = 0x0`, `vDebugKeyLog = 0x1`, `vLastVersion = 0xb0101`, `vAllowConsonantZFWJ` absent, `TestOnlyRigAdmitInjected` absent.

| Trial | Typed | Appeared | Result |
|---|---|---|---|
| `www.` #1 | `www.` | `www.` | PASS |
| `www.` #2 | `www.` | `www.` | PASS |
| `www.` #3 | `www.` | `www.` | PASS |
| `www.` #4 | `www.` | `www.` | PASS |
| `www.` #5 | `www.` | `www.` | PASS |
| `www.` #6 | `www.` | `www.` | PASS |
| `www.` #7 | `www.` | `www.` | PASS |
| `www.` #8 | `www.` | `www.` | PASS |
| `address bar ` #1 | `address bar ` | `address bar ` | PASS |
| `address bar ` #2 | `address bar ` | `address bar ` | PASS |
| `address bar ` #3 | `address bar ` | `address bar ` | PASS |
| `address bar ` #4 | `address bar ` | `address bar ` | PASS |
| `address bar ` #5 | `address bar ` | `address bar ` | PASS |
| `address bar ` #6 | `address bar ` | `address bar ` | PASS |
| `address bar ` #7 | `address bar ` | `address bar ` | PASS |
| `address bar ` #8 | `address bar ` | `address bar ` | PASS |

**Result:** 8/8 `www.` and 8/8 `address bar `.

## (e) Password-Field Protection (Live)

Tested against `file:///C:/projects/easykey-aaa/omnibox-live/pw6.html` in Chrome for Testing with Tab into `<input type="password">` and Shift+Tab into `<input type="text">`, typing `aadd` in each:

| Rep | `pass mirror` (`<input type="password">`) | `user mirror` (`<input type="text">`) | Result |
|---|---|---|---|
| 1 | `pv:aadd` | `uv:âdd` | PASS |
| 2 | `pv:aadd` | `uv:âdd` | PASS |
| 3 | `pv:aadd` | `uv:âdd` | PASS |

**Result:** 3/3 unprocessed (`aadd`) in password field, 3/3 processed (`âdd`) in plain text field.

## (f) Regression Checks (1.1.11 & 1.1.10)

- Set `vThemeMode = 1` (Light mode) and opened **Shortcut list** (`MacroWindow`) from the tray menu.
- Typed `vieejt` via `SendInput` scan codes into both `Shortcut` and `Text` boxes: both rendered `việt` (Vietnamese typing in Shortcut list works — 1.1.11).
- Sampled pixels across the input boxes in Light mode (`shortcut-light.png`): `minLum = 27`, `maxLum = 255`, visually confirmed crisp dark-on-light text (1.1.10).

## (g) Smoke Checks

- App launches cleanly (`EasyKey.exe`).
- Tray icon present in taskbar overflow (`EasyKey EasyKey: typing English and Vietnamese`).
- Settings window (`EasyKeySettingsWindow`) opens and closes cleanly.
- Shortcut list (`Shortcut list`) opens and closes with no crash (`EasyKey` process remains alive).
- Typing `vieejt ` in Notepad immediately after produces `việt`.

## Restore

- Restored `HKCU\SOFTWARE\EasyKey` to its initial values (`vThemeMode = 0x2`, `vAllowConsonantZFWJ` deleted).
- Verified `TestOnlyRigAdmitInjected` is **ABSENT** (`reg query HKCU\SOFTWARE\EasyKey /v TestOnlyRigAdmitInjected` -> not found).
- Verified no `EasyKey` process is running and no `DariusQA*` scheduled tasks remain.
