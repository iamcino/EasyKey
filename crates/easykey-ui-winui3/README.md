# EasyKey thử nghiệm WinUI 3

Từ gốc EasyKey, dùng hai thư mục đầu ra riêng. Runtime riêng để lại DLL bên cạnh exe, có thể làm sai phép thử dùng runtime hệ thống.

```powershell
cargo build --locked -p easykey2 --features winui3 --target-dir target/framework
cargo build --locked -p easykey2 --features winui3-bundled --target-dir target/bundled
```

Bản thử giữ tiến trình EasyKey và vòng lặp Slint của app cho các callback, icon và phần ngoài phạm vi. Khi bật feature, một luồng STA chạy Reactor. Thay đổi được chuyển về vòng lặp app, đi qua callback hiện có rồi mới cập nhật các cửa sổ qua ComponentCompletion. Lõi vẽ trong crate này ghim bằng git, tắt feature mặc định. Không dùng dependency git này cho bản phát hành.

## Chạy mẫu

Trong thư mục này, mở PowerShell ở desktop tương tác.

```powershell
cargo test --locked --features winui3 --all-targets
cargo run --locked --features winui3 --example panel
cargo run --locked --features winui3 --example screens -- ink dark en appearance
cargo run --locked --features winui3 --example screens -- glass shortcuts
cargo run --locked --features winui3 --example screens -- porcelain tray
cargo run --locked --features winui3 --example screens -- paper cpu
```

Mẫu screens dùng 1.000 mục trong RAM. Thử phím chuyển và chuyển mã trong app thật. Để lấy hình lõi, bật feature reference và đặt EASYKEY_REFERENCE_PNG tới một đường dẫn PNG riêng cho mỗi lần chạy. Mỗi lần vẽ sẽ ghi lại file đó. Không bật khi đo tốc độ.

## Bằng chứng

Xem [64 cặp ảnh và phép đo trên desktop](evidence/desktop/README.md) cho lượt mới. Các ảnh và log ngay dưới đây thuộc lượt đầu ở 83b0289.

Khi thử hook, chép binary thành `EasyKey\2.1.0\EasyKey.exe` trong thư mục thử rồi chạy `--smoke`. Nếu đặt `EasyKey.exe` bên ngoài cấu trúc phiên bản, bộ phát hiện Legacy nhận nhầm chính app. Chỉ gửi phím khi đúng PID đang có focus ở ô Nội dung.

Mẫu `screens` nhận thêm `glass opaque`, `contrast` và `still` để thử nền đặc, bảng màu tương phản và trạng thái cuối. Các cờ này chỉ tác động đến mẫu. App lấy tùy chọn từ Windows. Độ trong của Kính dùng WS_EX_LAYERED trên toàn cửa sổ nên cả chữ cũng chịu alpha. So hai nền trực tiếp bằng CopyFromScreen, giữ nguyên cửa sổ ở giữa hai lần chụp.

- sample.png và interactive.log ghi mẫu đầu. app.png và private.png là app chạy với hai cách cấp runtime. Các ảnh khác dùng screens.
- compare.log so RGB của 440 × 528 pixel kể từ (8, 31) trên ảnh chụp 456 × 567 với ảnh *-core.png cùng tên. Ảnh lõi lấy trước khi trình bày, không có chữ. So toàn vùng, không loại chữ. Không dùng kết quả này để kết luận về desktop trong suốt.
- preview.mp4 ghi cửa sổ mẫu qua PrintWindow ở 10 hình/giây. preview.log là thời điểm bấm qua UI Automation tính bằng ms. shortcuts.log ghi thao tác bằng ValuePattern và InvokePattern. Không dùng video này đo thời gian khung hình.
- UX-STATE-01 và UX-COLOR-01 có ảnh sáng/tối. UX-CONTRAST-01 mới có test cặp màu token. UX-TEXT-01 ở 150%, UX-FOCUS-01, UX-TARGET-01, UX-ANNOUNCE-01 với Narrator và UX-MOTION-01 trên Windows đều UNVERIFIED.
