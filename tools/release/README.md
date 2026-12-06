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
The workflow addition is delivered as `tools/release/msbuild-dryrun.patch`
(and mirrored at `p2-task/msbuild-dryrun.patch`) for the workflow owner to apply.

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
