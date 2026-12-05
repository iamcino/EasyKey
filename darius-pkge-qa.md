# EasyKey audit item A10-6 - QA (Darius)

- PR: #117 on branch `garen/audit-candidate-score` (commits `5b800fa` test, `395bdfc` fix, base `48188a4`)
- QA branch: `darius/qa-audit-pkge`
- Audit item covered: `A10-6`

## Summary verdict table

| Item | Verdict | Notes |
|---|---|---|
| (a) Red/green | PASS | Red at `5b800fa` fails compile (`error C1083: Cannot open include file: 'CandidateScore.h': No such file or directory` at `CandidateScoreTests.cpp:14`). Green at `395bdfc`: `CandidateScoreTests` passes `12/12`, full `ctest` passes `15/15`. Weights confirmed: foreground `+100`, fullscreen `+30`, known game `+5`, locked `-50`, and `+5` goes to known games (`knownGame == true`). |
| (b) Finder rewire audit | PASS | `GameCandidateFinder.cpp` computes the same four facts (`lastForeground` from `ctx->lastForeground`, `fullscreen` from `>= 90%` monitor area or within `4px` of monitor dimensions, `knownGame = isGameApp(exe)`, `locked = elevated && !ctx->isEasyKeyAdmin`) and calls `candidateScore` (`GameCandidateFinder.cpp:261`). Deduplication, descending sort, top-3 resize, and `getSafeWindowTitle` are untouched. |
| (c) Diff audit | PASS | `git diff --stat 48188a4..395bdfc` touches only `CandidateScore.h` (new), `GameCandidateFinder.cpp`, `CandidateScoreTests.cpp`, `tests/CMakeLists.txt`, `EasyKey.vcxproj`, and `EasyKey.vcxproj.filters`. |
| (d) Live smoke | NOT REPRODUCED (blocked on seat) | `EasyKey.sln` (`Release|x64`) built cleanly to `EasyKey.exe`; interactive tray Game Mode submenu / foreground smoke is blocked on this headless seat (`GetForegroundWindow()` returns `FgHWND=0`). |

Overall gate verdict: **PASS (code, unit tests, Win32 build, and diff verified; live GUI smoke blocked on this seat by `FgHWND=0`)**.

---

## (a) Red/green - PASS

- **Red (`5b800fa`)**: Configured and built `CandidateScoreTests` in a clean worktree (`cmake -S Sources/EasyKey/tests`, MSVC `19.52.37029.0` / MSBuild `18.12.3`). Build failed with:
  `CandidateScoreTests.cpp(14,10): error C1083: Cannot open include file: 'CandidateScore.h': No such file or directory`
- **Green (`395bdfc`)**: Built and ran `CandidateScoreTests` and full `ctest` (`Release` configuration):
  - `CandidateScoreTests.exe`: `CandidateScoreTests: 12/12 passed`
  - `ctest --test-dir build/tests -C Release --output-on-failure`: `100% tests passed out of 15` (`0.76 sec`)
- **Weights and tiebreak direction (`Sources/EasyKey/app-core/CandidateScore.h:21-32`)**:
  - `lastForeground`: `+100`
  - `fullscreen`: `+30`
  - `knownGame`: `+5`
  - `locked`: `-50`
  - Previously `GameCandidateFinder.cpp` awarded `+5` to `!isGameApp(exe)`; `candidateScore` flips the tiebreak so `knownGame == true` receives `+5` and unknown apps receive `0` for that factor (`CandidateScoreTests.cpp:34-40` verifies known game beats unknown at equal weights, and unknown fullscreen gets `30`).

## (b) Finder rewire audit - PASS

Verified in `Sources/EasyKey/win32/EasyKey/EasyKey/GameCandidateFinder.cpp`:
- `lastForeground`: `bool lastForeground = hwnd == ctx->lastForeground;` (`233`).
- `fullscreen`: `fullscreen = winArea >= (monArea * 9 / 10) || (width >= monWidth - 4 && height >= monHeight - 4);` (`258`), using the same `MonitorFromWindow` / `GetMonitorInfoW` / `GetSystemMetrics` fallback (`236-251`).
- `knownGame`: `isGameApp(exe)` passed directly (`261`), covering built-in and saved games (`EasyKey.cpp:536-537`).
- `locked`: `bool locked = elevated && !ctx->isEasyKeyAdmin;` (`231`).
- Scoring call: `int score = candidateScore(lastForeground, fullscreen, isGameApp(exe), locked);` (`261`).
- `findTopCandidates` (`276-311`): deduplication by case-insensitive `exeBaseName` keeping highest score (`284-294`), descending sort by `score` (`297-299`), `maxCount` truncation (`301-303`), and `getSafeWindowTitle` (`306-308`) are all unchanged.

## (c) Diff audit - PASS

`git diff --stat 48188a4..395bdfc`:
- `Sources/EasyKey/app-core/CandidateScore.h` (`+34`)
- `Sources/EasyKey/tests/CMakeLists.txt` (`+4`)
- `Sources/EasyKey/tests/CandidateScoreTests.cpp` (`+54`)
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.vcxproj` (`+4`)
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.vcxproj.filters` (`+6`)
- `Sources/EasyKey/win32/EasyKey/EasyKey/GameCandidateFinder.cpp` (`+5/-11`)

No unrelated files or behavior outside `A10-6` were touched.

## (d) Live smoke - NOT REPRODUCED (blocked on seat)

- Built `Sources/EasyKey/win32/EasyKey/EasyKey.sln` (`Release|x64`) cleanly to `x64\Release\EasyKey.exe`, confirming `GameCandidateFinder.cpp`, `CandidateScore.h`, `EasyKey.vcxproj`, and `EasyKey.vcxproj.filters` compile and link in the Win32 target.
- Interactive GUI tray submenu and foreground-ranking smoke could not be executed on this seat because `GetForegroundWindow()` returns `0` (`FgHWND=0`).
