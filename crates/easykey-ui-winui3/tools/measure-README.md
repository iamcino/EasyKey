# PR 21 — Gói đo lần 10 / review 10 benchmark

Giải nén artifact EasyKey-WinUI3-review10-measure vào một thư mục riêng, không
giải nén vào bộ EasyKey đang cài. Dùng Windows 11, phiên desktop thật, không RDP.
Gói chứa EasyKey 2.1.0 phát hành (sao chép từ bộ cài xác minh SHA256 trong CI),
WinUI release profile tự chứa Windows App Runtime 2.6.4 và PresentMon 2.6.1. Không dùng EXE trial để đo.

Mở PowerShell trong thư mục đã giải nén, chạy:

    pwsh -NoProfile -ExecutionPolicy Bypass -File .\run-measure.ps1

Không cần tài khoản thử. Script đóng EasyKey 2.x đã cài theo cơ chế quit của app,
lưu các giá trị registry và icon riêng tư vào LocalAppData, dùng cấu hình Paper,
sáng, tiếng Việt và ba chế độ; khôi phục trong finally rồi mở lại bản cũ. Nếu
không nhận diện được hoặc không thể đóng an toàn, script dừng trước khi sửa cấu
hình. Không gõ hay chỉnh cài đặt trong khi đo. Nếu biểu tượng bị ẩn sau mũi tên
khay, mở menu overflow khi cần; script không đo nếu không tìm được đúng icon.
Lần đầu có thể thử một cặp diagnostic:

    pwsh -NoProfile -ExecutionPolicy Bypass -File .\run-measure.ps1 -Runs 1 -CiProbe

Chạy 5 cặp ở từng tần số thực 60 và 120 Hz. Chuyển tần số bằng Settings
Windows giữa hai lượt; kiểm tra machine.json. Gửi results-….zip, không gửi
thư mục khôi phục riêng tư. Đo lần đầu frame hoàn chỉnh cần bằng chứng ảnh/video
độc lập; first displayed Present không thay thế chỉ số đó. Probe runner chỉ để
kiểm tra công cụ, không phải kết luận F2. Trong -CiProbe, khi không mở được
từ khay, script ghi lỗi (danh sách cửa sổ và ảnh chẩn đoán) rồi thử tiến
trình thứ hai --settings. Mọi lần mở được gắn nhãn tray-double-click hoặc
ci-second-process-settings. Không tính cách thứ hai là thời gian từ khay.
completedRuns là số lượt đủ mẫu frame; exerciseCompletedRuns là số lượt
đã đi hết các thao tác. Máy thật không dùng fallback, không gửi ảnh desktop
riêng tư (chỉ client của cửa sổ thử nếu an toàn). C chưa được triển khai.

Ctrl+C sẽ đi qua finally. Nếu tắt cưỡng bức tiến trình, tắt máy đột ngột hoặc
khôi phục lỗi, bản sao lưu vẫn còn trong LocalAppData. Đóng ứng dụng đo rồi chạy
lệnh sau trên chính tài khoản đó trước khi dùng lại EasyKey:

    pwsh -NoProfile -ExecutionPolicy Bypass -File .\run-measure.ps1 -Recover

Do not share the private recovery directory or its contents.
