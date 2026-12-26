# PR 21 — checkpoint nguồn, yêu cầu 26/12/2026

**Chưa đạt cổng duyệt ảnh.** Đây là checkpoint của bước 1 và phần dựng trang đầu / panel khay của bước 2, không phải bản phát hành hoặc kết quả nghiệm thu. Dừng trước bước 3. Không dùng ảnh của commit cũ làm bằng chứng.

- EasyKey main: `85a49f6532bfdd3cb68a851b271e94ed48c001b3`, đã merge vào nhánh thử.
- Cino UI: `f6829fc0cf037a420077da1151f62269eb184f03`. Cả dependency git và patch crates.io trỏ tới một nguồn; patch chỉ cho bản thử.
- Bản mặc định vẫn không bật WinUI 3. Không thay engine, hook, TSF, file cài đặt.

## Đối chiếu với yêu cầu mới (tình trạng nguồn, chưa thử trên desktop Windows)

| Mục | Thay đổi | Chưa xác nhận |
|---|---|---|
| A | Kiểm tra Windows.System.DispatcherQueue.GetForCurrentThread; tạo DQTYPE_THREAD_CURRENT và giữ controller thread-local trước compositor | Clear thực sự, desktop đỏ/xanh, HRESULT |
| B | ResourceOverrides của ToggleButton, trong suốt ở trạng thái chọn/không chọn/hover/press/disabled | Màu và focus trên WinUI thật |
| C | Lấy một mẫu thời gian mỗi frame, dùng chung cho mặt phím và chuyển chữ khi spread đi qua ngưỡng | Tương phản ≤ 2 frame, video |
| D | Canvas CPU trạng thái cuối, bỏ pulse khi CPU/pending; cache lần vẽ; chuẩn bị pipeline các chất liệu sau khi painter sẵn sàng | Độ trễ, bộ nhớ do prewarm, CPU đo thật |
| E | Header tự vẽ, nút dưới vùng kéo; giữ đóng = ẩn | Hit-test nút, kéo/thu nhỏ, DPI |
| Trang đầu / tray | Kích thước, mode card, switch keys, hàng chọn tại chỗ, logo, nền/scene, các hàng theo thiết kế Slint, các font Be Vietnam Pro và glyph từ nguồn Cino UI | Cân chữ, line-height, seed/alpha, scroll/fade, focus, mô phỏng drop, chuyển động, sound, kiểu tray glass/ink, trạng thái note/update, Narrator, high contrast |

Font nằm trong thư mục `fonts` cạnh executable mẫu và app build thử; build script chép bốn font và OFL. Kiểm tra DirectWrite thật (không coi font URI được compile là đã được load). Bộ cài chưa được sửa; bản phát hành còn dùng crates.io. Các trang khác chưa tái dựng; màn Cài đặt mới chỉ là đường dẫn tạm tới hai màn cũ và sẽ làm đầy đủ ở bước 3 sau khi duyệt. Switch keys/convert vẫn đi vào callback hiện có. Tab group, drop, sound, bố cục cuộn hai lớp và fade edges chưa hoàn chỉnh; không tuyên bố đã giống từng pixel.

## Chụp và so ảnh giai đoạn 2

Windows 11, desktop tương tác, màn hình 200%, không RDP. Đặt đúng ngôn ngữ, năm ảnh mỗi tổ hợp: page0, note, tray, tray-note, tray-new. Tổng 60 ảnh (40 VI + 20 EN). Mẫu là client 880×1056 hoặc 736×760/840/1000. Dùng màn hình đủ lớn, nền xám #808080 và giữ cửa sổ không bị che.

```powershell
cd crates/easykey-ui-winui3
cargo build --locked --features winui3 --example screens
.\tools\capture-stage2.ps1 -ScreensExe .\target\debug\examples\screens.exe -OutputDir C:\Temp\easykey-stage2
```

Có thể chạy riêng `cargo run --locked --features winui3 --example screens -- reference still porcelain` hoặc thêm `tray note`, `tray new`, `dark`, `en`, `glass opaque`. Script sử dụng fixture từ pictures.rs, kiểm tra DPI/cỡ, chụp desktop bằng CopyFromScreen; chưa chạy ở môi trường này. Nếu không lấy được trên desktop, ghi lỗi, không tạo ảnh giả. Để kiểm tra app đầy đủ, chạy EasyKey với feature, đặt cùng settings, chụp tay các client tương ứng.

Tách 5 tên màn hình trên vào bản sao thư mục mẫu VI/EN rồi dùng `so-sanh.py` đi kèm ZIP của anh, giữ chính xác tên file .webp / .png, không đổi phép tính. Báo kết quả từng file, ngưỡng 0,3%. Các ảnh Kính mẫu nền đặc chỉ so với cùng điều kiện; cảnh Kính thật trong suốt phải so riêng trên **cùng hình nền đỏ rồi xanh**, và mẫu chữ/nét trong app phải ổn định, pattern bên trong app để kiểm tra mép kính. Không tính bằng ảnh PNG core (không có text và compositing desktop).

Hiện không có ảnh WinUI 3 tại checkpoint này, không có số % của script hay benchmark của hai GPU Ryzen. Cần chụp thật và duyệt trước khi tiếp tục bước 3.
