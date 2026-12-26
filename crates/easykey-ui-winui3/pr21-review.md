# PR 21 — WinUI 3 trial
26/12/2026. This implements the new source-derived UI trial after Cino authorized continuing past the interim home/tray review. Draft only; no merge. Source base EasyKey main 85a49f6532bfdd3cb68a851b271e94ed48c001b3, Cino UI f6829fc0cf037a420077da1151f62269eb184f03. Temporary crates.io patch for this trial only.

## Windows artifact
This package is a **framework-dependent trial**, not an installer or official release. Install Windows App Runtime 2.6.4 or a later compatible 2.x framework if absent (the minimum pinned in windows-reactor native/bootstrap.rs). Keep the four Be Vietnam Pro fonts together in the adjacent fonts directory. On Windows 11, run EasyKey/2.1.0/EasyKey.exe; close it via the tray Exit when finished. No TSF installer DLL is included; use a separate installation/test session, not a production update.

The fixture/screens.exe can open individual reference windows. Run fixture/capture-stage2.ps1 on an interactive 200% display with background #808080 and a large enough screen to capture all 228 actual client images. The historical filename is retained for compatibility with the stage-2 review. Supply -ScreensExe fixture/screens.exe and -OutputDir a directory to write images. Compare against the private reference ZIPs using so-sanh.py. Neither the CI artifact nor this fixture establishes the 0.3% gate by itself.

## Code scope and evidence
- Merge and pin both repositories, add the OS DispatcherQueue for composition, clear ToggleButton templates, keep surface/legend progress in sync, cache a settled CPU fallback and prewarm painter programs.
- Native WinUI main/tray, settings subpages, lists, confirm sheets, convert text, hotkey and onboarding routes. Shell callbacks and ShellState still own persistence, hook, TSF, focus, tray, and update logic. A hidden SettingsWindow data/callback model remains; the feature should not display the legacy Slint UI windows. This needs a Windows integration trace.
- Font, logo tiles, paths from Cino UI, source-derived MaterialRow/Card/KeyCaps/MaterialSwitch/MaterialField and scroll geometry. Fixed ground/scene on a separate surface with a scrolling transparent content surface, native scroll offsets and kit-style scroll chrome.
- Default app build remains without WinUI. CI on this PR is limited to UI tests/checks and a trial build artifact. No engine typing test job or release publishing.

## Acceptance still pending
The code and CI do not prove pixel match. Real Windows captures for all 228 references, DirectWrite font/line heights, exact hover/focus/accessibility, keyboard routing/IME/raw input, all update and list consent/error states, real Glass drop refraction of foreground text, the actual desktop transparency (red vs blue wallpaper), scene/motion parity and no window startup regressions must be checked. Some behaviors remain incomplete or source-level approximations: direct glass lens sampling of text/icons is **not implemented** in the WinUI composition path, and native layout, text scaling, touch/hover and switch motion need visual tuning. Do not mark these as passed. The reference Glass sample uses a solid background; test true transparency separately. The two Ryzen GPU benchmark tables remain unfilled. See the new reference requirement and pr21-real-machine-checks.md for hardware measurements, not the earlier screenshot evidence.

## Local verification
Linux-to-Windows GNU-target Cargo check of the standalone crate (all targets)
and the integrated app with and without WinUI 3 succeeded. A Linux harness
ran 8 pure tests of the current theme/canvas/font metrics, and a separate
harness ran the shared converter projection test successfully. These are not
runtime Windows UI or GPU tests. Windows CI must run on the pushed commit;
until then its result and the test executable are pending.
