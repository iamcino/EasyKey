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
cargo run --locked --features winui3 --example panel -- --glass
cargo run --locked --features winui3 --example panel -- --glass --dark
cargo run --locked --features winui3 --example screens -- ink dark en appearance
cargo run --locked --features winui3 --example screens -- glass shortcuts
cargo run --locked --features winui3 --example screens -- porcelain tray
cargo run --locked --features winui3 --example screens -- paper cpu
```

Mẫu screens dùng 1.000 mục trong RAM. Thử phím chuyển và chuyển mã trong app thật. Để lấy hình lõi, bật feature reference và đặt EASYKEY_REFERENCE_PNG tới một đường dẫn PNG riêng cho mỗi lần chạy. Mỗi lần vẽ sẽ ghi lại file đó. Không bật khi đo tốc độ.

## Bằng chứng

Xem [64 cặp ảnh và phép đo trên desktop](evidence/desktop/README.md) cho lượt mới. Các ảnh và log ngay dưới đây thuộc lượt đầu ở 83b0289.

Khi thử hook, chép binary thành `EasyKey\2.1.0\EasyKey.exe` trong thư mục thử rồi chạy `--smoke`. Nếu đặt `EasyKey.exe` bên ngoài cấu trúc phiên bản, bộ phát hiện Legacy nhận nhầm chính app. Chỉ gửi phím khi đúng PID đang có focus ở ô Nội dung.

Mẫu `screens` nhận thêm `glass opaque`, `contrast` và `still` để thử nền đặc, bảng màu tương phản và trạng thái cuối. Các cờ này chỉ tác động đến mẫu. App lấy tùy chọn từ Windows. Bản 629563e từng dùng WS_EX_LAYERED (cả chữ chịu alpha). Bản vá mới dùng `SystemBackdrop::Clear` của [Reactor vendored](../../vendor/windows-reactor-0.101.0/EASYKEY-PATCH.md), bỏ nền đặc XAML và gán brush alpha 0; khi không dùng Kính thì trả lại nền đặc. Kiểm chứng trực tiếp trên Windows 11 sáng/tối với hai nền đỏ/xanh; không dùng lại các ảnh cũ làm bằng chứng bản vá. Khi đổi chất liệu/sáng tối, kiểm tra `still` trước rồi có phản ứng, và quay 60fps. Để kiểm đếm Present trong 20 giây đứng yên, có thể bật `$env:EASYKEY_LOG_PRESENT = "1"` cho lượt chẩn đoán; tắt biến khi đo hiệu năng.


- sample.png và interactive.log ghi mẫu đầu. app.png và private.png là app chạy với hai cách cấp runtime. Các ảnh khác dùng screens.
- compare.log so RGB của 440 × 528 pixel kể từ (8, 31) trên ảnh chụp 456 × 567 với ảnh *-core.png cùng tên. Ảnh lõi lấy trước khi trình bày, không có chữ. So toàn vùng, không loại chữ. Không dùng kết quả này để kết luận về desktop trong suốt.
- preview.mp4 ghi cửa sổ mẫu qua PrintWindow ở 10 hình/giây. preview.log là thời điểm bấm qua UI Automation tính bằng ms. shortcuts.log ghi thao tác bằng ValuePattern và InvokePattern. Không dùng video này đo thời gian khung hình.
- UX-STATE-01 và UX-COLOR-01 có ảnh sáng/tối. UX-CONTRAST-01 mới có test cặp màu token. UX-TEXT-01 ở 150%, UX-FOCUS-01, UX-TARGET-01, UX-ANNOUNCE-01 với Narrator và UX-MOTION-01 trên Windows đều UNVERIFIED.

## Lượt sửa PR 21 tiếp theo

Xem [bảng trạng thái sửa](pr21-followup.md) và [ma trận kiểm nghiệm](pr21-real-machine-checks.md). Không đánh dấu đạt trước lượt thực nghiệm trên hai máy GPU thật. CI vẫn chỉ chạy job `winui3`.

### Yêu cầu thay thế 26/12/2026

Xem [checkpoint giai đoạn 2](pr21-stage2-review.md). Các bằng chứng cũ không xác nhận checkpoint này. Dừng trước các trang con cho tới khi duyệt ảnh thực tế.

Cino subsequently authorized proceeding with the rest of the screens before reviewing images. See [full trial / outstanding acceptance](pr21-review.md). Old checkpoint documentation remains historical.
