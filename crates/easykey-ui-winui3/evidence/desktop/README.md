# WinUI 3 và texture Painter

[Kính, gõ Telex, bàn phím và video](checks.md)

UX-COLOR-01, UX-STATE-01. Mẫu screens, D3D12 Microsoft Basic Render Driver, Windows 26300, 100%. Ảnh trái chụp màn hình thật với cửa sổ xám RGB 112/128/144 phía sau. Ảnh phải là RGBA của Painter trước DXGI, chưa có chữ. Kính dùng alpha nhân trước nên trình xem PNG có thể làm tối màu. Không dùng ảnh phải để kết luận desktop trong suốt.

Vùng client bắt đầu ở (20, 43). Cửa sổ chính 440 × 528 trong ảnh 480 × 591. Panel 368 × 312 trong ảnh 408 × 375. Ô cột cuối đếm pixel RGB trùng trên cả vùng, gồm chữ và hiệu ứng nền. Ảnh tĩnh chưa xác nhận UX-FOCUS-01 hay UX-ANNOUNCE-01.

## Cửa sổ chính

| Chất liệu | WinUI | Lõi | Pixel trùng |
|---|---|---|---|
| Sứ sáng VI | ![porcelain-light-vi-home](porcelain-light-vi-home.png) | ![Painter](porcelain-light-vi-home-core.png) | 227195/232320 |
| Sứ sáng EN | ![porcelain-light-en-home](porcelain-light-en-home.png) | ![Painter](porcelain-light-vi-home-core.png) | 226794/232320 |
| Sứ tối VI | ![porcelain-dark-vi-home](porcelain-dark-vi-home.png) | ![Painter](porcelain-dark-vi-home-core.png) | 227195/232320 |
| Sứ tối EN | ![porcelain-dark-en-home](porcelain-dark-en-home.png) | ![Painter](porcelain-dark-vi-home-core.png) | 226794/232320 |
| Kính sáng VI | ![glass-light-vi-home](glass-light-vi-home.png) | ![Painter](glass-light-vi-home-core.png) | 1/232320 |
| Kính sáng EN | ![glass-light-en-home](glass-light-en-home.png) | ![Painter](glass-light-vi-home-core.png) | 1/232320 |
| Kính tối VI | ![glass-dark-vi-home](glass-dark-vi-home.png) | ![Painter](glass-dark-vi-home-core.png) | 0/232320 |
| Kính tối EN | ![glass-dark-en-home](glass-dark-en-home.png) | ![Painter](glass-dark-vi-home-core.png) | 0/232320 |
| Giấy sáng VI | ![paper-light-vi-home](paper-light-vi-home.png) | ![Painter](paper-light-vi-home-core.png) | 227195/232320 |
| Giấy sáng EN | ![paper-light-en-home](paper-light-en-home.png) | ![Painter](paper-light-vi-home-core.png) | 226794/232320 |
| Giấy tối VI | ![paper-dark-vi-home](paper-dark-vi-home.png) | ![Painter](paper-dark-vi-home-core.png) | 227195/232320 |
| Giấy tối EN | ![paper-dark-en-home](paper-dark-en-home.png) | ![Painter](paper-dark-vi-home-core.png) | 226794/232320 |
| Mực sáng VI | ![ink-light-vi-home](ink-light-vi-home.png) | ![Painter](ink-light-vi-home-core.png) | 227195/232320 |
| Mực sáng EN | ![ink-light-en-home](ink-light-en-home.png) | ![Painter](ink-light-vi-home-core.png) | 226794/232320 |
| Mực tối VI | ![ink-dark-vi-home](ink-dark-vi-home.png) | ![Painter](ink-dark-vi-home-core.png) | 227195/232320 |
| Mực tối EN | ![ink-dark-en-home](ink-dark-en-home.png) | ![Painter](ink-dark-vi-home-core.png) | 226794/232320 |

## Panel

| Chất liệu | WinUI | Lõi | Pixel trùng |
|---|---|---|---|
| Sứ sáng VI | ![porcelain-light-vi-tray](porcelain-light-vi-tray.png) | ![Painter](porcelain-light-vi-tray-core.png) | 112570/114816 |
| Sứ sáng EN | ![porcelain-light-en-tray](porcelain-light-en-tray.png) | ![Painter](porcelain-light-vi-tray-core.png) | 112442/114816 |
| Sứ tối VI | ![porcelain-dark-vi-tray](porcelain-dark-vi-tray.png) | ![Painter](porcelain-dark-vi-tray-core.png) | 112570/114816 |
| Sứ tối EN | ![porcelain-dark-en-tray](porcelain-dark-en-tray.png) | ![Painter](porcelain-dark-vi-tray-core.png) | 112442/114816 |
| Kính sáng VI | ![glass-light-vi-tray](glass-light-vi-tray.png) | ![Painter](glass-light-vi-tray-core.png) | 1/114816 |
| Kính sáng EN | ![glass-light-en-tray](glass-light-en-tray.png) | ![Painter](glass-light-vi-tray-core.png) | 1/114816 |
| Kính tối VI | ![glass-dark-vi-tray](glass-dark-vi-tray.png) | ![Painter](glass-dark-vi-tray-core.png) | 0/114816 |
| Kính tối EN | ![glass-dark-en-tray](glass-dark-en-tray.png) | ![Painter](glass-dark-vi-tray-core.png) | 0/114816 |
| Giấy sáng VI | ![paper-light-vi-tray](paper-light-vi-tray.png) | ![Painter](paper-light-vi-tray-core.png) | 112570/114816 |
| Giấy sáng EN | ![paper-light-en-tray](paper-light-en-tray.png) | ![Painter](paper-light-vi-tray-core.png) | 112442/114816 |
| Giấy tối VI | ![paper-dark-vi-tray](paper-dark-vi-tray.png) | ![Painter](paper-dark-vi-tray-core.png) | 112570/114816 |
| Giấy tối EN | ![paper-dark-en-tray](paper-dark-en-tray.png) | ![Painter](paper-dark-vi-tray-core.png) | 112442/114816 |
| Mực sáng VI | ![ink-light-vi-tray](ink-light-vi-tray.png) | ![Painter](ink-light-vi-tray-core.png) | 112570/114816 |
| Mực sáng EN | ![ink-light-en-tray](ink-light-en-tray.png) | ![Painter](ink-light-vi-tray-core.png) | 112442/114816 |
| Mực tối VI | ![ink-dark-vi-tray](ink-dark-vi-tray.png) | ![Painter](ink-dark-vi-tray-core.png) | 112570/114816 |
| Mực tối EN | ![ink-dark-en-tray](ink-dark-en-tray.png) | ![Painter](ink-dark-vi-tray-core.png) | 112442/114816 |

## Gõ tắt

| Chất liệu | WinUI | Lõi | Pixel trùng |
|---|---|---|---|
| Sứ sáng VI | ![porcelain-light-vi-shortcuts](porcelain-light-vi-shortcuts.png) | ![Painter](porcelain-light-vi-shortcuts-core.png) | 226194/232320 |
| Sứ sáng EN | ![porcelain-light-en-shortcuts](porcelain-light-en-shortcuts.png) | ![Painter](porcelain-light-vi-shortcuts-core.png) | 225902/232320 |
| Sứ tối VI | ![porcelain-dark-vi-shortcuts](porcelain-dark-vi-shortcuts.png) | ![Painter](porcelain-dark-vi-shortcuts-core.png) | 226194/232320 |
| Sứ tối EN | ![porcelain-dark-en-shortcuts](porcelain-dark-en-shortcuts.png) | ![Painter](porcelain-dark-vi-shortcuts-core.png) | 225902/232320 |
| Kính sáng VI | ![glass-light-vi-shortcuts](glass-light-vi-shortcuts.png) | ![Painter](glass-light-vi-shortcuts-core.png) | 0/232320 |
| Kính sáng EN | ![glass-light-en-shortcuts](glass-light-en-shortcuts.png) | ![Painter](glass-light-vi-shortcuts-core.png) | 0/232320 |
| Kính tối VI | ![glass-dark-vi-shortcuts](glass-dark-vi-shortcuts.png) | ![Painter](glass-dark-vi-shortcuts-core.png) | 0/232320 |
| Kính tối EN | ![glass-dark-en-shortcuts](glass-dark-en-shortcuts.png) | ![Painter](glass-dark-vi-shortcuts-core.png) | 0/232320 |
| Giấy sáng VI | ![paper-light-vi-shortcuts](paper-light-vi-shortcuts.png) | ![Painter](paper-light-vi-shortcuts-core.png) | 226194/232320 |
| Giấy sáng EN | ![paper-light-en-shortcuts](paper-light-en-shortcuts.png) | ![Painter](paper-light-vi-shortcuts-core.png) | 225902/232320 |
| Giấy tối VI | ![paper-dark-vi-shortcuts](paper-dark-vi-shortcuts.png) | ![Painter](paper-dark-vi-shortcuts-core.png) | 226194/232320 |
| Giấy tối EN | ![paper-dark-en-shortcuts](paper-dark-en-shortcuts.png) | ![Painter](paper-dark-vi-shortcuts-core.png) | 225902/232320 |
| Mực sáng VI | ![ink-light-vi-shortcuts](ink-light-vi-shortcuts.png) | ![Painter](ink-light-vi-shortcuts-core.png) | 226194/232320 |
| Mực sáng EN | ![ink-light-en-shortcuts](ink-light-en-shortcuts.png) | ![Painter](ink-light-vi-shortcuts-core.png) | 225902/232320 |
| Mực tối VI | ![ink-dark-vi-shortcuts](ink-dark-vi-shortcuts.png) | ![Painter](ink-dark-vi-shortcuts-core.png) | 226194/232320 |
| Mực tối EN | ![ink-dark-en-shortcuts](ink-dark-en-shortcuts.png) | ![Painter](ink-dark-vi-shortcuts-core.png) | 225902/232320 |

## Giao diện

| Chất liệu | WinUI | Lõi | Pixel trùng |
|---|---|---|---|
| Sứ sáng VI | ![porcelain-light-vi-appearance](porcelain-light-vi-appearance.png) | ![Painter](porcelain-light-vi-appearance-core.png) | 227899/232320 |
| Sứ sáng EN | ![porcelain-light-en-appearance](porcelain-light-en-appearance.png) | ![Painter](porcelain-light-en-appearance-core.png) | 227723/232320 |
| Sứ tối VI | ![porcelain-dark-vi-appearance](porcelain-dark-vi-appearance.png) | ![Painter](porcelain-dark-vi-appearance-core.png) | 227899/232320 |
| Sứ tối EN | ![porcelain-dark-en-appearance](porcelain-dark-en-appearance.png) | ![Painter](porcelain-dark-en-appearance-core.png) | 227723/232320 |
| Kính sáng VI | ![glass-light-vi-appearance](glass-light-vi-appearance.png) | ![Painter](glass-light-vi-appearance-core.png) | 0/232320 |
| Kính sáng EN | ![glass-light-en-appearance](glass-light-en-appearance.png) | ![Painter](glass-light-en-appearance-core.png) | 0/232320 |
| Kính tối VI | ![glass-dark-vi-appearance](glass-dark-vi-appearance.png) | ![Painter](glass-dark-vi-appearance-core.png) | 0/232320 |
| Kính tối EN | ![glass-dark-en-appearance](glass-dark-en-appearance.png) | ![Painter](glass-dark-en-appearance-core.png) | 0/232320 |
| Giấy sáng VI | ![paper-light-vi-appearance](paper-light-vi-appearance.png) | ![Painter](paper-light-vi-appearance-core.png) | 227899/232320 |
| Giấy sáng EN | ![paper-light-en-appearance](paper-light-en-appearance.png) | ![Painter](paper-light-en-appearance-core.png) | 227723/232320 |
| Giấy tối VI | ![paper-dark-vi-appearance](paper-dark-vi-appearance.png) | ![Painter](paper-dark-vi-appearance-core.png) | 227899/232320 |
| Giấy tối EN | ![paper-dark-en-appearance](paper-dark-en-appearance.png) | ![Painter](paper-dark-en-appearance-core.png) | 227723/232320 |
| Mực sáng VI | ![ink-light-vi-appearance](ink-light-vi-appearance.png) | ![Painter](ink-light-vi-appearance-core.png) | 227899/232320 |
| Mực sáng EN | ![ink-light-en-appearance](ink-light-en-appearance.png) | ![Painter](ink-light-en-appearance-core.png) | 227723/232320 |
| Mực tối VI | ![ink-dark-vi-appearance](ink-dark-vi-appearance.png) | ![Painter](ink-dark-vi-appearance-core.png) | 227899/232320 |
| Mực tối EN | ![ink-dark-en-appearance](ink-dark-en-appearance.png) | ![Painter](ink-dark-en-appearance-core.png) | 227723/232320 |
