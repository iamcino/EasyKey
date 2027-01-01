# Hướng dẫn sử dụng EasyKey

**Tiếng Việt** · [English](guide.md)

[Cài đặt](#cài-đặt) · [Ba chế độ](#ba-chế-độ) · [Kiểu gõ](#kiểu-gõ) · [Sửa chữ](#sửa-chữ-vừa-gõ) · [Gõ tắt](#gõ-tắt) · [Từ riêng](#từ-riêng) · [Từng ứng dụng](#từng-ứng-dụng) · [Chuyển mã](#chuyển-mã) · [Cập nhật](#cập-nhật-và-gỡ) · [Khi có trục trặc](#khi-có-trục-trặc)

## Cài đặt

1. Tải bộ cài ở trang [Releases](https://github.com/iamcino/EasyKey/releases/latest). Phần lớn máy dùng `EasyKey-Setup-….exe`, máy chip ARM dùng bản có đuôi `-arm64`.
2. Mở file vừa tải. Khi Windows hỏi lại, chọn **More info**, rồi **Run anyway**: EasyKey tự ký, không mua chứng chỉ, nên Windows chưa biết tác giả.
3. Chọn giao diện bạn thích, rồi cài. Bộ cài cần quyền Admin.

EasyKey nằm ở khay hệ thống, cạnh đồng hồ. Bấm vào biểu tượng để đổi chế độ, chuyển mã hoặc mở cửa sổ chính. Các cài đặt khác nằm ở dòng **Cài đặt** trong cửa sổ chính.

> [!IMPORTANT]
> Máy đang bật **Smart App Control** không cho phần mềm tự ký chạy. Trên máy đó hãy dùng [EasyKey Legacy](https://github.com/iamcino/EasyKey-Legacy).

### Đang dùng EasyKey Legacy

Mở EasyKey Legacy bản 1.6.8 trở lên một lần. Sau đó, ở cửa sổ chào mừng hoặc Cài đặt › Hệ thống, chọn mang cài đặt từ EasyKey Legacy. EasyKey cho xem trước kiểu gõ, bảng gõ tắt và lựa chọn từng ứng dụng sẽ mang sang. Không ưng thì bấm **Hoàn tác** ở cùng chỗ đó.

## Ba chế độ

| Biểu tượng | Chế độ | Dùng khi |
|:---:|---|---|
| **V** | Tiếng Việt | viết tiếng Việt |
| **EV** | Anh-Việt | viết lẫn hai thứ tiếng, từ tiếng Anh được giữ nguyên |
| **E** | Tiếng Anh | viết code, hoặc không cần dấu |

`Alt+Z` chuyển lần lượt V, EV, E. Đổi phím ở cửa sổ chính, dòng **Chuyển bằng phím**. Bạn dùng được cả tổ hợp chỉ có phím giữ, như `Ctrl+Alt+Shift`.

Không cần Anh-Việt? Bật **Chỉ dùng 2 chế độ Anh và Việt** trong Cài đặt › Cách gõ.

## Kiểu gõ

| Muốn có | Telex | VNI |
|---|---|---|
| sắc, huyền, hỏi, ngã, nặng | `s` `f` `r` `x` `j` | `1` `2` `3` `4` `5` |
| â, ê, ô | `aa` `ee` `oo` | `a6` `e6` `o6` |
| ơ, ư | `ow` `uw` | `o7` `u7` |
| ă | `aw` | `a8` |
| đ | `dd` | `d9` |
| bỏ dấu thanh | `z` | `0` |

Gõ dấu ở cuối chữ hay giữa chữ đều được: `tieengs` và `tieesng` cùng ra **tiếng**. Simple Telex hiện gõ giống Telex.

Trong Cài đặt › Cách gõ:

- **Gõ thông minh** (đang bật): chỉ bỏ dấu khi đúng chính tả.
- **Sửa lại từ trước khi đã rõ** (đang bật, trong Từ riêng): `its khi` thành **ít khi**.
- **Dấu kiểu mới**: hoà, thuý thay cho hòa, thúy.
- **Đặt dấu tự do**: gõ phím dấu ở bất kỳ đâu trong chữ.

## Sửa chữ vừa gõ

- `Esc` trả lại đúng các phím bạn đã gõ: **việt** thành `vieetj`. Vừa bấm phím cách xong vẫn trả lại được.
- `Backspace` xoá từng chữ cái. Xoá xong gõ tiếp, dấu vẫn được đặt đúng.
- Gõ sai dấu thì gõ tiếp dấu đúng: `caafns` ra **cấn**. Từ đã gõ xong cũng sửa được: đưa con trỏ về cuối từ, rồi gõ dấu khác.
- Gõ phím dấu hai lần để bỏ dấu: `mass` ra **mas**.

## Gõ tắt

Thêm chữ tắt trong Cài đặt › Gõ tắt › **Bảng gõ tắt**, ví dụ `ko` thành **không**. Gõ chữ tắt, rồi phím cách, Enter hoặc dấu câu. Dấu ngoặc và gạch dưới đứng sát chữ tắt vẫn được giữ: `{ko}` ra **{không}**. Chữ tắt có thể chứa dấu, ví dụ `k/c`.

- **Lưu** và **Nạp** đưa bảng sang máy khác. File là văn bản thường, mỗi dòng một chữ: `ko:không`.
- **Tự viết hoa theo từ gõ tắt**: `Ko` ra **Không**, `KO` ra **KHÔNG**.
- **Gõ nhanh**, phụ âm đầu và phụ âm cuối: `cc` ra **ch**, `f` ra **ph**, `g` cuối chữ ra **ng**. Ba mục này tắt sẵn.

## Từ riêng

EasyKey không biết tên riêng hay thuật ngữ của bạn. Mở **Danh sách từ riêng**, rồi chọn cho từng từ:

- **Giữ như gõ**: luôn để nguyên, như `iphone`.
- **Tiếng Việt**: luôn nhận là tiếng Việt, như **đắk**.

**Nhớ từ bạn trả lại bằng Esc** để EasyKey lần sau ưu tiên tiếng Anh cho từ đó. Mục này tắt sẵn, và danh sách chỉ nằm trên máy bạn.

Muốn mang từ riêng sang máy khác, bấm **Lưu** trong Cài đặt › Từ riêng, rồi **Nạp** file đó ở máy kia. File chữ thường, mỗi dòng một từ, cũng nạp được.

## Từng ứng dụng

EasyKey nhớ chế độ và bảng mã của từng ứng dụng. Trong Cài đặt › Ứng dụng, dòng **Đang gõ trong** cho biết ứng dụng bạn vừa dùng, và cho chọn:

- **Gõ**: như bình thường.
- **Game**: mọi phím đi thẳng vào game. Bấm Enter mở khung chat thì gõ được tiếng Việt, gửi xong EasyKey lại đứng yên.
- **Tắt**: EasyKey không đụng tới phím nào ở đó.

Một số trình giữ mật khẩu đã để sẵn ở **Tắt**, vài game ở **Game**.

## Chuyển mã

Mở **Chuyển mã** từ khay hoặc cửa sổ chính, dán văn bản cũ vào. EasyKey tự nhận ra TCVN3, VNI Windows hay Unicode tổ hợp, rồi chuyển sang bảng mã bạn chọn. Có thể đổi chữ hoa, chữ thường hoặc bỏ dấu.

Đặt **Phím chuyển mã nhanh** trong Cài đặt › Cách gõ nếu bạn hay làm việc này: sao chép, bấm phím, rồi dán.

## Cập nhật và gỡ

EasyKey kiểm tra bản mới lúc mở và mỗi 6 giờ. Có bản mới thì biểu tượng ở khay hiện mũi tên. Bấm **Cập nhật** ở cửa sổ chính, hoặc bấm chuột phải vào biểu tượng ở khay rồi chọn **Cập nhật lên** bản đó. Cũng ở menu này, **Kiểm tra cập nhật** tìm bản mới ngay lúc bấm. Bạn chưa bấm thì chưa có gì được cài. Muốn tắt việc này, vào Cài đặt › Hệ thống.

Muốn EasyKey tự lo hết, bật **Tự cài bản mới** ở cùng chỗ đó. Windows hỏi quyền một lần. Từ đó bản mới được cài lúc bạn không dùng máy.

Gỡ EasyKey trong phần ứng dụng của Windows. Cài đặt và bảng gõ tắt được giữ lại, trừ khi bạn chọn xoá.

## Khi có trục trặc

| Bạn thấy | Hãy thử |
|---|---|
| Không gõ được dấu trong một ứng dụng | Xem **Đang gõ trong** ở Cài đặt › Ứng dụng: dòng đó nói rõ lý do |
| Không gõ được trong ứng dụng chạy quyền Admin | Bật **Chạy với quyền Admin** trong Cài đặt › Hệ thống |
| Không gõ được ở đâu cả | Tắt EasyKey Legacy: EasyKey đứng yên khi Legacy đang chạy |
| Cập nhật không được | Đọc lý do ở Cài đặt › Hệ thống rồi bấm **Thử lại**, hoặc **Mở trang tải** để tải bằng trình duyệt. Chi tiết nằm trong `%LOCALAPPDATA%\EasyKey\update.log` và `%ProgramFiles%\EasyKey\update.log` |
| Chữ ra hai lần dấu | Tắt bộ gõ khác, như UniKey hay EVKey |
| Chữ thành ký tự lạ trong phần mềm cũ | Chọn bảng mã đúng với phông chữ: TCVN3 cho `.VnTime`, VNI Windows cho `VNI-Times` |
| Một từ tiếng Anh cứ bị bỏ dấu | Bấm `Esc` ngay sau từ đó, hoặc thêm vào từ riêng với **Giữ như gõ** |

Vẫn chưa được? [Báo cho chúng tôi](https://github.com/iamcino/EasyKey/issues): các phím bạn gõ, chữ bạn muốn, chữ đã ra, và tên ứng dụng.
