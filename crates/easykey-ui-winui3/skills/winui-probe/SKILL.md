---
name: winui-probe
description: Verify the experimental EasyKey WinUI renderer on a Windows desktop.
---

Use an interactive desktop. Session 0 painted a texture but DXGI returned 0x887A0022. Require a screenshot, Present and SetSwapChain results. Check the adapter and loaded XAML module.

## Regression checks

- Lost window during repeated changes. Replacing a swap chain on each frame coincided with two native exceptions (0x87d). Keep one chain per extent, import its current buffer, restore PRESENT and attach once. Repeat evidence/preview.log and check the process stays alive. The underlying native fault remains UNVERIFIED.
- Dark Ink selection had white text over a pale fill. Resolve fill and on-fill together. Check all eight token pairs and capture selected controls in both themes (UX-CONTRAST-01, UX-STATE-01).
- Scaled CPU shadows need physical stride and scaled padding. Check the 64 × 40 logical fixture at 125% yields 80 × 50 pixels.

For UX-ANNOUNCE-01 and UX-FOCUS-01, inspect the accessibility tree and traverse the live UI. ValuePattern skips the input hook. Check raw registrations and separately type with EasyKey enabled. Report unavailable observations as UNVERIFIED.

## Desktop, typing and scaling regressions

- False Telex failure. An unversioned EasyKey.exe matches the legacy guard and suppresses composition. Stage the same binary under EasyKey\2.1.0\EasyKey.exe. Compare hashes and input against the unversioned launch. Check foreground HWND, process and Expansion focus before each virtual key. Read back the value and the registration count separately. Never change the guard or feed precomposed characters.
- False transparent glass. A clear Painter texture still sits on an opaque XAML island. Capture the screen over two changing windows of known color, sample the same client point, and repeat with transparency disabled. PrintWindow alone cannot see DWM compositing. Check both themes, including the contrast of text affected by whole-window alpha.
- Excess DPI scaling. The panel applies composition scale to a physical texture. Invert that scale on the chain. Verify physical dimensions separately from live transitions across displays.
- Clipped English text at 150%. Equal material slots cut off Porcelain and a fixed title margin crowded the modes. Reserve width for the longest name and leave vertical room for the title. Repeat both languages at 150%, checking the last glyph and the gap to the next key (UX-TEXT-01).
- Stale accessibility preferences. Sampling only when opening leaves an active pulse and backdrop unchanged. Forward settings notifications on the owning STA, stop the pulse and recheck the opaque and high-contrast states while open. A forced sample is not evidence for the OS notification.
