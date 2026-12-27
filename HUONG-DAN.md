# Hướng dẫn Outtake

Tên Outtake chỉ là tên tạm, đổi lúc nào cũng được.

## Cài

**Linux:** giải nén `outtake-…-linux-x86_64.tar.gz`, mở terminal trong thư mục đó, chạy `./install.sh`. App hiện trong menu ứng dụng. Cập nhật thì làm y vậy với bản mới. Gỡ: `./install.sh --remove`.

**Windows:** chạy `outtake-…-windows-x64-setup.exe`. App chưa ký số nên Windows có thể báo màn hình xanh SmartScreen: bấm **More info** rồi **Run anyway**.

Đổi sang tiếng Việt: bánh răng ở góc trên bên phải, mục **Language**. Cửa sổ quay dùng cùng ngôn ngữ ở lần mở sau.

## Quay

Bấm **Quay** trong app, hoặc bấm chuột phải vào biểu tượng Outtake rồi chọn **Quay**. Cửa sổ quay chạy riêng, phần dựng không cần mở.

1. **Chọn màn hình.** Trên Zorin, máy sẽ hiện hộp hỏi chia sẻ màn hình nào. Chọn xong, tích **Remember this selection** rồi bấm **Share** để lần sau khỏi hỏi lại.
2. **Bật phím tắt trong game.** Bấm `…` ở góc trên của cửa sổ quay, bật **Ghi vào phím tắt của máy**. App thêm ba phím vào Cài đặt của GNOME, bạn đổi được trong đó.

| Phím trên Linux | Phím trên Windows | Việc |
| --- | --- | --- |
| `Super+F9` | `Ctrl+Shift+F9` | Quay và dừng |
| `Super+F10` | `Ctrl+Shift+F10` | Lưu khoảnh khắc vừa qua |
| `Super+F8` | `Ctrl+Shift+F8` | Đánh dấu đoạn hay |

- **Tiếng:** game, Discord và micro nằm ba lớp riêng. Webcam ra một file riêng, sang phần dựng thì tự nằm đúng chỗ.
- **Giữ lại khoảnh khắc vừa qua:** app giữ sẵn 15 giây tới 3 phút gần nhất trong bộ nhớ. Bấm phím là lưu.
- **Quay xong** bấm **Dựng** là video, từng lớp tiếng và các dấu nằm sẵn trên timeline.
- Mất điện hay app tắt giữa chừng thì file vẫn mở được tới lúc đó.

## Dựng

Lần đầu nên bấm **Mở video mẫu** để xem một trailer 15 giây đã dựng sẵn.

- **Cho nó chuyển động:** chọn clip, bấm hình thoi cạnh một con số bên phải để đặt keyframe, dời đầu phát, đổi số. Bấm chuột phải vào hình thoi để chỉnh đường cong.
- **Hiệu ứng, chuyển cảnh, chữ, âm thanh:** kéo từ kệ bên trái vào timeline.
- **Kéo clip:** giữ `Ctrl` để chừa chỗ, giữ `Alt` để tạo bản sao.

| Phím | Việc |
| --- | --- |
| `Space` | Phát và dừng |
| `S` | Cắt tại đầu phát |
| `Q` `W` | Bỏ phần trước, phần sau |
| `Shift+Delete` | Xóa và khép khoảng trống |
| `M` `T` | Đánh dấu, thêm chữ |
| `Tab` | Chỉ còn hình và timeline |
| `Ctrl+E` | Xuất video |
| `F1` | Xem đủ phím tắt |

## Mã nguồn và GitHub

Giải nén `outtake-…-source.zip` vào chỗ bạn muốn giữ lâu dài, rồi:

```sh
./up.sh
```

(Windows: nhấp đúp `up.cmd`.) Lần đầu nó hỏi tên repo, tạo repo riêng tư và đẩy lên. Lần sau có sửa gì thì chạy lại đúng lệnh đó.

Khi có bản mới, bạn chỉ cần tải file `outtake-….bundle` về thư mục Tải xuống rồi chạy `./up.sh`. Nó tự tìm file, hỏi trước khi gộp, giữ lại chỗ bạn đã sửa, rồi đẩy lên.

Muốn tự build: cài app trước, chạy `tools/ffmpeg.sh`, rồi `cargo run --release`.
