# Quyền riêng tư

**Tiếng Việt** · [English](#privacy)

EasyKey đọc phím bạn gõ để đặt dấu, và chỉ để làm việc đó. Không thứ gì bạn gõ rời khỏi máy.

## EasyKey không làm

- Không gửi đi phím, chữ, từ điển, bảng gõ tắt hay tên ứng dụng bạn dùng.
- Không theo dõi, không đếm người dùng, không quảng cáo, không tài khoản.
- Không bỏ dấu, không gõ tắt và không nhớ từ trong ô mật khẩu. Khi chưa chắc một ô có phải ô mật khẩu hay không, EasyKey đứng yên.
- Không ghi chữ bạn gõ vào nhật ký.

## Khi nào EasyKey dùng mạng

Chỉ để tìm và tải bản mới, từ GitHub và GitLab. Yêu cầu đó không kèm thông tin nào về bạn hay máy của bạn, nhưng như mọi trang web, GitHub và GitLab thấy địa chỉ mạng của bạn. Tắt được ở Cài đặt › Hệ thống › **Tự kiểm tra bản mới**. Khi đó EasyKey chỉ dùng mạng lúc bạn bấm kiểm tra.

## Những gì nằm trên máy

| Dữ liệu | Ở đâu |
|---|---|
| Cài đặt, bảng gõ tắt, lựa chọn của từng ứng dụng | Registry, `HKCU\Software\EasyKey2` |
| Từ riêng, nếu bạn bật | `%LOCALAPPDATA%\EasyKey\private-dictionary.tsv` |
| Từ trả lại bằng Esc, nếu bạn bật | `%LOCALAPPDATA%\EasyKey\learned-words.tsv` |
| Nhật ký kỹ thuật: số của ứng dụng đang chạy, kiểu gõ, chế độ, lỗi. Không có chữ bạn gõ | `%LOCALAPPDATA%\EasyKey\tip-ipc.log`, tối đa khoảng 256 KB |
| Bản cập nhật vừa tải | `%LOCALAPPDATA%\EasyKey\update` |
| Nhật ký cập nhật: giờ, số phiên bản, lỗi | `%LOCALAPPDATA%\EasyKey\update.log` và `%ProgramFiles%\EasyKey\update.log`, mỗi tệp tối đa 256 KB |

Khi gỡ EasyKey, bạn chọn giữ hay xoá các dữ liệu này.

## Điều bạn nên biết

- Một bộ gõ của Windows chạy bên trong từng ứng dụng bạn gõ vào. Ở đó EasyKey giữ từ đang gõ dở và bảng gõ tắt. Từ riêng chỉ có mặt dưới dạng mã băm, nên không đọc lại được từ file lỗi của ứng dụng.
- Ứng dụng khác chạy bằng tài khoản Windows của bạn có thể đọc các file ở trên, như mọi file khác của bạn.

Ai cũng xem được mã nguồn. Phần gọi mạng nằm ở [`fetch.rs`](../crates/easykey-install/src/win/fetch.rs), phần nhận ra ô mật khẩu ở [`password_win.rs`](../crates/easykey2/src/password_win.rs).

---

# Privacy

EasyKey reads your keys to put the marks in place, and for nothing else. Nothing you type leaves your computer.

## What EasyKey does not do

- It does not send keys, text, dictionaries, shortcuts or the names of your apps.
- It does not track or count its users. It has no ads and no accounts.
- It adds no marks, expands no shortcuts and remembers no words in password fields. When it is not sure what a field is, it stands aside.
- It writes nothing you type into a log.

## When EasyKey uses the network

Only to look for a new version and to download it, from GitHub and GitLab. The request says nothing about you or your computer, but GitHub and GitLab see your network address, as every website does. You can turn this off in Settings › System › **Check for updates automatically**. EasyKey then uses the network only when you click to check.

## What stays on your computer

| Data | Where |
|---|---|
| Settings, shortcuts, the choice for each app | Registry, `HKCU\Software\EasyKey2` |
| Your own words, if you turn them on | `%LOCALAPPDATA%\EasyKey\private-dictionary.tsv` |
| Words taken back with Esc, if you turn that on | `%LOCALAPPDATA%\EasyKey\learned-words.tsv` |
| A technical log: process numbers, input method, mode, errors. Nothing you typed | `%LOCALAPPDATA%\EasyKey\tip-ipc.log`, up to about 256 KB |
| The update just downloaded | `%LOCALAPPDATA%\EasyKey\update` |
| The update log: time, version numbers, errors | `%LOCALAPPDATA%\EasyKey\update.log` and `%ProgramFiles%\EasyKey\update.log`, up to 256 KB each |

When you remove EasyKey, you choose to keep or delete this data.

## Good to know

- A Windows keyboard runs inside each app you type into. There EasyKey holds the word in progress and your shortcuts. Your own words are there only as hashes, so a crash file of the app does not show them.
- Other programs under your Windows account can read the files above, like all your files.

The source is open to read. The network code is in [`fetch.rs`](../crates/easykey-install/src/win/fetch.rs), the detection of password fields in [`password_win.rs`](../crates/easykey2/src/password_win.rs).
