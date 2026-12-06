# EasyKey Release Runbook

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
