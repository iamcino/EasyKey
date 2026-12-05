# Darius QA Gate Report — EasyKey PR #126 (`garen/password-cold-probe`)

- **Gate Task:** `20261205T081221-444c8f`
- **Target:** PR #126, branch `garen/password-cold-probe` at `50d2ebd` (base `master` `ad32a10`)
- **Reviewer:** Darius (Independent QA Gate)
- **Date:** 2026-12-05
- **Verdict:** **PASS**

---

## 1. Build & Full Test Suite (`50d2ebd`)

Executed in `C:\projects\easykey-aaa\repo`:
- Configure: `cmake -S Sources/EasyKey/tests -B build-tests -A x64` (Windows SDK `10.0.26100.0`) — exited 0
- Build: `cmake --build build-tests --config Release` (15 test targets) — exited 0
- Test: `ctest --test-dir build-tests -C Release --output-on-failure`
  - **15/15** test suites passed (`100% tests passed out of 15`, `0.85 sec`):
    1. `EngineTests` — Passed (`0.08 sec`)
    2. `EngineStateTests` — Passed (`0.03 sec`)
    3. `PacketDeliveryTests` — Passed (`0.02 sec`)
    4. `OwnWindowInputTests` — Passed (`0.02 sec`)
    5. `CandidateScoreTests` — Passed (`0.03 sec`)
    6. `PasswordFocusTests` — Passed (`0.03 sec`; direct run: **53/53** assertions passed)
    7. `MixedContextTests` — Passed (`0.03 sec`)
    8. `PendingRaceTests` — Passed (`0.02 sec`)
    9. `HeldKeyQueueTests` — Passed (`0.02 sec`)
    10. `HeldKeyAdmitTests` — Passed (`0.03 sec`)
    11. `EntryVkReadTests` — Passed (`0.03 sec`)
    12. `Residual1TimeoutFlushTests` — Passed (`0.03 sec`)
    13. `UpdateSignatureTests` — Passed (`0.23 sec`)
    14. `UpdateCleanupTests` — Passed (`0.16 sec`)
    15. `HttpBodyTests` — Passed (`0.03 sec`)

---

## 2. Diff Review Findings (`ad32a10..50d2ebd`)

Changed files:
- `Sources/EasyKey/app-core/PasswordState.h` (+35)
- `Sources/EasyKey/app-core/PasswordState.cpp` (+23)
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp` (+67 / -44)
- `Sources/EasyKey/tests/PasswordFocusTests.cpp` (+51)

### Gate Criterion 1: Suppression-grade stays DOM-id-strict
**PASS**
- `Sources/EasyKey/app-core/PasswordState.cpp:117-125` (`passwordWebContext`):
  `ctx.suppressionGrade = contentWidgetClass || (containerClass && (domObjectId || domChildId));` (after `!acceptedObjectId` early return).
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:781-787` (`webContextForKey`):
  Passes `key.idObject < -12` for `domObjectId` and `key.idChild != CHILDID_SELF && key.idChild != 0` for `domChildId`.
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:1423-1447` (`updatePasswordFieldState`):
  `isWebCtx` uses `webCtx.suppressionGrade` and is passed to `passwordFocusReturnsToTypingField` and `passwordSuppressProbeForTyping`, keeping typing-field comparisons DOM-id-strict.

### Gate Criterion 2: Probe-grade does not widen beyond browser windows
**PASS**
- `Sources/EasyKey/app-core/PasswordState.cpp:120-122`:
  Requires `acceptedObjectId` and `contentWidgetClass || containerClass` (`isKnownWebContentWidgetClass` = `Chrome_RenderWidgetHostHWND` / `MozillaWindowClass`; `isKnownWebBrowserContainerClass` = `Chrome_WidgetWin_1` / `Chrome_WidgetWin_0`). Non-browser windows have both false, so `probeGrade` is false.
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:1296` (`schedulePasswordProbeIfNeeded`) and `:1456` (`updatePasswordFieldState`) gate probing on `webCtx.probeGrade`.
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:1355` (`scheduleMouseUpReprobeIfNeeded`) bounds mouse-up reprobing to `isKnownWebContentWidgetClass(hClicked) || isKnownWebBrowserContainerClass(hClicked)`.

### Gate Criterion 3: Worker publishes a result after attempt 2 in every path
**PASS**
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:978-1015` (`passwordProbeWorkerProc`):
  The `for (int attempt = 0; attempt < 2; attempt++)` loop breaks on generation mismatch, `PasswordProbeOutcome::Password`, `PasswordProbeOutcome::NotPassword`, or stop-event signaling during the retry wait (`PW_PROBE_COLD_RETRY_DELAY_MS` = 30 ms for `RetryColdTree`, `PW_PROBE_RETRY_DELAY_MS` = 10 ms for `RetryError`), and exits naturally after `attempt == 1` if neither `Password` nor `NotPassword` was reached. Every path exits the loop directly into `applyPasswordProbeResultFromWorker(gen, isPass, passSource);` at `EasyKey.cpp:1015`.
- `Sources/EasyKey/app-core/PasswordState.cpp:127-138` (`passwordProbeOutcome`):
  Returns `RetryColdTree` only when `uiaOk && uiaFocusedWindowLevel` (with `!msaaOk` or `!targetDomIds`) or `msaaOk && !targetDomIds` (with `!uiaOk`); element-level UIA answers and DOM-child MSAA answers resolve to `NotPassword` (or `Password`).

### Gate Criterion 4: Same-key early return still applies to non-probe-grade events
**PASS**
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:1402-1403`:
  `if (!isForegroundChange && currentKey == _lastFocusKey && !webCtx.probeGrade) return;`
  Non-probe-grade events (`!webCtx.probeGrade`) with unchanged key and `!isForegroundChange` still return early.

### Gate Criterion 5: No session-reset (dirty) behavior change for not-password answers
**PASS**
- `Sources/EasyKey/app-core/PasswordState.cpp:25-39` (`passwordAfterProbeResult`):
  `t.markDirty = isPassword;` is unchanged; not-password answers do not mark dirty.
- `Sources/EasyKey/app-core/PasswordState.cpp:81-87` (`passwordScheduleMarksDirty`, `passwordFocusLeaveMarksDirty`):
  Unchanged (`previousState == kStatePassword`).

### Gate Criterion 6: Tests
**PASS**
- `Sources/EasyKey/tests/PasswordFocusTests.cpp:174-224` (sections 4-5) cover cold container vs warm container vs content widget vs unaccepted object id vs unrelated window for `passwordWebContext`, and all outcome combinations for `passwordProbeOutcome`.

---

## 3. Conclusion

All gate checks pass with no blocking findings. Verdict: **PASS**.
