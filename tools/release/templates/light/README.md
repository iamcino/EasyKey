# Light tray reference templates

Real reference crops captured from shipped EasyKey 1.2.6 on Active console
session 2 at 1280x800 / 96 DPI, Light theme. Each PNG is 100x16 pixels:

- `tray-vietnamese.png`: top-level Vietnamese row.
- `tray-mixed.png`: top-level Mixed/Anh-Viet row.
- `tray-telex.png`: Telex row in the Input method submenu.

`manifest.json` binds each PNG to its SHA-256, absolute label ROI, separate
checkmark ROI and rival templates. `source_version` is `1.2.6` and
`source_exe_sha256` is
`0fe0cc863a9c5151703acaf9e8f87cd3c1445e96c7119387416663d70d257596`.
`capture_evidence` binds the original top-level and submenu frames by hash.
`capture_state` records English with Telex input: Vietnamese and Mixed unchecked,
Telex checked. English is the Vietnamese unchecked state, not a separate row.

`spec_mapping` binds the ruled aliases: `tray-vi-telex` to `tray-telex.png` on the
input-method-submenu surface; `tray-en` to `tray-vietnamese.png` unchecked;
`tray-mixed` to `tray-mixed.png` on the top-level surface.

For a future version, install the verified source exe on the same fixed rig,
confirm Active session 2, geometry and Light theme, then capture unhighlighted
rows with the pointer moved away. Capture top-level and input-method-submenu
frames separately; retain originals in evidence. Crop the three actual rows to
100x16, excluding check gutters and accelerators. Record tight checkmark ROIs
separately. Recompute PNG and original-frame SHA-256 values, update source
version/exe hash, geometry, ROIs, rivals, capture state and spec_mapping, then
validate label/rival scores and checked/unchecked gutters against real frames.
Commit the new PNGs and matching manifest together. Never synthesize references.
See `tools/release/README.md` for thresholds and the recording procedure.

Recorded action arrays and the real 1.2.6 -> 1.2.7 journey remain deferred to
1.2.7 release verification per Cino Ruling C. Actions must be recorded against
the installed from-version exe, committed to master and fast-forwarded to GitLab
BEFORE release.py runs. Preflight fails closed while actions are empty or
malformed. No JOURNEY PASS is claimed by these reference captures.
