# EasyKey's local windows-reactor 0.101.0 patch

Source: crates.io `windows-reactor` 0.101.0, upstream windows-rs commit
`ac9f713f12ba61f08ad93636c7b5d602988b8320`. The original MIT and Apache-2.0
licenses are included.

The trial extends the public window API with `SystemBackdrop::Clear` and `SystemBackdrop::ClearGlass` (legacy backdrop blur requested only by main/welcome). For
that value the existing opaque Border style is removed and the XAML backdrop is
set to null. The window is queried for `Microsoft.UI.Composition.ICompositionSupportsSystemBackdrop`
and receives a transparent Windows.UI.Composition color brush. DWM blur-behind
uses a region outside the client rectangle; a subclass erases the HWND with
zero-alpha black and restores that configuration when DWM changes. The subclass
and custom brush are removed when changing back to a normal backdrop.

The small ABI projection in `src/native/winui/window/clear.rs` was checked
against the Microsoft.UI.winmd from the published Reactor revision, and the
Windows.UI.Composition binding in windows-rs. The composition region is released
after the DWM call. No opacity is set on the whole window.

References: [WinUIEx TransparentTintBackdrop](https://github.com/dotMorten/WinUIEx/blob/main/src/WinUIEx/TransparentTintBackdrop.cs)
and [Microsoft WinUI 3 transparency discussion](https://learn.microsoft.com/en-sg/answers/questions/1463839/how-to-make-winui-3-window-transparent).

Real Windows 11 light/dark, DWM, and accessibility behaviour still require
interactive testing. Do not publish this fork as a release dependency.

## Follow-up, 26/12/2026
The Clear path first obtains or creates the OS Windows.System.DispatcherQueue
on its STA and retains the controller for the lifetime of that thread. The
separate WinUI dispatcher queue is not a substitute.

The control contract extensions are intentionally narrow: ToggleButton accepts
ResourceOverrides, IsTabStop and Padding; TextBox accepts ResourceOverrides
and the existing Control FontFamily, FontSize and Foreground dependency
properties. They use the existing native ResourceOverrides implementation and
Control statics ABI, not a new proprietary renderer or HWND-wide opacity.
Real runtime template, accessibility and compositor acceptance are still due.

Review 7: ClearGlass combines the existing transparent WinUI CompositionBrush with the same WCA_ACCENT_POLICY/ACCENT_ENABLE_BLURBEHIND as Cino UI, resolving the native entrypoint dynamically. Tray retains unblurred per-pixel outer alpha and an opaque material inside. Blur re-applies on WM_DWMCOMPOSITIONCHANGED and is disabled on detach/failure. Native Windows verification is still required.
