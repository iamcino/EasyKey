# Darius QA Report — EasyKey C++23 Upgrade PR (`garen/cpp23-upgrade`)

**Verdict: PASS**

- **Reviewer:** Darius (independent QA)
- **PR / Branch:** `garen/cpp23-upgrade` @ `4e489ebd3bf4fdb5d18e04df5e79bc4967ee947a` (base `master` `6bd58b2`)
- **Commits:** `823930d` (`fix: resolve the byte clash with rpcndr ahead of C++17+`), `4e489eb` (`build: raise the codebase to C++23 (MSVC 14.52, toolset v145)`)
- **Report Branch:** `darius/qa-cpp23`

---

## Summary

| Item | Description | Verdict |
|---|---|---|
| (a) | Clean `Release\|x64` MSBuild rebuild with VS2026 (`v145`), `/std:c++23` switch, `EasyKey.exe` size `712192` bytes | **PASS** |
| (b) | Red check at `6bd58b2` (`388` `C2872` byte-ambiguity errors) and clean build at `823930d` with forced `stdcpp23`, `EasyKey.vcxproj` restored | **PASS** |
| (c) | Engine tests: `14/14` at C++23 (default configure) and `14/14` with `-DCMAKE_CXX_STANDARD=14` | **PASS** |
| (d) | Live smoke with branch-tip exe: Telex (`dd` -> `đ`, `aa` -> `â`) in Notepad, Settings opens, Game Mode list shows built-in games, tray interactions without crash, registry restored | **PASS** |
| (e) | Diff audit (`git diff 6bd58b2..4e489eb`) | **PASS** |

---

## Item (a) — Clean `Release|x64` Rebuild (VS2026 MSBuild): **PASS**

- **Command:**
  ```powershell
  & "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\MSBuild\Current\Bin\amd64\MSBuild.exe" "Sources\EasyKey\win32\EasyKey\EasyKey.sln" /t:Rebuild /p:Configuration=Release /p:Platform=x64 /m
  ```
- **Result:**
  - MSBuild `18.12.3-1.26559.12+8df097b6f` (MSVC `14.52.37025`, Windows SDK `10.0.26100.0`)
  - Exit code `0`, `0 Warning(s)`, `0 Error(s)`
  - `CL.exe` command line in both MSBuild output and `Sources\EasyKey\win32\EasyKey\EasyKey\x64\Release\EasyKey.tlog\CL.command.1.tlog` uses `/std:c++23` (not `/std:c++23preview`) and `/Fd"x64\Release\vc145.pdb"`.
  - Output binary `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe` size: `712192` bytes.

---

## Item (b) — Red Check (`6bd58b2` & `823930d`): **PASS**

1. **Base `6bd58b2` with forced `<LanguageStandard>stdcpp23</LanguageStandard>` in `Release|x64` `ItemDefinitionGroup` of `Sources\EasyKey\win32\EasyKey\EasyKey\EasyKey.vcxproj`:**
   - **Command:** `MSBuild.exe Sources\EasyKey\win32\EasyKey\EasyKey.sln /t:Rebuild /p:Configuration=Release /p:Platform=x64 /m`
   - **Result:** Exit code `1`, `0 Warning(s)`, `388 Error(s)` — all `error C2872: 'byte': ambiguous symbol` (in `objidl.h`, `oaidl.h`, `rpcndr.h`, `wtypesbase.h`, `wtypes.h`).
2. **Commit `823930d` with the same forced `<LanguageStandard>stdcpp23</LanguageStandard>` in `Release|x64`:**
   - **Command:** `MSBuild.exe Sources\EasyKey\win32\EasyKey\EasyKey.sln /t:Rebuild /p:Configuration=Release /p:Platform=x64 /m`
   - **Result:** Exit code `0`, `0 Warning(s)`, `0 Error(s)`.
3. **Cleanup:** Restored `EasyKey.vcxproj` (`git checkout -- Sources\EasyKey\win32\EasyKey\EasyKey\EasyKey.vcxproj`), checked out `4e489eb`, and re-ran clean `Release|x64` rebuild of `4e489eb` (confirmed `CL.command.1.tlog` at `/std:c++23` and `712192` bytes).

---

## Item (c) — Engine Tests (C++23 & C++14): **PASS**

1. **Default configure (C++23):**
   - **Commands:**
     ```powershell
     cmake -S Sources/EasyKey/tests -B $env:TEMP\easykey-darius-cpp23-tests23
     cmake --build $env:TEMP\easykey-darius-cpp23-tests23 --config Release
     ctest --test-dir $env:TEMP\easykey-darius-cpp23-tests23 -C Release --output-on-failure
     ```
   - **Result:** `100% tests passed out of 14` (MSVC `19.52.37029.0`, `Visual Studio 18 2026`, `17.07 sec`).
2. **C++14 override (`-DCMAKE_CXX_STANDARD=14`):**
   - **Commands:**
     ```powershell
     cmake -S Sources/EasyKey/tests -B $env:TEMP\easykey-darius-cpp23-tests14 -DCMAKE_CXX_STANDARD=14
     cmake --build $env:TEMP\easykey-darius-cpp23-tests14 --config Release -- /m
     ctest --test-dir $env:TEMP\easykey-darius-cpp23-tests14 -C Release --output-on-failure
     ```
   - **Result:** `100% tests passed out of 14` (`16.64 sec`).

---

## Item (d) — Live Smoke (Branch-Tip `EasyKey.exe`): **PASS**

- **Registry backup & restore:** Exported `HKCU\SOFTWARE\EasyKey` via `reg export` before any live run; deleted and re-imported from backup in `finally` after every run (`REG_RESTORED=1`, `RIG_KEY_ABSENT=1`).
- **Telex typing in Notepad:** Executed in interactive Session 2 via scheduled task (`/IT`) against `Sources\EasyKey\win32\EasyKey\x64\Release\EasyKey.exe` (`712192` bytes) with `TestOnlyRigAdmitInjected = 1` and `dwExtraInfo = 0x4F4B5247`:
  - `FG_MATCH=1`, `hEdit=00000000003507C6`
  - Sent `D`, `D`, `Space`, `A`, `A` -> UIA `DocumentRange.GetText` returned `HEX=[0111 0020 00E2 ]` (`đ â`).
- **Settings window & Game Mode list:**
  - Double-clicked tray (`WM_LBUTTONDBLCLK` on `EasyKeyVietnameseInputMethod`): Settings window opened (`SETTINGS_HWND=0000000000250408`).
  - Navigated to `Advanced` -> `Apps` -> `Game mode` popup menu (`MN_GETHMENU`, `GAMEMODE_MENU_COUNT=6`):
    - `[4] id=1000 checked=1 text=[TFTClient-Win64-Shipping.exe [có sẵn]]`
    - `[5] id=1001 checked=1 text=[League of Legends.exe [có sẵn]]`
- **Tray interactions:**
  - Exercised tray left-click (`WM_LBUTTONUP`) and right-click (`WM_RBUTTONDOWN`) popup menu (`TRAY_MENU_COUNT=13`, including `Kiểu gõ`, `Bảng mã`, `Chế độ game` submenus); dismissed cleanly with `EK_STILL_ALIVE=1` (no crash).

---

## Item (e) — Diff Audit (`git diff 6bd58b2..4e489eb`): **PASS**

Audited all 8 changed files (`65 insertions(+), 38 deletions(-)`):
- `Sources/EasyKey/engine/DataType.h`: moved `#include "platforms/linux.h"` / `"platforms/win32.h"` above `using namespace std;` with explanatory comment.
- `Sources/EasyKey/engine/platforms/win32.h`: added `#include <ole2.h>` directly after `#include <windows.h>` with explanatory comment.
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKeyHelper.cpp`: changed `(byte*)path.c_str()` to `(BYTE*)path.c_str()` in `setRunValue`.
- `Sources/EasyKey/tests/UpdateSignatureTests.cpp`: renamed local `BYTE byte = 0;` to `BYTE byteVal = 0;`.
- `Sources/EasyKey/engine/Vietnamese.cpp`: added explicit `Uint16(...)` casts on `KEY_*` map keys in `_vowel`, `_vowelCombine`, `_vowelForMark`, `_quickStartConsonant`, `_quickEndConsonant`.
- `Sources/EasyKey/tests/CMakeLists.txt`: changed `set(CMAKE_CXX_STANDARD 14)` to `if(NOT DEFINED CMAKE_CXX_STANDARD) set(CMAKE_CXX_STANDARD 23) endif()`.
- `Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.vcxproj`: updated `PlatformToolset` `v143` -> `v145` and added `<LanguageStandard>stdcpp23</LanguageStandard>` in `Debug|x64` and `Release|x64`.
- `.gitlab-ci.yml`: updated VS2026 Build Tools comment and added `engine-tests-cpp14` fallback leg (`-DCMAKE_CXX_STANDARD=14`).

No unexpected or unrelated changes found.
