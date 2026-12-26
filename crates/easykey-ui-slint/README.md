# easykey-ui-slint (trial)

Trial Slint shell for EasyKey on the Cino UI drawing core, built for the
Slint-vs-WinUI3 comparison. Slint 1.19.1 owns the window, layout, text,
input, focus and accessible roles. Everything visible behind the text is
one picture from `draw::window::Painter` on the graphics card
(`GraphicsAPI::WGPU30` in the rendering notifier, `BeforeRendering`), or
the same surfaces from `draw::material::surface` on the CPU when there is
no card. No core code is changed, and no shader is written here.

The drawing core is pinned by git for the trial only:
`cino-ui` at `34a6b39572a709a0e503c43a8433ad2f16590fdd` (Cino-UI PR 112).
A release must not use a git dependency.

## Run

```
cargo run --release -p easykey-ui-slint            # settings window 440x528
cargo run --release -p easykey-ui-slint -- --tray  # tray panel 320 + 24 shadow
cargo run -p easykey-ui-slint -- --render-dir out  # CPU renders, 4 materials x light/dark
EK_TRIAL_1000=1 cargo run --release -p easykey-ui-slint   # 1,000 shortcut rows
EK_REDUCED_MOTION=1 ...   # animations jump to the final state
EK_NO_TRANSPARENCY=1 ...  # glass falls back to a solid ground
EK_HIGH_CONTRAST=1 ...    # force the Windows 11 Aquatic contrast palette
EK_TEXT_SCALE=1.5 ...     # force 150% Windows text size
```

In EasyKey it is behind the off-by-default feature `ui-slint-trial` of
`easykey2`, so the shipped shell builds exactly as before. With the
feature on, `easykey2` (EasyKey.exe) runs this shell in its own process:
`crates/easykey2/src/trial_shell.rs` plays `Settings` from `ShellState`
into the window and stores every reported change back through
`ShellState` (UI never writes a settings file), and
`crates/easykey2/src/trial_host.rs` keeps the tray icon, the keyboard
hook and the focus watch alive while the window is hidden. The trial
binary (`easykey-ui-slint`) is only the standalone measuring shell: it
does not touch the engine, the TIP, the hook or any settings file, and
its setting changes are printed, not stored.

## What is in

- Main window 440x528: mode keys V / EV / E, input method, encoding,
  shortcuts, convert, appearance rows, and the material scene at the foot
  of the window, staged by mode (V all, EV half, E bare material).
- Tray panel: three modes, convert, open EasyKey, update row, fixed
  positions matching the core-drawn items. CPU picture only, as in
  EasyKey 2.1.0, drawn at the window's own scale and transparent outside
  its card, frameless like the main window; in the feature build it
  follows the stored language and theme colours and opens beside the
  tray icon on a left click, closing when it loses focus
  (`Focused(false)` -> `dismissed`). Both windows are frameless
  (`no-frame`), so the main window's own X is the only close button.
- "Convert text" inside EasyKey.exe (feature build) opens the shipped
  `ConvertWindow` for real - from the settings row, the tray panel and
  the tray menu - themed from the stored settings and wired to the
  shipped conversion code, so text converts as it is typed or pasted.
  The standalone trial binary still only prints the request.
- Shortcuts page: search (Rust filters the full list), add, edit (the
  Edit button loads the row, the Add button becomes Save), remove, a
  virtualised list; 1,000 rows with `EK_TRIAL_1000=1`. Text input is a
  plain Slint `TextInput`, so the field takes whatever the OS input
  method gives it.
- Appearance page: four materials (Porcelain, Glass, Paper, Ink), light /
  dark / automatic, Vietnamese / English; every choice sits on its own
  core-drawn key (the lit key is the stored choice), the title clears the
  Back control, and the layout follows the Windows text scale; the whole
  window redraws.
- Keyboard: Đóng, Quay lại, Thêm, Lưu, Sửa and Xoá are each a named
  button with its own `FocusScope`, a visible focus ring and a
  Space/Return handler, like every other action in the window
  (UX-FOCUS-01). The Slint testing backend fires their accessible
  default actions and checks their stored effects.
- Windows accessibility: High Contrast (the Windows contrast palette
  drives text and the selected-key pair), "Animation effects" off
  (reactions jump to their final state) and text size (fonts and the
  appearance layout follow it, 150% included) are read from Windows
  at startup and again at every paint; `EK_HIGH_CONTRAST`,
  `EK_REDUCED_MOTION` and `EK_TEXT_SCALE` force each one on a bench.
- Selected-key text: white on the lit key reaches at least 4.5:1 in
  every material, sampled at the lit key's centre in the CPU render.
  Glass, Paper and Porcelain darken their accent fill until white
  passes; Ink's lit key is light by core design (the core ignores the
  accent for Ink keys), so its selected text is near-black ink there.
- Reaction numbers `on` / `press` / `glow` / `touch` are run by the shell
  with the times of `themes/<id>/theme.json` (as resolved in Cino UI
  `ui/theme-data.slint`); at rest nothing is drawn again.
- `listen_device_events(Never)` is kept, as in EasyKey 2.1.0, so winit
  raw input cannot make Windows bypass the app's own keyboard hook in
  this window. This is set in code, not yet proven with the real hook.

## What the core does not give yet

1. A CPU whole-window picture. `window::Painter` is GPU-only, so the
   fallback composites `material::surface` per item itself. Wanted:
   `draw::window::paint_cpu(&Window) -> Pixels` with the same item order
   and glass bending against the items below.
2. The theme table as data. Colours, corners and reaction times live in
   `themes/<id>/theme.json` and in Slint files; this shell copies the
   numbers. Wanted: a public `draw::theme(Kind, dark)` returning accent,
   ink, ink2, sheet, corners and press/on/off/linger times.
3. A readiness signal for `Painter::ready`. The shell can only ask again
   on the next frame; a callback or a blocking wait for one material
   would make first-frame timing honest.
4. The scene as a `What::Picture` is available, but the foot scene is
   used here as `Part::Scene`; a documented stage mapping (mode to
   `on`/`press`) would keep shells from re-deriving `Surface::stage`.

## Measured on this machine (26 Dec 2026, second pass)

One machine: Ryzen 7 7840HS host CPU, display is a Red Hat VirtIO GPU
DOD controller on a disconnected RDP session (1920x1080 at 64 Hz,
96 DPI = 100%, one monitor). This is not the Ryzen AI HX 370 machine
and not a real Radeon 780M/890M display path; no number below is
claimed for those. Windows 11 build 26300, release builds. The machine
was not freshly rebooted.

First-frame clock, fixed: the old internal line counted from
`run_trial_shell` (after host startup) and fired at `BeforeRendering`
with a CPU-fallback image, while the external measure counted from
process launch to a visible window - two different spans, which is
where the ~626 ms disagreement came from. `TrialPaint` now receives
the process-start instant from `main()` and labels its lines as
`BeforeRendering` (not presented), CPU vs GPU separately. External
numbers below poll the real window handle and require a PrintWindow
bitmap with real content (screen capture itself fails in this
session: `OSError: screen grab failed`).

| Measure | Result |
| --- | --- |
| First full frame, trial shell, wgpu backend default | visible median 2912 ms, full-frame median 3206 ms (5 runs: 3194-3213) |
| First full frame, trial shell, `WGPU_BACKEND=vulkan` | visible median 194 ms, full-frame median 461 ms (5 runs) |
| First full frame, EasyKey.exe feature build `--settings` | visible median 283 ms, full-frame median 547 ms (5 runs; first-ever launch 2074 ms) |
| Where the slow 3.1 s goes (trial shell, default backend) | backend selected 107 ms, window created 2828 ms, first core image (CPU fallback) ~3117 ms: wgpu adapter probing inside the first window creation on the VirtIO stack; naming a working backend drops window creation to ~110-120 ms. The shipped `select_backend` already names dx12 when a card is found, which is why the feature build is fast |
| First GPU core image | never observed in this session; every logged frame was `cpu-fallback` (Painter not ready at first paint, and no presented frames afterwards to retry on) |
| Private memory, trial shell open | 11.3, 11.1, 10.0, 10.1, 11.4 MB - median 11.1 MB (5 runs) |
| Private memory, feature build | tray-only 7.8-8.1 MB (3 runs); window open 13.1 MB; +60 s after 5th close 12.7 MB; +240 s 12.6 MB (the 2-minute self-restart of 2.1.0 is not in the trial path, so memory stays) |
| CPU at rest, feature build | 0 ms in 20 s with window open, and 0 ms in 20 s hidden (GetProcessTimes) |
| Exe / installer size | trial 13,224,960 B; EasyKey.exe with feature 22,781,952 B; EasyKey.exe shipped (no feature) 22,988,288 B; unsigned installer (`easykey2-setup.exe`, payload = shipped EasyKey.exe + x64 TIP, compressed) 21,646,848 B. The release installer could not be built here: `tools/package.py` needs a signing certificate and this machine has none in `CurrentUser\My` (`Cannot find path 'Cert:\CurrentUser\My\...'`), and the i686 target for `easykey-tip32.dll` is not installed, so the unsigned size understates the real one |
| UI code size | 1,574 lines (`easykey-ui-slint` lib+bin+Slint, `trial_shell.rs`, `trial_host.rs`) |

Frame pacing over 7 s of page/mode switching, and anything needing a
presented frame after the first (material/mode switching visuals,
real glass over a desktop, video), could not be measured in this
session: after the first frame the window receives no presented
frames here (PrintWindow still renders the Slint scene, but the core
image stays at its first CPU frame, e.g. the Appearance page keeps
the main-page core picture under its text). The bench driver
(`EK_TRIAL_BENCH_SWITCH=1` + `EK_TRIAL_FRAMES=1`) is in the trial
binary for a real desktop. 120 Hz is also unavailable: the only
display reports 64 Hz.

## Not tried yet

- The Ryzen AI HX 370 (Radeon 890M) machine, and the 7840HS machine
  with its real 780M display: this session ran on VirtIO. No spec
  machine pair, no released-EasyKey baseline on the same bench.
- Frame pacing (median, 1% low, >34 ms count) at 60 and 120 Hz.
- Live keyboard-only use, Narrator, and Vietnamese typing with
  EasyKey itself (UX-IME-01, UX-FOCUS-01): this session has no
  interactive input desktop - `SetForegroundWindow` returned 0,
  `GetForegroundWindow` 0, `SendInput` sent 0 events. UI Automation
  does see the tree (buttons with Vietnamese names, keyboard-focusable)
  and Invoke works (page/material switching responds), which is static
  evidence only. The raw-input/hook check stays unverified for the
  same reason; `listen_device_events(Never)` is kept in code.
- High contrast, reduced motion and text scale on a real Windows
  desktop: the code now reads all three from Windows (and the bench
  overrides above), but this session could not flip the real Windows
  switches, so the live switch-over is covered by forced-override
  tests, not by screenshots of the real settings. 150% text scale and
  125/150/200% DPI on a real display: single fixed 100% display here,
  so those are covered by layout/render tests, not by screenshots.
  Contrast is now sampled at the lit key's centre in the CPU render:
  the selected-key text pair reaches at least 4.5:1 in all four
  materials in light and dark (UX-CONTRAST-01); a GPU surface sample
  on a real display is still open.
- Glass over a real desktop and bending it: still not proven here.
  The code now sets the DWM `ClearGlass` backdrop and lays a
  `Ground::Clear` ground while Windows transparency is on, and goes
  solid when it is off, but this machine is a VirtIO/RDP display, so
  no screenshot here can show the desktop behind the window; that
  proof waits for a real desktop machine. `Ground::Clear` shows the
  desktop straight, as the spec allows; cards and keys bend what is
  below them inside the window.
- Reopening from the tray after closing: a second launch showed the
  window once; later cycles did not reliably re-show (the
  single-instance signal in `main.rs` holds the shipped window type,
  not the trial one). Fifth-open timing is therefore not claimed.
- 1,000-row scrolling with the wheel: the list loads (1,002 pairs)
  and UI Automation sees only ~10 realised rows (virtualised), but
  wheel input cannot reach the window in this session and Slint
  exposes no ScrollPattern, so smoothness is unverified.
- The signed release installer: blocked on a signing certificate
  (none on this machine) and the i686 TIP target; only the unsigned
  installer above was measured.
- Side-by-side composites for all four materials are in `renders/`
  (`side-m0..m3-*.png`): the window side is the Appearance page as
  captured in this session, so for Glass/Paper/Ink it documents the
  stale first-frame core picture (mean abs diff 10.9 / 26.4 / 18.9
  against the core renders; dark Ink 203 because the window never
  repainted dark), not a material match. Only the main-page
  Porcelain pair (`side-porcelain-light.png`, 1.96/255) is a
  like-for-like match.
