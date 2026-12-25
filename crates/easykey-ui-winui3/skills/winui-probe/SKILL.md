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
