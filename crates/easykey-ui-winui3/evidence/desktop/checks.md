# Thử trên desktop Windows 26300

Xeon E-2286M, Red Hat VirtIO GPU DOD, Direct3D 12 Microsoft Basic Render Driver (CPU), 100%. Runtime hệ thống 2.7.2.0. Mẫu screens dùng dữ liệu trong RAM. Telex và số đo bộ nhớ dùng EasyKey.exe.

## Kính

Đặt một cửa sổ riêng phía sau, đổi nền đỏ sang xanh khi giữ nguyên cửa sổ mẫu, chụp bằng CopyFromScreen. Điểm (3, 3) nằm ngoài cửa sổ. Điểm (35, 90) nằm trong vùng client. [Giá trị RGB](transparency.log).

| Cấu hình | Đỏ | Xanh | Điểm trong cửa sổ |
|---|---|---|---|
| Sáng | [Ảnh](check-glass-Red.png) | [Ảnh](check-glass-Blue.png) | 252/218/220 sang 217/218/255 |
| Tối | [Ảnh](check-glass-dark-Red.png) | [Ảnh](check-glass-dark-Blue.png) | 57/25/31 sang 22/25/66 |
| Sáng, opaque | [Ảnh](check-glass-opaque-Red.png) | [Ảnh](check-glass-opaque-Blue.png) | 250/252/255 cả hai |
| Tối, opaque | [Ảnh](check-glass-dark-opaque-Red.png) | [Ảnh](check-glass-dark-opaque-Blue.png) | 10/18/53 cả hai |

Painter nhận Ground::Clear(0.5). Reactor 0.101 vẫn có nền XAML đặc. DWM trộn HWND thật với desktop bằng alpha 220/255. Cả thanh tiêu đề và chữ cũng chịu alpha, nên không tương đương alpha riêng từng pixel của lõi. Không đưa ảnh desktop vào app. Chưa đo độ khúc xạ theo từng điểm. Mẫu opaque kiểm nhánh nền đặc. Đổi thiết lập Windows giữa phiên vẫn UNVERIFIED.

## Nhập liệu

[Log và SHA-256](telex.log), [debug](telex.png), [release](reltype.png). Gửi mã phím từng ký tự mỗi 140 ms ở chế độ V, Telex, kiểm tra PID và focus trước mỗi ký tự, đọc kết quả bằng UI Automation. Không nhập sẵn chữ có dấu. Bản debug đặt ngoài thư mục phiên bản bị bộ phát hiện Legacy nhận nhầm. Cùng binary dưới EasyKey\2.1.0 cho ra tiếng Việt. Release chạy --smoke cũng gõ được. Số đăng ký raw input là ảnh chụp tại thời điểm truy vấn sau khi gõ. Chưa thử phím vật lý hay TSF.

## Bàn phím và khả năng tiếp cận

- UX-FOCUS-01, UX-ANNOUNCE-01. [Tab, Shift+Tab và Enter](keyboard.log) trên [trang chính](focus-home.png), [panel](focus-tray.png), [giao diện](focus-appearance.png), [gõ tắt](focus-shortcuts.png). Tab đi qua một Pane không tên sau Expansion. Đã thêm tên cho ScrollViewer. Chưa xác nhận Narrator đọc tên mới. Win32_SoundDevice trả 0 thiết bị và MMDevices/Audio/Render có 0 đầu ra. Lượt mất focus dừng gửi phím và được thử lại. Chưa kiểm mọi hành động chỉ bằng phím.
- UX-CONTRAST-01. [Mẫu bảng màu tương phản](focus-contrast.png) và [vị trí lấy màu, RGB và tỷ lệ](contrast.log). Chữ V đạt 7,89:1 tại điểm đo, nhãn Switch keys đạt 16,29:1. Đây là bảng màu cấp trực tiếp cho mẫu. Chưa bật chế độ tương phản cao toàn Windows. Chưa xác nhận mọi trạng thái.
- UX-MOTION-01. Mẫu still, Enter trên EV, thêm một Present trong 2 giây sau thao tác. [Trạng thái cuối](still.png). Chưa thử ngắt giữa hoạt ảnh bằng thiết lập toàn Windows.
- UX-TEXT-01. [Bản thử tăng font TextBlock 1,5 lần](text150/), [trước](text150/before150.png) và [sau](text150/ink-dark-en-appearance.png). Không tăng TextBox. Chưa kiểm ở thiết lập hệ thống 150%. Test kích thước PNG CPU ở 100/125/150/200% không thay cho kéo qua màn hình thật.
- [Cuộn đến mục 1.000](bottom.png). 100 lệnh SetScrollPercent cách nhau ít nhất 25 ms, 4.466 ms tính cả chờ. UIA thấy ek1000 ở 100%. Chưa đánh giá mượt bằng phép đo khung hiển thị.
- [Video](changes.mp4) và [mốc thao tác](changes.log). 185 hình PrintWindow, 10 hình/giây, 18,5 giây. PrintWindow không ghi phép trộn desktop của DWM. Video và ảnh kiểm phím có trước chỉnh khoảng trống cho chữ lớn. [Test UI](tests.log).

## Đổi trang và chế độ trong mẫu release

[5 lượt](pace.log), [thời điểm nhận log](presents.csv). Mỗi lượt 7 giây, UI Automation bấm EV, Giao diện, về trang chính, E, Giao diện, về, V, Giao diện, về rồi lặp. Chờ ít nhất 75 ms giữa lệnh thành công. Lấy hiệu hai lần tiến trình quan sát nhận dòng Present OK liên tiếp. Dùng p99 theo thứ hạng làm ngưỡng 1% chậm. Có độ trễ ống log, thời gian nhập liệu và khoảng nghỉ giữa các thao tác. Khi đo còn có tác vụ chụp ảnh và biên dịch. Sau 5 lượt, mẫu không thoát trong 3 giây khi đóng nên trình thử dừng tiến trình, exit -1.

| Lượt | Số dòng Present | Trung vị ms | p99 ms | Khoảng >34 ms |
|---|---:|---:|---:|---:|
| 1 | 210 | 20,00 | 158,10 | 44 |
| 2 | 215 | 19,93 | 174,54 | 34 |
| 3 | 228 | 18,48 | 141,48 | 35 |
| 4 | 239 | 17,67 | 131,59 | 42 |
| 5 | 236 | 18,36 | 138,45 | 37 |
| Trung vị | 228 | 18,48 | 141,48 | 37 |

Win32_VideoController báo CurrentRefreshRate bằng 1. Chưa đo tốc độ khung thực ở 60/120 Hz. Một lần chụp Giấy mất cửa sổ sau Present, lần chạy lại có ảnh. Mẫu Giấy sáng VI gõ tắt có nền ngoài 111/127/143, lệch một đơn vị mỗi kênh so với màu đặt.
