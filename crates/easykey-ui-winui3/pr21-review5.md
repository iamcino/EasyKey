# PR 21 — checkpoint soát lần 5, 26/12/2026

Bám yêu cầu pr21-lan-5.md và mốc Cino UI f6829fc; giữ PR nháp. Chưa có ảnh chụp Windows 11 thật từ checkpoint này.

## Sửa nguồn

1. Chuyển mã: hai TextBox trực tiếp trên thẻ, không Well, không viền hoặc underline Mực. Inset trái/trên 2 điểm; tên đọc màn hình khác placeholder ("Văn bản cần chuyển"/"Kết quả"). Màu placeholder dùng ink2.
2. Danh sách: dòng độc lập 36, gõ tắt 44; tô fill 18% cho mục đang sửa và highlight từ shell (so đúng dạng "trigger › replacement"); hover nền Material.hover; focus viền 1px words; Delete/Backspace, native button và hover thùng rác Fluent.delete 16px với danger-text; ellipsis phần thay vào; kết quả tìm rỗng không hiện câu thừa. Vẫn chỉ hiện viewport + overscan.
3. Khôi phục câu trống riêng bảng gõ tắt; những bảng khác dùng "Chưa có mục nào".
4. Kính tray trong suốt: riêng nhánh clear vẽ veil OKLCH của MaterialGround ở clarity 0.5 và phủ gradient trắng 155° alpha 0.32/0.09 về 0 ở 42%; không lấy ảnh ground đặc rồi giảm alpha. Frame clip/scene/note giữ như lần 4. Kiểm tra nguồn CPU 2x.
5. Ô một dòng inset ngang 10 điểm; Enter ở ô chữ tắt chuyển ô thứ hai chỉ khi trống, nếu có thì submit; Cinder words tối #f49648.

Test/check: cross-check standalone Windows GNU và app có/không feature WinUI; 12 test CPU/font/viewport/veil thuần Linux. Kiểm native focus, clipboard, hover, IME và hình thật chưa thực hiện.

## Bước lấy ảnh đúng yêu cầu

Windows 11 tương tác 200% display scaling, desktop #808080, text size 100%, không RDP. Vật liệu Kính cửa sổ chính opaque như ref; Kính khay trong suốt thử cùng nền. Từ thư mục artifact:

```powershell
.\fixture\capture-stage2.ps1 -ScreensExe .\fixture\screens.exe -OutputDir C:\Temp\easykey-pr21-first -Variants page0,tray,convert
.\fixture\capture-stage2.ps1 -ScreensExe .\fixture\screens.exe -OutputDir C:\Temp\easykey-pr21-lists -Variants shortcuts-empty,shortcuts-edit,word-list -OnlyMaterials porcelain -Languages vi
```

Lượt đầu 36 ảnh; tách bản sao những file mẫu tương ứng trong hai thư mục anh-vi/anh-en (không sửa ảnh), chạy so-sanh.py nguyên bản theo từng thư mục, lưu mọi dòng % lệch và ảnh ba cột. Sau khi đạt 0,3% từng ảnh mới chụp đủ 228 ảnh (bỏ -Variants). Lượt list là 6 ảnh ngoài bộ ref: bảng trống, bảng đang sửa (script bấm dòng đầu), danh sách >8 dòng, sáng/tối. Kiểm ảnh bấm sửa thật có hai trường được điền; chạy song song EasyKey hiện tại với đúng dữ liệu ko/không, dc/được, vn/Việt Nam; danh sách từ giữ như gõ: iphone, mask, its, hello, chrome, github, windows, fluent, keyboard, easykey, cino, linux. Chụp cặp thực tế. Không tự dựng ảnh thay cửa sổ thật.

## Còn mở

- Giọt kính foreground: core có sẵn Droplet và live::gpu::Painter::look/lens nhưng cần compositing RGB(A) của **cả native XAML TextBlock/Image lẫn nền** trước shader; SwapChainPanel chỉ có material. windows-reactor hiện chưa có capture RenderTargetBitmap cho lớp UI; cần bridge riêng bắt pixel foreground đã layout, trộn premultiplied với texture vật liệu, áp lens vào region theo tọa độ/DPI, hiển thị trên cùng mà không làm méo/phá hit-test; phải xác nhận tính đúng/thời gian trên Windows GPU. Không gọi nền kính hiện tại là đã triển khai giọt foreground.
- Chưa có % lệch, ảnh thật và benchmark. Không dùng ảnh CPU core làm ảnh nghiệm thu. CI Windows prior b01034d không thay cho checkpoint mới.
