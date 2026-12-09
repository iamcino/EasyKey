# EasyKey Release Runbook

## Release PR shape (standard: combined fix+bump)

The standard EasyKey release is one PR carrying the fix commit(s) plus one bump
commit on top produced by `python tools/bump-version.py <version> <code> <date>`.
One Lux gate covers the whole PR; branch protection is unchanged. The version
number is auto-derived by the numbering rules; it is not an owner choice.

Verify a combined PR with the same gates CI runs:

```
python tools/check-version-consistency.py
python tools/release/verify_notes.py <version>
python -m unittest discover -s tools/release -p "test_release*.py" -v
```

## Mirror model (normal path)

GitHub Actions (`.github/workflows/msbuild.yml`) is the single build-and-sign path. GitLab mirrors the exact signed GitHub release assets so both hosts serve the same `EasyKey.exe` SHA-256 and a single VirusTotal report covers both hosts.

1. Run the driver from a clean `master` checkout:
   ```
   python tools/release/release.py run <version>
   ```
2. `release.py` runs `preflight`, dispatches `msbuild.yml` on GitHub, approves the `release` environment, and waits for the GitHub release to publish (`wait-github`), recording `github_exe_sha256`.
3. Only after `wait-github` succeeds does `release.py` play the manual `release` job in `.gitlab-ci.yml` (`play-gitlab`). That job runs on the `easykey-release` runner:
   ```powershell
   python tools\release-gitlab.py -Repo $env:CI_PROJECT_DIR -Ref $env:CI_COMMIT_SHA -FromGitHub
   ```
   In `-FromGitHub` mode the script does **not** build or sign. It downloads the GitHub release assets for `<version>`, verifies all required assets and `SHA256SUMS.txt`, verifies the Authenticode signature on `EasyKey.exe` against the pinned thumbprint `073FF7FEF09B3E51C8863CA5B2168A79D396976A` (failing closed on any mismatch), and publishes those exact files to GitLab.
4. `wait-gitlab` waits for the GitLab release and `virustotal` scan job (which fast-paths on the mirrored exe hash), then `verify` confirms `version.json`, release notes, and identical `EasyKey.exe` SHA-256 across GitHub and GitLab.

## Fallback path (GitHub unavailable)

If GitHub is unavailable, GitLab keeps the independent build-and-sign path as a separate manual job:

- In GitLab CI: play `release-fallback` (runs on `easykey-release` with the protected PFX, invoking `python tools/release-gitlab.py -Ref $env:CI_COMMIT_SHA -PfxPath $pfx`).
- Locally / via driver: pass `--gitlab-fallback` to `tools/release/release.py run <version> --gitlab-fallback` (or run `python tools\release-gitlab.py -Ref <commit>` directly). Because GitLab signs independently in fallback mode, its `EasyKey.exe` SHA-256 will differ from a GitHub build.

## Trust anchor

The mirror inherits the GitHub signing-path trust anchor; it does not reduce GitHub-compromise blast radius. Its benefits are a single `EasyKey.exe` hash across both hosts, a single VirusTotal report covering both hosts, and GitLab download availability.

# Release dry-run and fallback drill

`python tools/release-gitlab.py -Ref origin/master -DryRun` builds and signs,
checks the updater signature, packages assets and validates version/notes. It prints
`would upload <file> (<bytes> bytes, <sha256>)`, the signed exe SHA256, and the
release it would create. It returns before all host writes. Signing credentials
and the build tools are required just as for a real fallback release.

The GitHub build job can reuse its unsigned exe without the GitLab PFX:

```powershell
python tools/release-gitlab.py -Ref HEAD -DryRun -UnsignedExe path/to/EasyKey.exe
```

This prints `signing skipped on GH (no GL PFX)` and runs the same version, notes,
ZIP and checksum packaging code. It cannot publish; `-UnsignedExe` is rejected
without `-DryRun`. No signature attestation is fabricated for unsigned packaging.
The workflow patches were applied to `.github/workflows/msbuild.yml` in PR #162
(commit 8b6ad18); `msbuild.yml` is now the single source of truth.

The weekly GitLab schedule targets protected `master`. The `release-drill` job
uses tag `easykey-release` (dedicated runner 60856918), protected PFX variables,
and `-Ref $env:CI_COMMIT_SHA -DryRun`. Failures fail the pipeline. Publishing and
VirusTotal jobs are excluded from schedule pipelines. Do not play the normal
manual `release` job to validate this drill.

Driver preflight checks the latest schedule pipeline on master, its finish time
(no more than 10 days old), and a successful `release-drill` job on runner
60856918. Missing, failed, stale or unavailable evidence blocks `run` and
`resume` with the named `drill freshness` warning. A deliberate operator override
is available as `python tools/release/release.py run VERSION --allow-stale-drill`
or `python tools/release/release.py resume --allow-stale-drill`.

Resuming approval checks live pending deployments and approval history for the
selected GitHub run/environment. Resuming verification fetches both release
APIs, both published version assets, and replays the notes gates.

Offline fixtures: `python -m unittest tools.release.test_release_driver -v`.

## Recording actions before release

Record `templates/light/manifest.json` actions on the rig BEFORE running
`release.py`. Use an Active, unlocked session 2 at 1280x800 / 96 DPI against
the installed from-version exe. Record all five arrays: `upgrade-trigger`,
`open-tray`, `open-input-method`, `select-vietnamese-telex`, and `uninstall`.
Each array must contain at least one step object with a non-empty `window_class`
or `click:[x,y]` (two numbers), or both. Optional `button` is `left` or `right`
(default `left`); optional `wait` is a finite non-negative number (default 0.25).
Use actual top-level window classes and recorded screen clicks. Validate the
recordings on the fixed rig; preflight checks structure, not coordinate sanity.

For 1.2.7 the sequence is: bump PR merged -> record actions against installed
1.2.6 -> commit manifest actions to master + fast-forward GitLab -> release.py
-> publish -> journey -> report. Run from clean master after local master,
origin/master and GitLab master agree. Preflight enforces recorded actions before
any publish step and retains the clean-tree and three-host SHA equality gates.
The committed empty actions remain deferred under Cino Ruling C until that point.

If journey returns rc2 (rig-failure) after publish, fix the rig/actions, commit any
manifest changes to master and fast-forward both hosts, restore the installed
from-version rig as needed, then run `python tools/release/release.py resume`.
Resume loads `tools/release/.release-state.json`, re-verifies completed steps and
skips them when verification succeeds, then reruns the failed journey without
re-publishing. Preserve the state file and published run identifiers. If a completed
step no longer verifies, stop and investigate before proceeding; the driver can
rerun that step. Preflight is re-verified too, so repaired actions must be committed
and the tree clean with all three master SHAs equal.

Journey rc1 (product-failure) halts before report and is not resumable into a pass.
The driver preserves a saved product failure as terminal. Fix the product and
perform a separately reviewed release attempt; do not clear failed evidence to
claim that the failed release passed.

## Journey harness (P5)

Install dependencies: `python -m pip install -r tools/release/requirements.txt`.
Offline checks: `python -m unittest discover -s tools/release -p "test_*.py" -v`.
CI runs these checks without an interactive desktop.

Live runs require unlocked console session 2, 1280x800, 96 DPI. Stage the verified
from exe at `%LOCALAPPDATA%/Programs/EasyKey/EasyKey.exe` with no EasyKey process
already running. Example:

```
python tools/release/journey.py --from-version 1.2.6 --to-version VERSION --expected-sha256 SHA256 --from-exe C:/projects/easykey-aaa/dl126/EasyKey.exe --json-out tools/release/.journey-verdict.json
```

The driver reads journey_from_version (default 1.2.6) and journey_from_exe from
its state and uses the verified GitHub target hash. The target must be available
to the real updater. The adapter never substitutes exe copies for upgrade or
registry deletion for uninstall. --dry-run produces a plan, never pass evidence.

The upgrade-trigger step now confirms the offer dialog itself. After the tray
action, `WindowsJourney.confirm_update` waits for the prompt (class
`EasyKeyFluentWindow`, configured by the manifest `upgrade_confirm` block, default
timeout 25 s) and sends Enter, which the dialog maps to its focused main button,
Update. The screenshot-verified Update point (673,409 at 1280x800/96 DPI) seeds
the geometry but is not a fixed click: the dialog is placed with CW_USEDEFAULT,
so its absolute origin is not guaranteed across runs at the fixed geometry. A
prompt that never appears fails closed as the rig reason
`update_prompt_not_found`. A prompt still up when restart detection times out is
classified `update_prompt_unconfirmed` (exit 2), never the `old_pid_alive` product
failure. The prompt is selected as the FluentWindow that appears after the
trigger, so a coexisting startup notice ("What's new") does not hide it. Startup
notices are closed before the tray and uninstall checks so their window-class
steps resolve the dialog they mean.

The tray menu is opened with `WM_TRAYMESSAGE` right-click at the fixed cursor
point (970,675), not by clicking a taskbar icon that Windows can move between
the hidden overflow and the visible tray. The menu then lands at the recorded
geometry. 1.3.0 flattened Settings (the former Advanced layer is gone) and moved
"Remove EasyKey from Windows" into the foldable System group; the `uninstall`
array only opens Settings, and `WindowsJourney.remove_account` scrolls the list to
its end, opens System when `vSettingsGroupOpen` says it is folded, clicks Remove,
and accepts the Remove dialog and the post-uninstall notice with Enter. The
`select-vietnamese-telex` array only clicks the open Telex row: the app is
already in the captured Vietnamese/Telex state, so the old Settings toggles
(which flipped two-modes-only on 1.3.0 and hid the Mixed row) are gone.

Capture tray-vietnamese.png (top-level Vietnamese), tray-mixed.png (top-level
Mixed/Anh-Viet), and tray-telex.png (Telex in the Input method submenu) from
shipped 1.2.6 in templates/light. Never synthesize reference images. Record
source_version, source_exe_sha256 and geometry [1280,800,96] in manifest.json.
The templates object maps each shipped-row PNG name to
{roi:[x,y,w,h],checkmark_roi:[x,y,w,h],sha256:hex,rivals:[other PNG names]}.
Label ROIs exclude the check gutter and accelerators; each checkmark_roi encloses
only the check glyph gutter, excluding borders and text. Use unhighlighted rows
with the pointer moved away. Light-theme checkmarks require 8-60% dark pixels
(luma < 128) in that gutter; unchecked gutters require less than 8%. These
thresholds still require validation with the real rig captures.

Record the ruled spec aliases only in manifest.json, using this spec_mapping:

```json
{
  "tray-vi-telex": {"template": "tray-telex.png", "surface": "input-method-submenu"},
  "tray-en": {"template": "tray-vietnamese.png", "checked": false},
  "tray-mixed": {"template": "tray-mixed.png", "surface": "top-level"}
}
```

The check asserts Vietnamese checked only in Vietnamese mode, Mixed present
(and checked only in Mixed mode), and Telex present in its submenu and checked
when input type is Telex. English means Vietnamese unchecked; there is no English
label assertion. Expected typing mode/input type come from pre-upgrade vLanguage,
vMixedEnglish and vInputType registry values and are checked after restart.
Synthetic wrong-label unit fixtures remain unchanged.

ROIs are mandatory absolute screen coordinates from the same known-good fixed
rig. The actions object contains recorded arrays for upgrade-trigger, open-tray,
open-input-method, select-vietnamese-telex and uninstall. open-tray exposes the
top-level rows; open-input-method exposes the Telex submenu without changing
selection. Each action is {click:[x,y],button:"right",wait:1} or
{window_class:"top-level class"}. Missing templates or actions fail closed.
03-tray-menu.png records the top-level rows; 03-tray-input-method.png records
the submenu. select-vietnamese-telex returns from that submenu and selects the
Vietnamese/Telex state for the following typing probe.

Build the probe in a Visual Studio x64 developer command prompt:

```
cl /nologo /O2 /MT /std:c++17 /DEASYKEY_RIG_SPOT /utf-8 /EHsc tools/HookReplay.cpp /Fe:tools/release/HookReplaySpot.exe /link /SUBSYSTEM:WINDOWS user32.lib
```

The exe is a local generated artifact. Evidence gets a fresh directory per attempt,
with fsynced UTF-8 JSONL records. Exit codes: 0 pass, 1 product failure, 2 rig failure.
Only explicitly transient rig failures get up to two attempts with a five-second
cooldown. No-input-desktop and product failures never retry. A transient failure
after product launch requires clean rig reset; unrelated processes are never killed.

Real Light-theme reference PNGs and their manifest were captured from shipped
1.2.6 (exe SHA-256 0fe0cc863a9c5151703acaf9e8f87cd3c1445e96c7119387416663d70d257596)
at 1280x800/96 DPI on console session 2. Label scores exceed 0.99999 with rival
margins above 0.67; the actual Telex checkmark occupies 12.5% of its 8x8 gutter.
The captured state is English with Telex input: Vietnamese and Mixed unchecked,
Telex checked. Capture hashes are recorded in manifest.json; original full frames
and real-template-validation.json remain in the local p5-task evidence directory.

Per Cino Ruling C (2026-12-07 16:17 +07, gateway 185c8f), live acceptance 4
and recorded action arrays are deferred to 1.2.7 release verification:
shipped 1.2.6 and current master both report 1.2.6, while the real updater offers
only strictly newer release versions. No target-feed override or exe-copy upgrade
is used. The full seven-step journey remains a hard gate in release.py after
publish and before report; recorded actions are gated before publish.
P5 is submitted for review on real captures and offline evidence;
no JOURNEY PASS is claimed. Missing actions continue to fail closed. A failed screen capture produces
an explicitly labeled black diagnostic placeholder, not screenshot evidence.
The events record capture_error and screenshot_kind.
