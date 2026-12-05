# EasyKey audit item A8-2 - QA (Darius)

- PR: #119 on branch `garen/audit-release-runner` (commit `86ee541`, base `48188a4`)
- QA branch: `darius/qa-audit-pkgf`
- Audit item covered: `A8-2`

## Summary verdict table

| Item | Verdict | Notes |
|---|---|---|
| (a) Runner facts | PASS | Windows service `gitlab-runner-easykey` is `Running` as `.\easykey-release`; shared `gitlab-runner` service is `Running` as `LocalSystem` untouched. GitLab API `/runners/60856918` shows `status: online`, `online: true`, `tag_list: ["easykey-release"]`, `run_untagged: false`, `locked: true`, `runner_type: project_type` (`cino-group/easykey`, id `88681702`). |
| (b) Proof pipeline trace | PASS | Verified via GitLab API pipeline `3156432596` / job `18671242660` (`sign-scratch`, stage `release`, `status: success`, runner `60856918`): `whoami` = `garen-pc\easykey-release`, `cert absent before: OK`, signed and timestamped `scratch-sign.ps1`, thumbprint `073FF7FEF09B3E51C8863CA5B2168A79D396976A` matched (`signer thumbprint: OK`), `cert absent after: OK`, `SIGN-SCRATCH PROOF OK`, `Job succeeded`. |
| (c) Yaml diff audit | PASS | `git diff 48188a4..86ee541` touches only `.gitlab-ci.yml` (`+4` lines on `release` job: `tags: [easykey-release]` and 3 comment lines). `engine-tests`, `build`, and `virustotal` are unchanged and continue to inherit `default.tags: [easykey-windows]`; no variable or script changes. |
| (d) Failure shape | PASS | If runner `60856918` is offline, `release` waits for tag `easykey-release` instead of falling back to the shared `easykey-windows` runner. No other job can land on `60856918` because `run_untagged` is `false`, `locked` is `true` (`cino-group/easykey` only), `tag_list` is `["easykey-release"]` only, and only `release` specifies `tags: [easykey-release]`. |

Overall gate verdict: **PASS (all 4 items verified via Windows services, GitLab API runner/job trace, and `.gitlab-ci.yml` diff)**.

---

## (a) Runner facts - PASS

- **Local Windows services (`Win32_Service`)**:
  - `gitlab-runner-easykey`: `State = Running`, `StartName = .\easykey-release`, `PathName = C:\GitLab-Runner-EasyKey\gitlab-runner.exe run --config C:\GitLab-Runner-EasyKey\config.toml --working-directory C:\GitLab-Runner-EasyKey --service gitlab-runner-easykey --syslog`
  - `gitlab-runner` (shared runner): `State = Running`, `StartName = LocalSystem`, `PathName = C:\GitLab-Runner\gitlab-runner.exe run --config C:\GitLab-Runner\config.toml --working-directory C:\GitLab-Runner --service gitlab-runner --syslog`
- **GitLab API (`GET /runners/60856918`)**:
  - `id`: `60856918`
  - `description`: `EasyKey release runner (A8-2, dedicated user)`
  - `status`: `online` (`online: true`)
  - `tag_list`: `["easykey-release"]`
  - `run_untagged`: `false`
  - `locked`: `true`
  - `runner_type`: `project_type`
  - `projects`: `[(88681702, 'cino-group/easykey')]`

## (b) Proof pipeline trace - PASS

Verified via GitLab API (`GET /projects/cino-group%2Feasykey/pipelines/3156432596`, `jobs/18671242660`, and `jobs/18671242660/trace`):
- Pipeline `3156432596` (`ref: garen/audit-release-runner`, `sha: 11b1ed0c499c45a015302b835dafcb384b5006c7`)
- Job `18671242660` (`name: sign-scratch`, `stage: release`, `status: success`, `tag_list: ["easykey-release"]`, executed on runner `60856918`)
- Key trace lines observed:
  - `Running with gitlab-runner 19.5.3 (33227fd4)` on `EasyKey-Release DQn-2XUuN` (`C:/GitLab-Runner-EasyKey/builds/DQn-2XUuN/0/cino-group/easykey`)
  - `whoami` -> `garen-pc\easykey-release`
  - `cert absent before: OK`
  - `Done Adding Additional Store`
  - `Successfully signed: C:\Users\EASYKE~1\AppData\Local\Temp\scratch-sign.ps1`
  - `Signed and timestamped by http://timestamp.digicert.com`
  - `Thumbprint : 073FF7FEF09B3E51C8863CA5B2168A79D396976A`
  - `signer thumbprint: OK`
  - `cert absent after: OK`
  - `SIGN-SCRATCH PROOF OK`
  - `Job succeeded`

## (c) Yaml diff audit - PASS

`git diff 48188a4..86ee541`:
- Only `.gitlab-ci.yml` changed (`+4` lines at `67-70`), adding the `tags: [easykey-release]` line and 3 comment lines under `release:`.
- `default` (`.gitlab-ci.yml:17-18`) remains `tags: [easykey-windows]`.
- `engine-tests` (`39-50`), `build` (`52-63`), and `virustotal` (`95-102`) are untouched and continue to inherit `easykey-windows`.
- No variables or script blocks were modified.

## (d) Failure shape - PASS

- **Dedicated runner offline**: `release` explicitly sets `tags: [easykey-release]` (`.gitlab-ci.yml:70`), overriding `default.tags`. Because the shared runner does not carry `easykey-release`, `release` waits for runner `60856918` rather than falling back to the shared `LocalSystem` runner.
- **No non-release job can land on `60856918`**: `run_untagged` is `false`, `locked` is `true` (restricted to `cino-group/easykey`, id `88681702`), `tag_list` contains only `easykey-release`, and no other job in `.gitlab-ci.yml` requests `easykey-release`.
