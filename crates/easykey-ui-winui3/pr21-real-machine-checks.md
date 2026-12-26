# Kiểm nghiệm PR 21 trên Windows 11, GPU thật

Giữ PR nháp; không merge. Đo chỉ khi cả bảy lỗi đã đạt. Dùng lại điểm mốc PR 20, không dùng kết quả VM cũ thay cho bất kỳ giá trị nào dưới đây.

## Trình tự

1. Cài Rust stable đủ mới cho lockfile, Windows App Runtime, Windows 11. Khởi động lại máy, kiểm tra rằng backend không phải Microsoft Basic Render Driver và không dùng RDP. Lưu phiên bản Windows, runtime, driver, màn hình, thiết lập tỷ lệ, tần số và commit.
2. Từ gốc repo:

   ```powershell
   cargo build --locked -p easykey2 --features winui3 --target-dir target/framework
   cargo build --locked -p easykey2 --features winui3-bundled --target-dir target/bundled
   cargo check --locked -p easykey2
   cd crates/easykey-ui-winui3
   cargo test --locked --features winui3 --all-targets
   cargo run --locked --features winui3 --example panel -- --glass
   cargo run --locked --features winui3 --example panel -- --glass --dark
   cargo run --locked --features winui3 --example screens -- glass
   ```

3. Đổi nền thật đỏ -> xanh, cửa sổ không di chuyển; ảnh cùng vị trí của nền/chữ/phím. Thử sáng/tối, thay Transparency effects khi đang mở. Nếu Clear chưa hoạt động sau 1 ngày, ghi API/HRESULT, ảnh và thử nghiệm; không quay lại HWND alpha.
4. Chạy app thật từ đường dẫn `EasyKey\2.1.0\EasyKey.exe` với `--tray`. Lần lượt mở panel, chính, Chuyển mã, hộp đổi phím; mở/đóng 5 lần. Mở rồi chờ 5 phút: PID không đổi; đóng hết rồi chờ 3 phút: PID đổi, private bytes về gần khay. Không đo lẫn cửa sổ Slint ngoài phạm vi.
5. Quay 60 fps ở cả 4 chất liệu, chuyển sáng/tối, chạy mẫu cả có và không có `still`. Đếm khung chữ khó đọc (tối đa 2). Chỉ trong lượt chẩn đoán, đặt `$env:EASYKEY_LOG_PRESENT="1"`, đứng yên 20 giây, xác nhận không có dòng Present OK mới. Xoá biến trước lượt đo.
6. Panel không caption/viền/bóng Windows; kéo chính bằng TitleBar, chỉ nút đóng. Kiểm bên cạnh khay, màn hình nhiều DPI, đóng khi bấm ngoài.
7. Text size thật 100/150/200%, 4 màn hình × Việt/Anh; DPI thật 100/125/150/200%, kéo sang màn hình khác DPI. Kiểm tra cỡ ô nhập, cuộn đến dòng 1.000, không cắt chữ. Bật high contrast và Narrator khi app đang mở, nghe tên/trạng thái ToggleButton. Dùng bàn phím để thêm/sửa/xoá; thử pointer tại 4 góc và tâm phím, giữ phím, rê qua và rời. Thử 3 ô với bàn phím vật lý: `tieengs vieetj`.
8. Kiểm lại lỗi 0x87d khi đổi swap chain, Giấy biến mất, mẫu không thoát sau 3 giây. Lưu bước tái hiện, ETW/trace, HRESULT hoặc mã thoát; không tuyên bố đã sửa chỉ dựa vào suy đoán.
9. Sau khi tất cả qua mới đo release, 5 lần/mỗi cấu hình/mỗi máy, lấy trung vị; cùng cách với bản EasyKey đang phát hành. Tắt tác vụ nền và cờ reference/log. Dùng cùng điểm bắt đầu/kết thúc và cùng màn hình/tần số cho cả toolkit.

## Bảng số đo (để trống cho đến khi chạy thật)

| Chỉ số | 7840HS / 780M WinUI | 7840HS bản phát hành | HX 370 / 890M WinUI (tháo eGPU) | HX 370 bản phát hành |
|---|---|---|---|---|
| Click khay -> khung đầy đủ lần 1 / 5 (ms) | Chưa đo | Chưa đo | Chưa đo | Chưa đo |
| 60 Hz, đổi trang/chế độ 7 s: p50, 1% chậm nhất, >34 ms | Chưa đo | Chưa đo | Chưa đo | Chưa đo |
| 120 Hz, đổi trang/chế độ 7 s: p50, 1% chậm nhất, >34 ms | Chưa đo | Chưa đo | Chưa đo | Chưa đo |
| Private bytes: khay, mở, 1 phút & 4 phút sau đóng lần 5 | Chưa đo | Chưa đo | Chưa đo | Chưa đo |
| CPU ms/20 s (khay, mở nhưng đứng yên) | Chưa đo | Chưa đo | Chưa đo | Chưa đo |
| Exe + runtime đã cài / kèm runtime / bộ cài (bytes) | Chưa đo | Chưa đo | Chưa đo | Chưa đo |
| Công sức (dòng UI, thời gian, chỗ đi vòng) | Chưa tổng hợp | Chưa tổng hợp | Chưa tổng hợp | Chưa tổng hợp |

Lưu 5 số đo thô, trung vị, phiên bản runtime hệ thống và kèm runtime riêng, ảnh/video, PID và trạng thái Slint có được khởi tạo hay không. Phần bộ nhớ kích hoạt Slint khi đổi phím/chuyển mã phải ghi riêng. Phép đo đúng frame hiển thị không dùng thời điểm nhận log stderr thay cho tốc độ màn hình.
