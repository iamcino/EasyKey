# EasyKey deep audit - independent verification (Darius)

- Branch / Commit verified: `master` at `6709317` (worktree `C:\projects\easykey-aaa\darius-audit`, branch `darius/qa-audit`; differs from audit pin `1ebda01` only in `.github/workflows/msbuild.yml`)
- Inputs reviewed: `debate/shen-deep-audit.md`, `debate/viktor-audit-rebuttal.md`, `debate/darius-audit-brief.md`
- Tooling used on this seat: LLVM-MinGW `clang++ 23.1.6` (`-std=c++23`) for engine CMake test build (`12/14` CTest targets built and passed; Windows-SDK-only `UpdateSignatureTests` and `HttpBodyTests` did not build under mingw) and standalone engine repro driver `audit_repro.exe`.

## Summary verdict table

| Item | Severity | Verdict | Summary |
|---|---|---|---|
| (a) A3-1 | P1 | CONFIRMED (restore-on-Esc path only) | `a` + `s` + 31 `b` + `Esc` emits `code=1` (`vWillProcess`), `backspaceCount=32`, `newCharCount=32`. Hook skips backspaces (`EasyKey.cpp:2845` checks `< MAX_BUFF`) and still sends all 32 replacement chars (`2855` checks `<= MAX_BUFF`, `2853` clipboard unconditional). `checkGrammar` returns early at `_index >= MAX_BUFF`. Contrived/long 32-char token only. |
| (b) A5-1 | P1 | CONFIRMED | Script focus move within 150 ms in the same browser tab sets `suppressContinuousTyping=true` (`EasyKey.cpp:1457-1466`), writes `_lastFocusKey = currentKey` at `1468`, and returns at `1469-1470` before probing. Subsequent same-key focus events return at `1420`; keystrokes stay in `PW_NORMAL` and feed the engine. |
| (c) A10-2 | P1 | CONFIRMED | Engine `a`, `s`, `s` under Shift+CapsLock (`capsStatus=0` via XOR at `EasyKey.cpp:2797`) emits `vRestore` (`code=3`, `backspaceCount=1`, `newCharCount=1`, `charData[0]=KEY_A`). Step-by-step send at `2861` ORs `MASK_CAPITAL || MASK_SHIFT`, retyping uppercase `S` (`aS` instead of `as`). Clipboard path at `1993` shares the identical OR bug. |
| (d) A10-3 | P1 | REFUTED | In the Vietnamese keydown `else if` chain (`EasyKey.cpp:2799-2870`), `else if (!packetMayBeInjected())` at `2816` resets session and returns `CallNextHookEx` at `2824`, ahead of `else if (pData->code == vReplaceMaro)` at `2867`. `handleMacro()` cannot run with Ctrl, Alt, or Win held at either `2868` or `2783`. |
| (e) A2-2 | P2 | CONFIRMED | `SendBackspace` (`EasyKey.cpp:1908-1919`) calls `_syncKey.back()` and `_syncKey.pop_back()` without an emptiness check when `IS_DOUBLE_CODE(vCodeTable)` (code tables 2 or 3). Reachable on English-mode macros (`2774-2787`) and Vietnamese mode after mouse-click `_syncKey.clear()` (`2948`). UB read + `_Mylast` underflow in Release, abort in Debug. |
| (f) A8-1 | P1 | CONFIRMED | `tools/signing/sign.ps1:38` passes `/p $env:EASYKEY_SIGN_PFX_PASSWORD` on `signtool.exe` argv (`line 49`) in both GitHub (`msbuild.yml:214`) and GitLab (`release-gitlab.ps1` via `.gitlab-ci.yml:80`) release jobs. |

---

## (a) A3-1: restore-on-Esc packet with `backspaceCount == MAX_BUFF` (32) - CONFIRMED

### Engine reproduction (`audit_repro.exe`)
Linked `Engine.cpp` and companion engine objects with `clang++ 23.1.6 -std=c++23` and drove `vKeyHandleEvent` with app defaults (`language=1`, `inputType=0` Telex, `checkSpelling=1`, `restoreIfWrongSpelling=1`, `restoreOnEscape=1`):

```text
=== A3-1: restore-on-Esc ===
a + s + 30*b + Esc -> code=1 backspaceCount=31 newCharCount=32 canSelect=1 hookLoopRuns=1
a + s + 31*b + Esc -> code=1 backspaceCount=32 newCharCount=32 canSelect=0 hookLoopRuns=0
a + s + 32*b + Esc -> code=0 backspaceCount=0 newCharCount=0 canSelect=0 hookLoopRuns=0

=== A3-1: checkGrammar with 32 chars + backspace ===
u + o + w + 29*b + Backspace -> code=0 backspaceCount=0 newCharCount=0
```

- Why `31*b` hits `32`: `a` + `s` produces `á` (`TypingWord` differs from `KeyStates`), and 31 `b`s bring `_index` to `32` (`MAX_BUFF`) with `_longWordHelper` still empty. `restoreRawKeys()` (`Sources/EasyKey/engine/Engine.cpp:1613-1634`) sets `hCode = vWillProcess` (`1`), `hBPC = _index` (`32`), `hNCC = _stateIndex` (`32`). One more `b` (`32*b`) pushes into `_longWordHelper`, causing `restoreRawKeys()` to return `false` (`code=0`).
- `checkGrammar` (`Sources/EasyKey/engine/Engine.cpp:549`) returns immediately when `_index >= MAX_BUFF`, and backspace decrements `_index` before `checkGrammar` runs, so `checkGrammar` does not emit `backspaceCount == 32`.

### Hook behavior (`Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp`)
When `pData->code == vWillProcess` with `backspaceCount == 32` and `newCharCount == 32`:
1. Autocomplete fix (`2828-2842`):
   - Chromium path (`2836`): `canSelectForBackspaces(32, 32)` (`Sources/EasyKey/app-core/PacketDelivery.h:34-36`) returns `false` (`32 < 32` is false), so `Shift+Left` is not sent.
   - Non-Chromium path (`2839-2840`): `SendEmptyCharacter()` sends `U+202F`, and `pData->backspaceCount++` increments `backspaceCount` from `32` to `33`.
2. Backspace loop (`2845-2849`): `if (pData->backspaceCount > 0 && pData->backspaceCount < MAX_BUFF)` evaluates `32 < 32` (or `33 < 32`) as `false`. **Zero backspaces are sent.**
3. Replacement text (`2852-2860`):
   - Step-by-step default (`vSendKeyStepByStep == 1`): `if (pData->newCharCount > 0 && pData->newCharCount <= MAX_BUFF)` (`2855`) evaluates `32 <= 32` as `true`, so all 32 replacement characters (`as` + 31 `b`s) are sent, leaving the original 32-char word followed by the 32-char replacement (64 chars total, plus `U+202F` on non-Chromium).
   - Clipboard path (`!vSendKeyStepByStep`): `SendNewCharString()` (`2853`) sends all 32 characters unconditionally.

### Reachability
Reachable only on contrived or unusually long 32-letter continuous tokens (e.g. a 32-character identifier or test input with a Telex/VNI vowel mark followed immediately by `Esc`), not in normal Vietnamese prose.

---

## (b) A5-1: continuous-typing suppression leaves password field unprobed - CONFIRMED

### Code trace (`Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp`)
Assume user is typing printable characters in a normal web input `F1` (`currentKey = {hwnd=H, pid=P, idObject=O1, idChild=C1}`, `_passwordStateWord = PW_NORMAL`):
1. At `t0`, user types a printable key without Ctrl/Alt/Win. In `keyboardHookProcess` (`2541-2545`):
   - `_lastCharKeyTick = t0`
   - `_lastCharFocusKey = _lastFocusKey` (`hwnd=H, pid=P`)
   - `clearNavigationSignal()` clears any navigation signal.
2. Within `PW_TYPING_SUPPRESS_MS` (`150` ms, line `756`), page script moves focus to a password field `F2` in the same browser tab/host window `H` (`idObject=O2, idChild=C2` where `(O2, C2) != (O1, C1)`).
3. `winEventProcCallback` (`2959-2962`) calls `updatePasswordFieldState(H, O2, C2, false)` (`isForegroundChange = false`):
   - `1413-1419`: `focusedControl = getFocusedControlHandle(H)` -> `H`; `currentKey = {H, P, O2, C2}`.
   - `1420`: `!isForegroundChange && currentKey == _lastFocusKey` is `false` (because `O2, C2 != O1, C1`).
   - `1423`: `isWin32PasswordField(H)` is `false` (web content host widget, not Win32 `ES_PASSWORD`).
   - `1438-1439`: `isWebCtx = isWebInputContextForKey(currentKey)` is `true`.
   - `1444-1445`: `passwordFocusReturnsToTypingField(...)` is `false` (state is `PW_NORMAL`, not `PW_PENDING`).
   - `1457-1466`: `sameHostWindow` compares only `hwnd` and `pid` (`focusedControl == _lastCharFocusKey.hwnd && pid == _lastCharFocusKey.pid`), NOT `idObject` or `idChild`, so `sameHostWindow` is `true`. Since `!isForegroundChange`, `!hasFreshNavigationSignal(nowTick)`, `isWebCtx`, and `(nowTick - _lastCharKeyTick) < 150` are all `true`, `suppressContinuousTyping` is `true`.
   - `1468`: `_lastFocusKey = currentKey` stores `{H, P, O2, C2}` into `_lastFocusKey`.
   - `1469-1470`: `if (suppressContinuousTyping) return;` returns before `schedulePasswordProbeIfNeeded` (`1476`). `_passwordStateWord` stays `PW_NORMAL`.

### Later events
- Repeat `EVENT_OBJECT_FOCUS` events for `F2` (`{H, P, O2, C2}`): hit line `1420` (`!isForegroundChange && currentKey == _lastFocusKey`) and return immediately, even after 150 ms.
- Keystrokes typed into `F2`: `_passwordStateWord` remains `PW_NORMAL`, so keys pass through the Vietnamese engine and printable keys keep refreshing `_lastCharKeyTick` and `_lastCharFocusKey` (`2542-2544`).
- Navigation keys (`Tab`/`Enter`/arrows) call `recordNavigationSignal(nowTick)` (`2540`), which does not schedule a probe by itself if focus remains on `{H, P, O2, C2}` (line `1420` still short-circuits).
- Only a foreground change (`isForegroundChange = true` bypassing `1420`), a `WM_LBUTTONUP` on a known web-content widget (`scheduleMouseUpReprobeIfNeeded` at `1358-1386`, which bypasses `1420`), or a focus event for a *different* `PasswordFocusKey` (after the 150 ms window or with a fresh navigation signal) will schedule a probe. For the script-focus-then-type flow, `F2` stays unprobed (`PW_NORMAL`) for that stay.

---

## (c) A10-2: `a-s-s` restore under Shift+CapsLock - CONFIRMED

### Engine trace (`audit_repro.exe`)
Under Shift+CapsLock, both `MASK_SHIFT` and `MASK_CAPITAL` are set in `_flag`.
- `EasyKey.cpp:2797` computes `capsStatus` as:
  `(_flag & MASK_SHIFT && _flag & MASK_CAPITAL) ? 0 : (_flag & MASK_SHIFT ? 1 : (_flag & MASK_CAPITAL ? 2 : 0))` -> `0` (XOR).
- `Engine.cpp:1727` sets `_isCaps = (capsStatus == 1 || capsStatus == 2)` -> `false`.
- Feeding `a`, `s`, `s` with `capsStatus=0` produced:

```text
=== A10-2: a, s, s under Shift+CapsLock (capsStatus=0) ===
3rd key (s) -> code=3 (vRestore=3) backspaceCount=1 newCharCount=1 charData[0]=0x41 (KEY_A=0x41, CAPS_MASK=0x10000)
```

### Hook send and exact wrong-case outcome
- Step-by-step path (`EasyKey.cpp:2860-2862`, default `vSendKeyStepByStep == 1`):
  Deletes 1 character (`á`), sends `charData[0]` (`0x41` = lowercase `a`), then executes:
  `SendKeyCode(_keycode | ((_flag & MASK_CAPITAL) || (_flag & MASK_SHIFT) ? CAPS_MASK : 0));`
  Because this uses OR (`||`) instead of XOR, `CAPS_MASK` (`0x10000`) is applied to `_keycode` (`KEY_S`), sending uppercase `'S'`. **Exact wrong-case outcome: `aS` instead of `as`.**
- Clipboard path (`EasyKey.cpp:1993`, when `vSendKeyStepByStep == 0`):
  `_newCharString[_j++] = keyCodeToCharacter(_keycode | ((_flag & MASK_SHIFT) || (_flag & MASK_CAPITAL) ? CAPS_MASK : 0));`
  Uses the identical OR expression and **shares the exact same `aS` wrong-case outcome**.

---

## (d) A10-3: Vietnamese macro call guard - REFUTED

### Full Vietnamese keydown chain (`Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:2791-2872`)
In `keyboardHookProcess`, for `vLanguage != 0` and `(wParam == WM_KEYDOWN || wParam == WM_SYSKEYDOWN)`:
1. `2793-2798`: `vKeyHandleEvent(...)` runs.
2. `2799`: `if (pData->code == vDoNothing)` -> handles `_syncKey` and returns `CallNextHookEx(...)` at `2815`.
3. `2816`: `else if (!packetMayBeInjected())` -> calls `startNewSession()` (`2821`), clears `_syncKey` if `IS_DOUBLE_CODE(vCodeTable)` (`2822-2823`), and returns `CallNextHookEx(...)` at `2824`.
4. `2825`: `else if (pData->code == vWillProcess || pData->code == vRestore || pData->code == vRestoreAndStartNewSession)` -> injects backspaces and replacement characters.
5. `2867`: `else if (pData->code == vReplaceMaro)` -> calls `handleMacro()` (`2868`).

`packetMayBeInjected()` (`2089-2091`) calls `canInjectPacket((_flag & MASK_CONTROL) != 0, (_flag & MASK_ALT) != 0, (_flag & MASK_WIN) != 0)` (`PacketDelivery.h:25-27`), which returns `false` whenever Ctrl, Alt, or Win is held. Because `2816` and `2867` are in the same `if / else if` chain, `2867` is unreachable when Ctrl, Alt, or Win is held. The only other `handleMacro()` call site is English mode at `2782`, which checks `if (pData->code == vReplaceMaro && packetMayBeInjected())`.

**Verdict: REFUTED.** `handleMacro()` can never run with Ctrl, Alt, or Win held.

---

## (e) A2-2: `SendBackspace` unguarded `_syncKey.back()` - CONFIRMED

### Reachability
`SendBackspace` (`Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.cpp:1908-1919`) runs:
```cpp
if (IS_DOUBLE_CODE(vCodeTable)) { //VNI or Unicode Compound
    if (_syncKey.back() > 1) {
        SendInput(2, backspaceEvent, sizeof(INPUT));
    }
    _syncKey.pop_back();
}
```
`IS_DOUBLE_CODE(code)` (`Sources/EasyKey/engine/DataType.h:155`) is `(code == 2 || code == 3)` (VNI Windows or Unicode Compound).

1. **Path 1 (English-mode macro, `EasyKey.cpp:2774-2787`)**: When `vLanguage == 0`, `vUseMacro == 1`, `vUseMacroInEnglishMode == 1`, and `vCodeTable` is `2` or `3`, typing normal English keys does not push anything to `_syncKey`. When a macro triggers (`pData->code == vReplaceMaro`), `handleMacro()` (`2093-2105`) loops `SendBackspace()` `pData->backspaceCount` times. If `vFixRecommendBrowser == 0`, `_syncKey` is empty on the 1st `SendBackspace()`. If `vFixRecommendBrowser == 1`, `SendEmptyCharacter()` (`2096`) pushes 1 entry and increments `pData->backspaceCount++` (`2097`), so the 1st `SendBackspace()` empties `_syncKey` and the 2nd (and subsequent) `SendBackspace()` calls execute on an empty `_syncKey`.
2. **Path 2 (Vietnamese mode after mouse click, `EasyKey.cpp:2946-2949`)**: `mouseHookProcess` calls `vKeyHandleEvent(vKeyEvent::Mouse, vKeyEventState::MouseDown, ...)` and unconditionally calls `_syncKey.clear()` (`2948`) when `IS_DOUBLE_CODE(vCodeTable)`. If `MouseDown` leaves an active engine word (e.g., `restoreIfWrongSpelling` / `mixedFixLast` producing `vRestore`, which `mouseHookProcess` does not consume or reset), `_syncKey` is empty while the engine buffer is non-empty.

### Failure mode and cheapest guard shape
- **Failure mode**: Undefined behavior on an empty `std::vector<Uint8>`. In Debug builds (`_ITERATOR_DEBUG_LEVEL=2`), `_STL_VERIFY` aborts/crashes immediately on `_syncKey.back()` / `pop_back()`. In Release builds (`_ITERATOR_DEBUG_LEVEL=0`), `_syncKey.back()` performs an out-of-bounds read before `_Myfirst` (and if `> 1`, sends an extra backspace), and `_syncKey.pop_back()` decrements `_Mylast` below `_Myfirst`, corrupting vector size (`SIZE_MAX` underflow) and risking heap corruption or crash on later operations.
- **Cheapest guard shape**: Mirror the existing guard at `EasyKey.cpp:2804` inside `SendBackspace()` (`1910`):
  ```cpp
  if (IS_DOUBLE_CODE(vCodeTable) && !_syncKey.empty()) {
  ```

---

## (f) A8-1: PFX password on `signtool` command line - CONFIRMED

`tools/signing/sign.ps1:38` constructs `$certArgs = @('/f', $PfxPath, '/p', $env:EASYKEY_SIGN_PFX_PASSWORD)` and passes it to `& $signtool sign ... @certArgs $Path` at line `49`, exposing the PFX password in `signtool.exe`'s process command line (`argv`) on both release pipelines (`.github/workflows/msbuild.yml:214` and `.gitlab-ci.yml:80` via `tools/release-gitlab.ps1`). On the GitHub hosted `windows-latest` runner, the job runs in an ephemeral single-tenant VM where `EASYKEY_SIGN_PFX_PASSWORD` is already in that step's environment, so `/p` is a process-list leak within the job (not covered by log masking if a process snapshot is taken). On the self-hosted GitLab runner (`Garen-PC` in `C:\GitLab-Runner\config.toml`, `executor = "shell"`, `shell = "powershell"`, `concurrent = 1`), jobs do not overlap concurrently so another project's CI job cannot inspect the command line at the same time, but any local `SYSTEM` or Administrator process on the persistent host can read `signtool.exe`'s command line and the temporary `%TEMP%\easykey-<job>.pfx` file during the signing window.
