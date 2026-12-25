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
`easykey2`, so the shipped shell builds exactly as before. The trial
binary is not EasyKey.exe: it does not touch the engine, the TIP, the
keyboard hook, the tray icon or any settings file. Setting changes are
printed (`int-setting-changed`, `shortcut-add`, ...), not stored.

## What is in

- Main window 440x528: mode keys V / EV / E, input method, encoding,
  shortcuts, convert, appearance rows, and the material scene at the foot
  of the window, staged by mode (V all, EV half, E bare material).
- Tray panel: three modes, convert, open EasyKey, update row. CPU picture
  only for now (see below).
- Shortcuts page: search, add, remove, a virtualised list; 1,000 rows
  with `EK_TRIAL_1000=1`. Text input is a plain Slint `TextInput`, so the
  field takes whatever the OS input method gives it.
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

## Not tried yet

- The two measurement machines of the spec as a pair (this run used one
  Ryzen 7 7840HS machine whose display is a VirtIO GPU, so the Radeon
  780M numbers are not claimed), and the Ryzen AI HX 370 machine at all.
- Frame pacing over 7 s of page/mode switching at 60 and 120 Hz.
- Memory in the tray, and 1 and 4 minutes after the fifth close
  (the trial has no tray host and no 2-minute restart).
- Narrator, high contrast, 150% text scale, 100-200% DPI and moving the
  window between monitors with different scaling.
- Glass bending the desktop itself: Windows does not give an app that
  picture, so the desktop shows through straight (`Ground::Clear`),
  while cards and keys bend what is below them inside the window.
- Typing Vietnamese into the shortcut fields with EasyKey itself
  (UX-IME-01), and the raw-input/hook check with the real hook.
- The installer size: only the single trial exe is measured.
