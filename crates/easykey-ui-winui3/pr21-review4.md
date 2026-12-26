# PR 21 — sửa theo bản soát lần 4 (26/12/2026)

Checkpoint nguồn; **giữ draft**. Chưa chạy Windows 11/GPU thật; không có kết quả phần trăm ảnh, không có số đo tốc độ hoặc bộ nhớ.

## Thay đổi

| Mục soát | Thay đổi trong nguồn | Cần kiểm trên Windows |
|---|---|---|
| 1 | Bỏ Well của Mực ngay tại Canvas.layer và helper không sửa nhầm layer trước. | Tất cả màn có Well, đặc biệt tray, convert, list, welcome, choice. |
| 2 | Tray Kính/Mực dùng Frame, nền và scene cắt theo khung bo (Mực 14px), viền 1px; cảnh mờ 0,45 khi có note ở mọi chất liệu. Hình nền clip dùng CPU pixels chung, upload picture premultiplied cho GPU. | So ảnh cả nền đặc và trong suốt; sắc độ và khung thật cần đối chiếu. |
| 3 | Nhãn chữ tắt 600 trên nền ink 6%; count, tìm kiếm khi >8 mục, hint, lỗi màu danger, ví dụ ngang, ba nút có mũi tên. ScrollView native ẩn thanh Fluent, dùng chrome thanh cuộn kit; chỉ dựng các hàng hiện trong viewport + overscan, không tạo 1.000 hàng native. | Thử 1.000 dòng, kéo thanh, wheel, focus/keyboard/Delete, Enter thêm/sửa, empty/search/error. |
| 4 | Nút Dán primary khi trống, Sao chép disabled khi chưa có kết quả, placeholder, wording VI/EN, ghi chú encoding đích và nền hover phẳng cho Swap. | Tương tác clipboard và kiểm layout. |
| 5 | Logo welcome theo đúng material, sáng/tối. | 4 chất liệu × màu. |
| 6 | Viền thường và focus theo token words, Mực dùng underline; yêu cầu focus thông qua ElementRef và effect khi mở; Enter trong list, chuyển từ ô chữ tắt sang ô thay vào. | Focus thật, IME/Enter cùng bàn phím vật lý. |
| 7 | Bo núm Giấy 2/Noel 7/Tết 4, lớp màu inset 1,5 (Mực 0), alpha/mix theo SwitchFace. | Chuyển động và khung tại 200%. |
| Fixture | keys Ctrl+Alt+Shift, page2 2 game/4 ứng dụng, page7 0/0, welcome 2.1.0. | Chụp theo ma trận. |

CI 51902076202 của aa46a25: test/check Windows, build app và fixture đều thành công; đóng gói lỗi vì target/trial/fonts không tồn tại, chưa upload artifact. Workflow mới chép font được track trong repo trực tiếp vào cả hai thư mục cạnh EXE và kiểm tra cả 4 TTF / OFL trước khi upload. Chưa chạy CI của checkpoint này. Runtime Windows App Runtime tương thích 2.x, tối thiểu 2.6.4.

Kiểm nguồn mới: cross-check Windows GNU standalone all-targets, easykey2 với và không WinUI; 11 test CPU/font/viewport trên Linux (harness tách logic không phụ thuộc Windows). Chưa chạy test native Windows mới.

## Kiểm ảnh bắt buộc

Sau khi có artifact từ commit này, Windows 11 desktop tương tác, 200%, nền #808080, đặt đúng text size. Từ thư mục artifact:

```powershell
.\fixture\capture-stage2.ps1 -ScreensExe .\fixture\screens.exe -OutputDir C:\Temp\easykey-pr21-first -Variants page0,tray
.\fixture\capture-stage2.ps1 -ScreensExe .\fixture\screens.exe -OutputDir C:\Temp\easykey-pr21-full
```

Lượt đầu 24 ảnh, lượt đầy đủ 228 ảnh; so bằng so-sanh.py của bộ ảnh tham chiếu. Không dùng hình render CPU thay cho ảnh chụp cửa sổ. Báo số từng ảnh và giữ các ảnh lệch. Hướng dẫn real-machine riêng có thêm keyboard, video và các yêu cầu GPU.

## Còn mở

- Giọt Kính phải bẻ cong **cả chữ và icon native XAML bên dưới**. Painter hiện chỉ bẻ hình vật liệu nằm trong texture, không được coi là hiệu ứng foreground hoàn chỉnh. Cần triển khai capture/composite foreground thực sự và thử D3D12 trên Windows.
- Ảnh chưa đạt điều kiện 0,3%; chưa có benchmark. Chỉ đo sau khi ảnh đạt.
- Author guard: bốn commit cũ dùng Proton đúng quy tắc nhà Cino. Main f0c9e5f đã nhận đủ sáu email và các cặp GitHub được phép. Giữ lịch sử cũ, không rewrite; commit mới dùng Cino <duongtheson@proton.me> cho cả author/committer. Chỉ push nhanh tiến nhánh thử; không sửa main.
