# PR 21 — checkpoint soát lần 7 (26/12/2026)

Lần 7 thay cho lần 5/6. Bản soát báo đã chạy b01034d trên Radeon 780M/D3D12 ở 200%, đúng kích thước và vật liệu hiện đủ. Đây là bằng chứng của bản cũ do người soát cung cấp, không phải ảnh tự chụp của checkpoint này. Giữ PR draft.

## Sửa theo mục 1–5

| Mục | Thay đổi trong nguồn | Cần kiểm thật |
|---|---|---|
| 1 | Chỉ main (mọi trang của cùng cửa sổ) và welcome được xin nền desktop Glass. ClearGlass WinUI dùng transparent brush giữ per-pixel alpha, thêm WCA_ACCENT_POLICY / ACCENT_ENABLE_BLURBEHIND (0 flags, 0 tint) như Cino UI. Reset khi đổi backdrop/destroy; khi native lỗi bỏ blur và nền đặc. Tray dùng Clear **chỉ ngoài khung/bóng**, material::ground bên trong luôn đặc; xoá glass_veil và test riêng theo đính chính. Convert và hotkey không xuyên desktop. | Cùng hai cửa sổ thật trên nền có chữ/hình, tối và sáng; kiểm tra chữ nền được blur, tray/convert/hotkey opacity, clear ngoài góc tray. |
| 1b | Cino UI cả root patch và standalone pin đúng 0b3b716634662e4fa1a0bc24370703beda8e4932. Hai lockfile chỉ thay SHA, không đổi các dependency khác. Commit 5053412 upstream sửa Paper Ground::None, 02d23d9 thêm test; không thêm đường vòng Paper. | Windows D3D12 Paper: mở, đổi trang, hover/press, không create_bind_group 4/3 và không DX12 unavailable. |
| 2 | Hiệu chỉnh vị trí baseline theo số đo của người soát: caption +2,5 DIP, home mode +1, row label/value +1, tray title +4, tray mode rows +2,5. Icon và vị trí vật liệu giữ nguyên. | Chụp ảnh thật để đánh giá offset, không coi giá trị nhập vào là số đo mới. |
| 3 | Giá trị MaterialRow 14, Từ/Sang 14/600. Font file thường có advance "Chuyển bằng phím" 127,036 DIP đúng với số đo mẫu 127, nhưng native đo 124; do đó thử hiệu chỉnh tracking nhãn thường 14 +13/1000 em (không đổi font size và tracking phím). Home mode lớn tracking -29 thay -44 theo số đo hẹp 3%. Không suy diễn font khác đã đúng; engine shaping/rasterization cần xác nhận. | So chiều rộng từng từ, đo baseline và kiểm tra không cắt chữ tại DPI/text-size khác. |
| 4 | Choice inline mũi tên xuống khi đóng/mở; swap 1 màu ink dùng body đúng từ convert.slint, tạo PNG từ vector nguồn, không dùng glyph trang settings. Hai thẻ convert và ô nội dung dài thêm 27 DIP, các nút/kiểu chữ/bỏ dấu thấp thêm 27, swap căn theo trung điểm, caption giữa toàn cửa sổ, label Bỏ dấu sang trái 5. Giữ kích thước 860×560 DIP. | So page0/tray/convert; kiểm các tương tác và ngôn ngữ. |
| 5 | Automation name nút thùng rác EN là Remove. | Narrator. |

## Kiểm ảnh

Từ artifact phiên bản **này** trên desktop Windows 11, 200% DPI, text size 100%, nền #808080:

```powershell
.\fixture\capture-stage2.ps1 -ScreensExe .\fixture\screens.exe -OutputDir C:\Temp\easykey-pr21-r7 -Variants page0,tray,convert
.\fixture\capture-stage2.ps1 -ScreensExe .\fixture\screens.exe -OutputDir C:\Temp\easykey-pr21-r7-glass -Variants page0,tray,convert,keys,welcome -OnlyMaterials glass -LiveGlass
.\fixture\capture-stage2.ps1 -ScreensExe .\fixture\screens.exe -OutputDir C:\Temp\easykey-pr21-r7-lists -Variants shortcuts-empty,shortcuts-edit,word-list -OnlyMaterials porcelain -Languages vi
```

Lượt đầu dùng reference fixture đúng dữ liệu (không 1.000 mục), giữ chính xác mẫu WebP của ba màn và dùng so-sanh.py nguyên bản với từng ngôn ngữ; chỉ đạt khi mỗi ảnh ≤0,3%, lưu đầy đủ ảnh ba cột và bảng số. Lượt Glass live thử riêng với EasyKey đang phát hành cùng desktop, có chữ/hình phía sau. Lượt list chụp cạnh bản cũ cùng dữ liệu như pr21-review5.md. Chỉ khi đạt mới chụp toàn bộ 228 ảnh, đo hiệu năng/bộ nhớ. Không dùng CPU render làm ảnh nghiệm thu.

Chưa chạy thật checkpoint này, chưa có số %. Foreground lens ở mục 6 vẫn cần bridge native XAML + core Droplet trước khi được coi là hoàn tất. Không giả hiệu ứng bằng ảnh nền hoặc chỉ khúc xạ vật liệu.

Kiểm nguồn local: cargo check Windows GNU standalone all-targets, app với và không WinUI đều đạt; 11 test harness CPU/font/viewport trên Linux (bỏ test veil sai yêu cầu) đạt. Guard kiểm nguyên range trước push. Không thay cho kiểm tra D3D12/blur/ảnh trên máy thật.
