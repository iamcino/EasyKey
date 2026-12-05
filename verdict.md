# QA Gate Report — EasyKey PR #128 (H1 exec-handle fix)

- **Target repo:** `C:\projects\easykey-aaa\repo` (`iamcino/EasyKey`)
- **Branch / Head:** `garen/h1-exec-handle` @ `fa7dd5797e823369b8901bddef87dfbcc2ba48a4` (base `master` @ `4301e65e742e036079a6e8861d8b7d195bf7d752`)
- **Worktree:** `C:\projects\easykey-aaa\lux-pr128`
- **QA Gate:** Lux (`claim 20261205T121814-b491b2`)
- **Date:** 2026-12-05

---

## Build & Unit Test Baseline

| Check | Result | Evidence |
|---|---|---|
| CMake test build | **PASS** | `cmake -S Sources/EasyKey/tests -B build-tests -G "Visual Studio 17 2022" -A x64` + `cmake --build build-tests --config Release` exited `0`. |
| CTest suite | **PASS (16/16)** | `ctest --test-dir build-tests -C Release --output-on-failure` -> `100% tests passed out of 16` (182.65 sec): `EngineTests`, `EngineStateTests`, `PacketDeliveryTests`, `OwnWindowInputTests`, `CandidateScoreTests`, `PasswordFocusTests`, `AutostartPlanTests`, `MixedContextTests`, `PendingRaceTests`, `HeldKeyQueueTests`, `HeldKeyAdmitTests`, `EntryVkReadTests`, `Residual1TimeoutFlushTests`, `UpdateSignatureTests`, `UpdateCleanupTests`, `HttpBodyTests`. |
| Verbose PR #128 tests | **PASS** | `ctest -R "AutostartPlanTests\|UpdateSignatureTests" -C Release -V`: `AutostartPlanTests: all passed`; `UpdateSignatureTests`: `25/25 updater signature tests passed`. |
| Release app build | **PASS** | VS 18 MSBuild (`v145`) on `Sources\EasyKey\win32\EasyKey\EasyKey.sln` (`/p:Configuration=Release /p:Platform=x64 /m`): `Build succeeded. 0 Warning(s), 0 Error(s)` -> `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe`. |

---

## Gate Criteria

### 1. Race window — **PASS**
- **Unit evidence (`Sources/EasyKey/tests/UpdateSignatureTests.cpp:111-146`):**
  - Opens staged copy with `GENERIC_READ | GENERIC_WRITE | DELETE` and `FILE_SHARE_READ` (`UpdateSignatureTests.cpp:111-112`), matching `install()`.
  - Verifies signature with held handle (`verifyUpdateSignature`, `UpdateSignatureTests.cpp:115`).
  - Asserts `CreateFileW(..., GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, ...)` fails (`UpdateSignatureTests.cpp:117-119`), `DeleteFileW` fails (`:121`), `MoveFileExW` fails (`:123`), and `CreateFileW(..., GENERIC_WRITE | DELETE, ...)` fails (`:125-127`).
  - Renames via `SetFileInformationByHandle(held, FileRenameInfo, ...)` (`:140-141`) and re-verifies (`:145`).
  - Observed in `UpdateSignatureTests.exe`: `25/25 updater signature tests passed`.
- **Production path (`Sources/EasyKey/win32/EasyKey/EasyKey/Updater.cpp`):**
  - `install()` opens `newPath` with `GENERIC_READ | GENERIC_WRITE | DELETE, FILE_SHARE_READ, NULL, CREATE_NEW` (`Updater.cpp:241-242`), verifies with `verifyUpdateSignature(newPath, file, pin, pinSize)` (`:253`), renames via `SetFileInformationByHandle(file, FileRenameInfo, ...)` (`:269`), and transfers ownership to `heldFile` (`job->installedFile`) (`:280`).
  - `finishJob()` passes `job->installedFile` to `Updater::restartAs(job->path, job->installedFile)` (`Updater.cpp:451`) and clears `job->installedFile = INVALID_HANDLE_VALUE` (`:452`).
  - `Updater::restartAs()` calls `CreateProcess(path.c_str(), ...)` (`Updater.cpp:347`) while `heldFile` is open, and closes `heldFile` at `Updater.cpp:349` only after `CreateProcess` returns.

### 2. Runas window — **PASS**
- **Unit evidence (`Sources/EasyKey/tests/UpdateSignatureTests.cpp:165-177` & `Sources/EasyKey/win32/EasyKey/EasyKey/UpdateSignature.cpp:175-188`):**
  - `openVerifiedImage()` opens `path` with `GENERIC_READ, FILE_SHARE_READ` (`UpdateSignature.cpp:178-179`), runs `verifyUpdateSignature(path, file, pinnedDer, pinnedSize)` (`:182`), closes and returns `false` on failure (`:183-184`), and transfers the open handle via `heldFile = file` on success (`:186-187`).
  - `UpdateSignatureTests.cpp:167-177` verifies `openVerifiedImage` returns a valid handle, `MoveFileExW` fails while `verified` is held (`:171`), and `MoveFileExW` succeeds after `CloseHandle(verified)` (`:175`).
- **Production path (`Sources/EasyKey/win32/EasyKey/EasyKey/Updater.cpp:369-391`, `main.cpp:33-41`, `SettingsWindow.cpp:1476-1485`, `AppDelegate.cpp:286-291`):**
  - `Updater::launchElevatedVerified()` loads the pinned cert (`Updater.cpp:372`), calls `openVerifiedImage(path, pin, pinSize, heldFile)` (`:376`), runs `ShellExecuteEx(&info)` with `SEE_MASK_NOCLOSEPROCESS` and `lpVerb = L"runas"` (`:378-386`) while `heldFile` is open, and closes `heldFile` at `:387` after `ShellExecuteEx` returns.
  - On verification failure, `main.cpp:36-40` shows a `MessageBoxW` warning and falls through unelevated; `SettingsWindow.cpp:1480-1484` shows a notice and stays running without calling `PostQuitMessage(0)`.
  - Move-to-folder restart (`AppDelegate.cpp:287`) uses `Updater::restartAsVerified(target)` (`Updater.cpp:357-367`), which calls `openVerifiedImage` and passes `heldFile` to `restartAs()`.

### 3. S3-B migration — **PARTIAL (Unit/Code/Unelevated PASS; Elevated Task & Signed UAC NOT RUN — Environment Blocked)**
- **Unit & code inspection (PASS):**
  - `AutostartPlan.h:26-28`: `autostartPlan(bool runWithWindows)` returns `{runWithWindows, true}`.
  - `AutostartPlanTests.cpp:30-36`: `AutostartPlanTests: all passed` (verifies `deleteAdminTask` is always `true` and `runValue` tracks `runWithWindows`).
  - `EasyKeyHelper.cpp`: `registerAdminTask` has been removed; `registerRunOnStartup()` (`EasyKeyHelper.cpp:140-149`) calls `setRunValue(plan.runValue)` and `deleteAdminTask()` when `plan.deleteAdminTask` is true.
- **Unelevated runtime check (PASS):**
  - Launched `C:\projects\easykey-aaa\lux-pr128\Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe` (PID 5340, Session 2, `IsAdmin=False`).
  - Observed `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\EasyKey` updated to `"C:\projects\easykey-aaa\lux-pr128\Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe"`, and `schtasks /query /tn EasyKey` returned `ERROR: The system cannot find the file specified.`
- **Elevated task creation & signed UAC prompt (NOT RUN — Environment Blocked):**
  - Running `schtasks /create /tn EasyKey /tr "..." /sc onlogon /rl highest /f` in this runner failed with `ERROR: Access is denied.` because the runner session is unelevated (`IsAdmin=False`).
  - Additionally, the locally built `Release\EasyKey.exe` is unsigned, so `vRunAsAdmin=1` would fail `openVerifiedImage()` against the pinned EasyKey certificate rather than triggering a signed UAC elevation prompt.

### 4. Handle hygiene — **PASS**
- **`install()` (`Updater.cpp:222-282`) & `FileGuard` (`Updater.cpp:209-220`):**
  - `heldFile` is initialized to `INVALID_HANDLE_VALUE` (`:223`).
  - `BCryptGenRandom` failure (`:228-229`) returns `INSTALL_FAILED` before any handle is opened.
  - `CreateFile` failure (`:243-244`) returns `INSTALL_FAILED` (`~FileGuard` sees `INVALID_HANDLE_VALUE`).
  - `!saved || !pinned || !verifyUpdateSignature(...)` (`:253-258`): calls `guard.release()`, `CloseHandle(file)` once, `DeleteFile`, and returns.
  - `!swapped` (`:273-278`): calls `guard.release()`, `CloseHandle(file)` once, `DeleteFile`, and returns.
  - Success (`:280-281`): `heldFile = guard.release(); return DOWNLOAD_OK;` transfers ownership once; `~FileGuard` sees `INVALID_HANDLE_VALUE`.
- **`Job` (`Updater.cpp:174-189`) & `finishJob()` (`Updater.cpp:393-455`):**
  - `Job::installedFile` defaults to `INVALID_HANDLE_VALUE` (`:184`).
  - `~Job()` (`:185-188`) closes `installedFile` only if `installedFile != INVALID_HANDLE_VALUE`.
  - `finishJob()` passes `job->installedFile` to `Updater::restartAs()` (`:451`) and immediately sets `job->installedFile = INVALID_HANDLE_VALUE` (`:452`) before `delete job` (`:454`).
- **`Updater::restartAs()` (`Updater.cpp:338-355`):**
  - Closes `heldFile` unconditionally once at `:348-349` (`if (heldFile != INVALID_HANDLE_VALUE) CloseHandle(heldFile);`) after `CreateProcess`, regardless of whether `CreateProcess` succeeded or failed.

### 5. No regression — **PARTIAL (Build & Tests PASS; Typing Smoke NOT RUN — Environment Blocked)**
- **CTest & Build (PASS):** `ctest` passed `16/16`; `EasyKey.sln` (`Release|x64`) built with `0 Warning(s), 0 Error(s)`.
- **Typing smoke (`tieengs -> tiếng` in Notepad) (NOT RUN — Environment Blocked):**
  - Attempted in Session 2 with the newly built `EasyKey.exe` (PID 5340) running, launching `notepad.exe` and sending `T, I, E, E, N, G, S` via Win32 `SendInput`.
  - `GetForegroundWindow()` returned `NULL` (`FG=` empty) and `Get-Process Notepad` reported `MainWindowHandle = 0` (`Notepads=6012:0: 15660:0: 16420:0:`), indicating a non-interactive/locked desktop session where `SendInput` cannot target a foreground Notepad window.

---

## Overall Verdict

**PASS (with environment-blocked interactive/elevated checks recorded as NOT RUN)**

All runnable checks—CMake test build, `ctest` (`16/16`), `UpdateSignatureTests` (`25/25`), `AutostartPlanTests`, `Release|x64` MSBuild (`0 Warning(s), 0 Error(s)`), code inspection of `install()` / `Job` / `restartAs()` / `launchElevatedVerified()` / `restartAsVerified()` / `registerRunOnStartup()`, and unelevated `HKCU\...\Run` verification—**PASSED** with zero defects. Elevated `schtasks /create ... /rl highest` migration, signed UAC relaunch verification, and interactive Notepad typing smoke (`tieengs -> tiếng`) could not run in this unelevated/non-interactive runner session and are reported as **NOT RUN**.
