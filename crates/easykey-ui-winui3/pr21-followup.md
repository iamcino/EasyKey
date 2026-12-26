# PR 21 — lượt vá theo hướng dẫn 26/12/2026

**Trạng thái: bản vá ứng viên, chưa đạt nghiệm thu, PR vẫn nháp.** Nhánh ban đầu
`trial/ui-winui3` tại 629563e, đã merge main (d7c144a, PR 20) vào nhánh cục bộ.
Không sửa lõi vẽ Cino UI 34a6b395, engine, TIP, hook (ngoài những thay đổi có
sẵn từ merge main); không viết lại lịch sử. Không merge PR vào main.

## Bảy lỗi

| # | Phần sửa | Trạng thái nghiệm thu |
|---|---|---|
| 1 Kính | Vendored Reactor 0.101.0 + giấy phép; Clear bỏ nền Border đặc, dùng ICompositionSupportsSystemBackdrop với brush 0 alpha và DWM. Xoá glass.rs, không còn alpha toàn HWND. Mẫu riêng `panel -- --glass [--dark]`. | Mã kiểm tra kiểu được; chưa chạy Clear, sáng/tối hoặc toggle Windows trên máy thật. Nếu Clear thất bại, giữ nền XAML đặc và log lỗi, không dùng opacity giả. |
| 2 tự khởi động | HWND của hai cửa sổ dùng AtomicIsize; IsWindowVisible kiểm trên shell thread, xoá HWND khi NCDESTROY/kết thúc STA. | Chưa thử PID 5 phút mở và 3 phút đóng trên GPU thật. |
| 3 --tray | SwitchKeys khởi tạo cửa sổ Slint khi cần; mở WinUI khởi động timer có kiểm tra đang chạy, không gọi make_windows. Convert đi theo đường cũ. | Chưa thử app thật, 5 lần, hộp đổi phím hay trả VRAM. |
| 4 chữ chậm | Không timeout 120 Hz nữa; quan sát Rendering khi có pulse hoặc đang đợi pipeline; Present(0); fallback CPU khi Painter chưa ready, timeout không chặn; khi bitmap/texture thay đổi mới vẽ. | Cross-check kiểu đã qua; chưa so video still/60fps, chuỗi Present hay lỗi GPU. Present(0) chưa bảo đảm không bao giờ block driver. |
| 5 chrome | Panel bỏ WS_CAPTION/thickframe/sysmenu/min/max, WS_EX_TOOLWINDOW, framechange, corner preference và nonclient rendering; main dùng TitleBar và tắt min/max. Tray dùng Clear + Ground::None (lõi ghim thực sự hỗ trợ, có test upstream); CPU ghép alpha thẳng bằng surface. | Test CPU alpha qua; chưa thử HWND, focus, shadow, khi tắt transparency/contrast, hoặc titlebar trên desktop thật. |
| 6 cỡ chữ | Snapshot từ `cino_ui::windows::text_scale_factor()`, cập nhật từ WM_SETTINGCHANGE, chung phép tính scale cho hình/toạ độ control; ScrollViewer khi cao hơn viewport; hàng ảo và TextBox tăng cỡ. | Test hình học 200% + DPI qua; chưa thử cài đặt thật ở 100/150/200%, VI/EN, kéo màn hình. |
| 7 phản ứng và Narrator | ToggleButton cho lựa chọn bền vững; pointer Border bắt toạ độ và chạy pulse khi nhấn, action khi thả đúng vùng, bàn phím dùng tâm. Thêm surface hàng Home, bỏ các Brush Fluent của Button thường bằng ResourceOverrides. | Một phần; Reactor 0.101 chỉ hỗ trợ ResourceOverrides trên Button/Expander, chưa có trên ToggleButton/TextBox. Không mở rộng fork ngoài Clear theo giới hạn; nền chọn/hover của ToggleButton cần giải quyết và thử. Đối chiếu ảnh core và WinUI ở lượt 629563e: ba Well trong Mực tối gần như không có viền trong cả hai; ghi thiếu độ tách bề mặt trong lõi, không tự vẽ viền riêng. Chưa nghe Narrator, chạy CRUD bằng bàn phím hoặc kiểm thử pointer thật. |

## Kiểm tra

- Đã kiểm tra chéo Rust 1.95 cho crate riêng:
  `cargo check --locked --manifest-path crates/easykey-ui-winui3/Cargo.toml --features winui3 --all-targets --target x86_64-pc-windows-gnu`.
  Lệnh thành công, bao gồm hai ví dụ và test targets; **không phải chạy test/WinUI trên Windows**.
- Trích nguyên phần Canvas CPU, theme và 6 test không cần Windows vào harness tạm,
  dùng chính Cino UI ghim; chạy trên Linux: 6 passed, 0 failed (alpha, geometry,
  contrast, CPU selection, timing, DPI size). Không phải 6 test giao diện thật.
- Đã qua kiểm tra chéo app `cargo +stable check --locked -p easykey2 --features winui3 --target x86_64-pc-windows-gnu` với Rust 1.101.0 và MinGW resource tools. Không phải build release/link/chạy Windows. Lockfile app cần Rust >= 1.96 vì parlance. Kiểm tra chéo mặc định (không feature WinUI) cũng thành công: `cargo +stable check --locked -p easykey2 --target x86_64-pc-windows-gnu`. Hành vi runtime mặc định chưa được thử.
- Chưa có Windows 11 GPU thật, chưa chụp ảnh hoặc quay video lượt vá; các
  chứng cứ ở 629563e trong PR cũ không được đổi thành chứng cứ của lượt này.
- Không phát hành exe/runtime mới và không ghi số đo suy đoán. Xem
  [ma trận kiểm nghiệm](pr21-real-machine-checks.md) để làm đúng bảy tiêu chí
  và chạy hai máy Ryzen trước khi so với Slint.
- Không kết luận về 0x87d, cửa sổ Giấy biến mất hay timeout thoát mẫu: cần tái hiện thật.
- Cần xác nhận với Cino nếu mở rộng ResourceOverrides của ToggleButton ngoài patch Clear.

### Đối chiếu riêng Mực tối (bằng chứng cũ, không phải lần chạy bản vá)

[Ảnh core 440 × 528](evidence/desktop/ink-dark-vi-shortcuts-core.png) và
[ảnh WinUI cùng màn hình](evidence/desktop/ink-dark-vi-shortcuts.png) ở
629563e cho thấy ba ô Tìm / Viết tắt / Nội dung gần như hòa vào nền ngay cả
trong ảnh core không chữ. Đây là vấn đề độ phân biệt của bề mặt `Part::Well`
Mực tối, không nên thay bằng viền Fluent. Cần lõi cải thiện token/surface Well
hoặc có hình đối chiếu mới chỉ rõ sai lệch trước khi sửa vỏ.
