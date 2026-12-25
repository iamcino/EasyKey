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
  EasyKey 2.1.0. Opens on a left click on the tray icon (in the feature
  build) and closes when it loses focus (`Focused(false)` -> `dismissed`).
- Shortcuts page: search (Rust filters the full list), add, edit (the
  Edit button loads the row, the Add button becomes Save), remove, a
  virtualised list; 1,000 rows with `EK_TRIAL_1000=1`. Text input is a
  plain Slint `TextInput`, so the field takes whatever the OS input
  method gives it.
- Appearance page: four materials (Porcelain, Glass, Paper, Ink), light /
  dark / automatic, Vietnamese / English; the whole window redraws.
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

## Measured on this machine (26 Dec 2026)

One machine only, display on a VirtIO GPU (the Radeon 780M numbers are
not claimed), Windows 11 build 26300, release builds, window at 125%
DPI (456x567 physical for the 440x528 window):

| Measure | Result |
| --- | --- |
| First frame, trial shell | 3110, 3125, 3136 ms (3 runs, median 3125) — slow; wgpu start on VirtIO |
| Window visible, trial shell | median 2926 ms (5 runs) |
| Private memory, trial shell open | about 11 MB (3 runs) |
| Private memory, EasyKey.exe feature build, window open 8 s | about 14.4 MB (1 run) |
| CPU at rest, window open | 0 ms in 5 s (1 run); dirty flag plus a stopped animation timer |
| Exe size | trial 13,007,872 B; EasyKey.exe with feature 22,567,424 B |

Not the spec table yet: no freshly rebooted machine, no 5-run medians
for memory, no 7 s frame pacing, no tray/after-close memory for the
feature build, no installer size.

## Not tried yet

- The two measurement machines of the spec as a pair (this run used one
  Ryzen 7 7840HS machine whose display is a VirtIO GPU, so the Radeon
  780M numbers are not claimed), and the Ryzen AI HX 370 machine at all.
- Frame pacing over 7 s of page/mode switching at 60 and 120 Hz.
- Memory in the tray, and 1 and 4 minutes after the fifth close
  (the 2-minute restart of EasyKey 2.1.0 is not in the trial path).
- Narrator, high contrast, 150% text scale, 100%, 150%, 200% DPI and
  moving the window between monitors with different scaling. Only
  125% was seen, from the window size above.
- Glass bending the desktop itself: Windows does not give an app that
  picture, so the desktop shows through straight (`Ground::Clear`),
  while cards and keys bend what is below them inside the window.
  Glass on a real window over a real desktop was not captured here;
  only the CPU renders and the porcelain window were.
- Typing Vietnamese into the shortcut fields with EasyKey itself
  (UX-IME-01), and the raw-input/hook check with the real hook. The
  backend keeps `listen_device_events(Never)` (the shipped shell's
  `OnlyTheTray` handler), and the feature build installs the real
  hook, but scripted input in this sandbox never reached the window
  (it would not take the foreground), so this stays unverified.
- A second start showing the existing window in the trial path: the
  single-instance signal in `main.rs` still holds the shipped window.
- The installer size: only the single exes are measured.
