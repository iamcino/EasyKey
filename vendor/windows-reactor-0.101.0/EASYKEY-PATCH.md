# EasyKey's local windows-reactor 0.101.0 patch

Source: crates.io `windows-reactor` 0.101.0, upstream windows-rs commit
`ac9f713f12ba61f08ad93636c7b5d602988b8320`. The original MIT and Apache-2.0
licenses are included.

The only extension to the public window API is `SystemBackdrop::Clear`. For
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
