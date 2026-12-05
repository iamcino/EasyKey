# EasyKey audit fix Package B - QA (Darius)

- PR: #114 on branch `garen/audit-password-probe` (commits `e6b21e9` test, `b8913d1` fix, base `6709317`)
- QA branch: `darius/qa-audit-pkgb`
- Fix covered: `A5-1` (from `darius-audit-qa.md`)

## Summary verdict table

| Item | Verdict | Notes |
|---|---|---|
| (a) Red/green + A5-1 trace | PASS | Red at `e6b21e9` fails compile (`passwordSuppressProbeForTyping`, `kPasswordTypingSuppressMs` undeclared). Green at `b8913d1`: `PasswordFocusTests` `38/38`, `PendingRaceTests` `32/32`, `HeldKeyQueueTests` `36/36`, `HeldKeyAdmitTests` `25/25`. Script move to a different control (`idObject`/`idChild` differs) now falls through to `schedulePasswordProbeIfNeeded`. |
| (b) Omnibox regression | PASS | `passwordFocusReturnsToTypingField` (`EasyKey.cpp:1444-1456`) still runs above suppression. Same-control churn still suppresses. Keys typed while the new probe is `PW_PENDING` are held (`EasyKey.cpp:2561-2566`) and flush on not-password. |
| (c) Edge cases | PASS | `_lastCharFocusKey.hwnd == NULL` never suppresses (`1459`). Foreground change and fresh navigation always probe. Boundary: `149` ms suppresses, `150` ms probes (`kPasswordTypingSuppressMs = 150`). |
| (d) Diff audit | PASS | Only `PasswordState.h/.cpp`, `EasyKey.cpp`, and `PasswordFocusTests.cpp` changed. `PW_TYPING_SUPPRESS_MS` fully replaced by `kPasswordTypingSuppressMs` (zero remaining occurrences). |
| (e) Live smoke | NOT REPRODUCED (blocked on seat) | Automated `SendInput` GUI smoke is blocked on this seat (`GetForegroundWindow()` returns `0`, `FgHWND=0`, as observed in Package A); covered by unit tests and code trace. |

Overall gate verdict: **PASS (code, unit tests, and diff verified; live GUI smoke blocked on this seat by `FgHWND=0`)**.

---

## (a) Red/green and A5-1 trace - PASS

- **Red (`e6b21e9`)**: `PasswordFocusTests` failed to compile with 9 errors (`use of undeclared identifier 'passwordSuppressProbeForTyping'` and `'kPasswordTypingSuppressMs'`).
- **Green (`b8913d1`)**: Built and ran with `clang++ 23.1.6 -std=c++23`:
  - `PasswordFocusTests`: `38/38 password focus tests passed`
  - `PendingRaceTests`: `PendingRaceTests: 32/32 passed`
  - `HeldKeyQueueTests`: `HeldKeyQueueTests: 36/36 passed`
  - `HeldKeyAdmitTests`: `HeldKeyAdmitTests: 25/25 passed`
- **A5-1 trace**: In `updatePasswordFieldState` (`Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:1459-1462`), `sameControlAsLastChar` is `(_lastCharFocusKey.hwnd != NULL && currentKey == _lastCharFocusKey)`, which compares all four `PasswordFocusKey` fields (`hwnd`, `pid`, `idObject`, `idChild`). A script focus move within 150 ms to a different control (`idObject` or `idChild` differs) sets `sameControlAsLastChar = false`, `passwordSuppressProbeForTyping(...)` returns `false`, and execution falls through to `schedulePasswordProbeIfNeeded(currentKey, true)` at `1472`. Same-control churn (`currentKey == _lastCharFocusKey`) still suppresses.

## (b) Omnibox regression - PASS

- `passwordFocusReturnsToTypingField` (`EasyKey.cpp:1444-1456`) executes before the suppression block (`1459`), so the Chromium address-bar round-trip fast path is unchanged.
- Same-field churn with the same full `PasswordFocusKey` short-circuits at `1420` (or suppresses at `1461-1466` if returning to `_lastCharFocusKey` within 150 ms).
- When `schedulePasswordProbeIfNeeded` transitions `_passwordStateWord` to `PW_PENDING`, `keyboardHookProcess` (`2561-2566`) admits keys into `s_heldKeys` (`HeldAdmit::Hold`) and flushes them through the engine on a confirmed not-password answer.

## (c) Edge cases - PASS

Verified in `Sources/EasyKey/app-core/PasswordState.cpp:95-101`, `EasyKey.cpp:1459`, and `PasswordFocusTests.cpp:155-172`:
- `_lastCharFocusKey.hwnd == NULL`: `sameControlAsLastChar` is `false` -> never suppresses.
- `foregroundChange == true` or `freshNavigation == true`: `passwordSuppressProbeForTyping` returns `false` -> always probes.
- `kPasswordTypingSuppressMs = 150`: `now - lastCharTick == 149` returns `true` (suppresses); `now - lastCharTick == 150` returns `false` (probes); `lastCharTick == 0` or `now < lastCharTick` returns `false`.

## (d) Diff audit - PASS

`git diff --stat 6709317..b8913d1`:
- `Sources/EasyKey/app-core/PasswordState.cpp` (+8)
- `Sources/EasyKey/app-core/PasswordState.h` (+14)
- `Sources/EasyKey/tests/PasswordFocusTests.cpp` (+23)
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp` (+7/-11)

`PW_TYPING_SUPPRESS_MS` has zero remaining occurrences in the codebase and is replaced by `kPasswordTypingSuppressMs`.

## (e) Live smoke - NOT REPRODUCED (blocked on seat)

Automated `SendInput` GUI smoke is blocked on this seat because `GetForegroundWindow()` returns `0` (`FgHWND=0`), as observed during Package A.
