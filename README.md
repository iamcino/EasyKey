<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/porcelain-dark.png">
  <img src="assets/logo/porcelain-light.png" width="96" alt="EasyKey">
</picture>

# EasyKey

Gõ tiếng Việt trên Windows. Bật một lần, rồi quên nó đi.

**Tiếng Việt** · [English](README.en.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/setup-dark-vi.webp">
  <img src="docs/images/setup-light-vi.webp" alt="Bộ cài EasyKey mùa Giáng sinh: chữ V đội mũ đỏ, ông già Noel dừng xe bên dưới">
</picture>

Chọn theme Giáng sinh, bộ cài thành hộp quà. Hết mùa, EasyKey trở lại theme cũ của bạn.

</div>

<div align="center">

### [Tải EasyKey](https://github.com/iamcino/EasyKey/releases/latest)

Phần lớn máy dùng `EasyKey-Setup-….exe`. Máy chip ARM dùng bản có đuôi `-arm64`.

[Hướng dẫn sử dụng](docs/huong-dan.md) · [Quyền riêng tư](docs/privacy.md)

</div>

> [!NOTE]
> EasyKey tự ký, không mua chứng chỉ, nên Windows sẽ hỏi lại khi bạn mở bộ cài: chọn **More info**, rồi **Run anyway**. Bộ cài cần quyền Admin. Máy đang bật Smart App Control không cài được, hãy dùng [EasyKey Legacy](https://github.com/iamcino/EasyKey-Legacy).

---

## Bạn cứ gõ

Một câu của bạn có thể vừa là tiếng Việt vừa là tiếng Anh. EasyKey có ba chế độ cho việc đó:

| | Chế độ | Dùng khi |
|:---:|---|---|
| **V** | Tiếng Việt | viết tiếng Việt |
| **EV** | Anh-Việt | viết lẫn hai thứ tiếng, từ tiếng Anh được giữ nguyên |
| **E** | Tiếng Anh | viết code, chơi game |

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/windows-dark-vi.webp">
  <img src="docs/images/windows-light-vi.webp" alt="Cửa sổ chính của EasyKey và bảng nhỏ ở khay hệ thống, theme Giáng sinh">
</picture>

</div>

`Alt+Z` chuyển qua lại giữa ba chế độ. EasyKey đọc cả từ đứng trước để chọn. Cùng bốn phím `test`:

- bạn gõ `banhs test`, ra **bánh tét**
- bạn gõ `bafi test`, ra **bài test**

Gõ theo Telex hay VNI đều được. Ra chữ Unicode, TCVN3 hoặc VNI Windows.

**Cũng có sẵn:** gõ tắt, chuyển mã văn bản cũ, chế độ riêng cho từng ứng dụng, chế độ game. Cách dùng nằm trong [hướng dẫn](docs/huong-dan.md).

## Vì sao nhẹ tay

- **Đi cùng đường với Windows.** EasyKey là một bàn phím thật của Windows, không xoá rồi gõ lại chữ của bạn. Chỗ nào Windows không cho đi đường đó, EasyKey mới đọc phím.
- **Một phím chưa tới 0,05 ms.** Lúc bạn không gõ, nó không dùng tới CPU.
- **Chạy trên cả x64 và ARM64.** App 32-bit và app từ Store cũng gõ được.

## Chữ của bạn là của bạn

Từ điển nằm trên máy. EasyKey không gửi đi thứ bạn gõ, không theo dõi, không quảng cáo. Trong ô mật khẩu, nó đứng yên. [Đọc kỹ hơn](docs/privacy.md).

## Dành cho người viết code

EasyKey viết mới hoàn toàn bằng Rust, từ [tài liệu](docs/README.md) và khoảng 1.000 ca gõ trong [`corpus`](corpus/README.md). Nó không dùng code của EasyKey Legacy.

| Thư mục | Có gì |
|---|---|
| `crates/easykey-engine` | engine gõ và từ điển |
| `crates/easykey-tip` | bàn phím của Windows (TSF) |
| `crates/easykey2` | app: cửa sổ, khay hệ thống, cài đặt |
| `crates/easykey-install`, `crates/easykey-setup` | bộ cài và cập nhật |
| `corpus` | các ca gõ và công cụ kiểm |

```bash
sh tools/check.sh                                  # engine và các ca gõ, trên máy nào cũng được
cargo build --release -p easykey2 -p easykey-tip   # chỉ trên Windows
```

Cách build, kiểm và phát hành: [docs/development.md](docs/development.md).

Thấy chữ nào ra sai? [Báo cho chúng tôi](https://github.com/iamcino/EasyKey/issues): các phím bạn gõ, chữ bạn muốn, và chữ đã ra.

## Giấy phép

[PolyForm Shield 1.0.0](LICENSE), mã nguồn công khai. Bạn và công ty bạn dùng miễn phí, kể cả để làm việc. Bạn được lấy tiền công cài đặt và hỗ trợ, nhưng không bán lại EasyKey hay làm sản phẩm cạnh tranh từ code này. Chi tiết: [COMMERCIAL.md](COMMERCIAL.md#dùng-cho-thương-mại).

Giao diện dùng [Cino UI](https://github.com/iamcino/Cino-UI), cùng tác giả. Danh sách từ tiếng Anh lấy từ SCOWL, theo [điều khoản riêng](crates/easykey-engine/data/SCOWL-COPYRIGHT).
