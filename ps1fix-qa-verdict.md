# QA Gate Verdict - EasyKey ps1 wording fix (PR 123)

- Gate: Darius (independent QA gate)
- Package: EasyKey `tools/release-gitlab.ps1` wording fix by Yumi
- Branch gated: `yumi/release-ps1-vs2026` at tip `e6e8253` (`e6e82533b129e58295faf18c4c17594feff67d9f`)
- Fix commit: `e620084` (`docs: name Visual Studio 2026 Build Tools (MSVC 14.52, v145) in release-gitlab.ps1`)
- Base master at branch creation: `1429be0`, merged master: `11cc4ff`
- Gateway task: `20261205T060249-6680db` from `garen` (read via `gw show`, claimed, heartbeated, milestones posted)

## Overall Verdict: PASS

| Check | Verdict | Summary |
| --- | --- | --- |
| 1. Diff scope | PASS | `11cc4ff..e6e8253` / `origin/master...e6e8253`: only `tools/release-gitlab.ps1`, 2 insertions, 2 deletions (lines 8 and 130 wording strings only) |
| 2. Syntax | PASS | `[System.Management.Automation.Language.Parser]::ParseFile` returned 0 errors, 1446 tokens (reproduced Yumi's report) |
| 3. Truth | PASS | `EasyKey.vcxproj` has `PlatformToolset` `v145` in both configs (lines 27, 33); `.gitlab-ci.yml` line 6 names `Visual Studio 2026 Build Tools (MSVC 14.52)`; both edited lines in `tools/release-gitlab.ps1` name `Visual Studio 2026 Build Tools (MSVC 14.52, toolset v145)` |
| 4. Stale scan | PASS | Scan of `tools/`, `docs/`, `README.md`, `README.en.md` at `e6e8253` found only the 4 expected explanations in `docs/BUILD.md`, `docs/BUILD.en.md`, `docs/DESIGN.md`, `docs/DESIGN.en.md` |
| 5. Logic unchanged | PASS | `vswhere` lookup, MSBuild discovery, and all statements around lines 8 and 130 are byte-identical to `11cc4ff` except the two strings |

## Evidence

### 1. Diff scope - PASS
- `git merge-base origin/master e6e8253` = `11cc4ff03e40e963644a4fb38d3c876269ac8ea8`
- `git diff --stat 11cc4ff..e6e8253` and `git diff --stat origin/master...e6e8253`:
  - `tools/release-gitlab.ps1 | 4 ++--`
  - `1 file changed, 2 insertions(+), 2 deletions(-)`
- Only two lines changed in `tools/release-gitlab.ps1`:
  - Line 8 (`.DESCRIPTION`): `Run it on a Windows machine with Visual Studio 2026 Build Tools (MSVC 14.52, toolset v145) and the Windows SDK.`
  - Line 130 (`throw` string): `if (-not $msbuild) { throw 'MSBuild not found. Install Visual Studio 2026 Build Tools (MSVC 14.52, toolset v145) with Desktop development with C++.' }`
- Note: after `e6e8253` was created, `origin/master` advanced to `1489bab` (PR 122 `9176a95` and PR 124 `1489bab`, touching 18 files). Those commits are in `origin/master` (`11cc4ff..1489bab`), not in `e6e8253`. Two-dot `git diff origin/master..e6e8253` reflects those newer `origin/master` PRs; three-dot `git diff origin/master...e6e8253` and `git diff 11cc4ff..e6e8253` show only `tools/release-gitlab.ps1` (2 insertions, 2 deletions).

### 2. Syntax - PASS
- Command:
  ```powershell
  $tokens = $null; $errors = $null
  $ast = [System.Management.Automation.Language.Parser]::ParseFile('C:\projects\easykey-aaa\darius-ps1gate\tools\release-gitlab.ps1', [ref]$tokens, [ref]$errors)
  ```
- Result: `Errors: 0`, `Tokens: 1446` (matches Yumi's reported 0 errors, 1446 tokens).

### 3. Truth - PASS
- `Sources\EasyKey\win32\EasyKey\EasyKey\EasyKey.vcxproj`:
  - Line 27: `<PlatformToolset>v145</PlatformToolset>`
  - Line 33: `<PlatformToolset>v145</PlatformToolset>`
- `.gitlab-ci.yml`:
  - Line 6: `# with Visual Studio 2026 Build Tools (MSVC 14.52), the Windows SDK and CMake.`
- `tools/release-gitlab.ps1`:
  - Line 8 and line 130 both name `Visual Studio 2026 Build Tools (MSVC 14.52, toolset v145)`.

### 4. Stale scan - PASS
- Scanned `tools/`, `docs/`, `README.md`, and `README.en.md` at `e6e8253` for `Visual Studio 2022|VS2022|VS 2022|v143`.
- Matches found (all acceptable explanations that VS2022 only has v143 and cannot build this tree):
  - `docs/BUILD.en.md:9`
  - `docs/BUILD.md:9`
  - `docs/DESIGN.en.md:206`
  - `docs/DESIGN.md:206`
- Zero stale instructions naming VS2022 or v143 as the thing to install or use.

### 5. Logic unchanged - PASS
- `git diff 11cc4ff..e6e8253 -- tools/release-gitlab.ps1` shows only the two string replacements on lines 8 and 130.
- The `$vswhere` path construction, `$msbuild` discovery via `vswhere.exe -latest -products * -requires Microsoft.Component.MSBuild -find 'MSBuild\**\Bin\MSBuild.exe'`, `$sln`, `Run $msbuild ...`, and all surrounding statements are byte-identical to `11cc4ff`.
