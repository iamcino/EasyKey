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
   .\tools\release-gitlab.ps1 -Repo $env:CI_PROJECT_DIR -Ref $env:CI_COMMIT_SHA -FromGitHub
   ```
   In `-FromGitHub` mode the script does **not** build or sign. It downloads the GitHub release assets for `<version>`, verifies all required assets and `SHA256SUMS.txt`, verifies the Authenticode signature on `EasyKey.exe` against the pinned thumbprint `073FF7FEF09B3E51C8863CA5B2168A79D396976A` (failing closed on any mismatch), and publishes those exact files to GitLab.
4. `wait-gitlab` waits for the GitLab release and `virustotal` scan job (which fast-paths on the mirrored exe hash), then `verify` confirms `version.json`, release notes, and identical `EasyKey.exe` SHA-256 across GitHub and GitLab.

## Fallback path (GitHub unavailable)

If GitHub is unavailable, GitLab keeps the independent build-and-sign path as a separate manual job:

- In GitLab CI: play `release-fallback` (runs on `easykey-release` with the protected PFX, invoking `tools/release-gitlab.ps1 -Ref $env:CI_COMMIT_SHA -PfxPath $pfx`).
- Locally / via driver: pass `--gitlab-fallback` to `tools/release/release.py run <version> --gitlab-fallback` (or run `.\tools\release-gitlab.ps1 -Ref <commit>` directly). Because GitLab signs independently in fallback mode, its `EasyKey.exe` SHA-256 will differ from a GitHub build.

## Trust anchor

The mirror inherits the GitHub signing-path trust anchor; it does not reduce GitHub-compromise blast radius. Its benefits are a single `EasyKey.exe` hash across both hosts, a single VirusTotal report covering both hosts, and GitLab download availability.

# Release dry-run and fallback drill

`pwsh -File tools/release-gitlab.ps1 -Ref origin/master -DryRun` builds and signs,
checks the updater signature, packages assets and validates version/notes. It prints
`would upload <file> (<bytes> bytes, <sha256>)`, the signed exe SHA256, and the
release it would create. It returns before all host writes. Signing credentials
and the build tools are required just as for a real fallback release.

The GitHub build job can reuse its unsigned exe without the GitLab PFX:

```powershell
./tools/release-gitlab.ps1 -Ref HEAD -DryRun -UnsignedExe path/to/EasyKey.exe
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
