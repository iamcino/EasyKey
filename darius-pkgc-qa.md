# EasyKey audit fix Package C - QA (Darius)

- PR: #116 on branch `garen/audit-signing-argv` (commit `679bf5c`, base `6709317`)
- QA branch: `darius/qa-audit-pkgc`
- Fix covered: `A8-1` (from `darius-audit-qa.md`)

## Summary verdict table

| Item | Verdict | Notes |
|---|---|---|
| (a) Diff audit | PASS | Only `tools/signing/sign.ps1` (+26/-2) changed. No workflow files changed; both `.github/workflows/msbuild.yml:214` and `.gitlab-ci.yml:80` (`tools/release-gitlab.ps1`) still call `sign.ps1 -PfxPath`. Zero `/p` occurrences remain in `tools/signing/*`; `EASYKEY_SIGN_PFX_PASSWORD` reaches only `X509Certificate2`. |
| (b) Failure paths | PASS | Missing password (`line 34`), wrong thumbprint (`line 39`), and missing private key (`line 41`) all throw before store import (`$importedCert` stays `$false`). Signing/timestamp failure (`line 72`) and `verify.ps1` (`line 74`) are inside `try { ... } finally { ... }`, so `finally` (`75-87`) removes the imported cert. Pre-installed local certs (`$importedCert -eq $false`) are never removed. |
| (c) Throwaway-cert repro | PASS | Ran local import (`PersistKeySet,Exportable`) -> `signtool sign /fd sha256 /sha1 <tp> /s My` -> `Get-AuthenticodeSignature` -> store remove: `before=False during=True signExit=0 after=False`. |
| (d) Key custody note | PASS (recorded) | `$store.Remove($cert)` deletes the `CurrentUser\My` store entry, while `PersistKeySet,Exportable` may leave an orphan private-key container file in the user Crypto profile. Ephemeral GitHub VMs discard it; on the persistent shared `SYSTEM` GitLab runner (`Garen-PC`), this reinforces the separate `A8-2` owner decision (dedicated runner user for release). |

Overall gate verdict: **PASS**.

---

## (a) Diff audit - PASS

`git diff --stat 6709317..679bf5c`:
- `tools/signing/sign.ps1` (+26/-2)

No workflow files (`.github/workflows/msbuild.yml`, `.gitlab-ci.yml`) or other scripts changed; both release paths still invoke `sign.ps1 -PfxPath`. Grepping `tools/signing/*` for `/p` or `EASYKEY_SIGN_PFX_PASSWORD` confirms `/p` is completely gone and the password is passed only to `New-Object System.Security.Cryptography.X509Certificates.X509Certificate2($PfxPath, $env:EASYKEY_SIGN_PFX_PASSWORD, 'PersistKeySet,Exportable')` at `sign.ps1:37`.

## (b) Failure paths - PASS

Traced `tools/signing/sign.ps1:32-87`:
- Missing `EASYKEY_SIGN_PFX_PASSWORD` throws at `34` before `X509Certificate2` or store access.
- Wrong-thumbprint PFX throws at `39` before `Test-Path "Cert:\CurrentUser\My\$pinned"` and before `$store.Add($pfxCert)`.
- PFX without private key throws at `41` before store import.
- Only when `Test-Path "Cert:\CurrentUser\My\$pinned"` is false is `$store.Add($pfxCert)` called and `$importedCert = $true` set (`42-47`).
- Signing (`56-72`) and `verify.ps1` (`74`) are wrapped in `try { ... } finally { ... }` (`56-87`). Any failure in timestamping/signing (`72`) or verification executes `finally`, which removes every cert matching `$pinned` from `CurrentUser\My` when `$importedCert` is `$true`.
- On the local route (no `-PfxPath`, or cert already present in `CurrentUser\My`), `$importedCert` stays `$false` and `finally` leaves the pre-installed certificate untouched.

## (c) Local throwaway-cert repro - PASS

Executed a local end-to-end throwaway code-signing cert test using the exact `sign.ps1` store mechanics (`PersistKeySet,Exportable`, `signtool sign /fd sha256 /sha1 <tp> /s My`, `$store.Remove($cert)`):

```text
Done Adding Additional Store
Successfully signed: ...\scratch\qa-sign-target.exe
tp=2E64A847E628E129D756712726DFB562FD8B59A4 before=False during=True signExit=0 sigThumb=2E64A847E628E129D756712726DFB562FD8B59A4 after=False
```

## (d) Key custody note - PASS (recorded)

`PersistKeySet,Exportable` writes the private key into the user's Crypto/CNG key container so the child `signtool.exe` process can open it by `/sha1` thumbprint from `CurrentUser\My`. `$store.Remove($cert)` removes the certificate from `CurrentUser\My` (`after=False`), but does not delete the underlying key container file on disk.
- On **GitHub Actions** (`windows-latest`), the VM is ephemeral and discarded at job end, so no container persists.
- On the **self-hosted GitLab runner** (`Garen-PC`, `NT AUTHORITY\SYSTEM`, persistent host), an orphan container file in `SYSTEM`'s Crypto profile remains readable by `SYSTEM`/Administrator processes after the job. That does not reopen `A8-1` (the `signtool /p` argv leak is fixed), and it aligns with the separate `A8-2` owner decision (running the release job under a dedicated Windows user).
