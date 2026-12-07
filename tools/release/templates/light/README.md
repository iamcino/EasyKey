# Live reference capture pending

Do not use generated images as tray references. Capture tray-vi-telex.png,
tray-en.png and tray-mixed.png on unlocked session 2 from shipped 1.2.6
(C:/projects/easykey-aaa/dl126/EasyKey.exe). Record the executable hash,
geometry, row ROIs, image hashes and UI actions in manifest.json as described
in the release runbook. The supervisor fails closed while these are absent.

The dispatch rig is disconnected. Source inspection at f594402 shows Vietnamese
and Mixed menu entries, but no English row or Vietnamese (Telex) label. Resolve
the expected surface against the real shipped UI before capturing references.
