# Hướng dẫn Outtake

Tên Outtake chỉ là tên tạm, đổi lúc nào cũng được.

**Chỉnh sửa bằng AI:** Mở **Kết nối AI** trên thanh trên cùng hoặc Cài đặt → AI / MCP, chọn ứng dụng AI cục bộ và thư mục dự án, kiểm tra máy chủ rồi xem trước cấu hình. Xem [MCP.md](MCP.md).

## Cài

**Linux:** giải nén `outtake-…-linux-x86_64.tar.xz`, mở terminal trong thư mục đó, chạy `./install.sh`. App hiện trong menu ứng dụng. Cập nhật thì làm y vậy với bản mới. Gỡ: `./install.sh --remove`.

**Windows:** chạy `outtake-…-windows-x64-setup.exe`. App chưa ký số nên Windows có thể báo màn hình xanh SmartScreen: bấm **More info** rồi **Run anyway**.

Đổi sang tiếng Việt: bánh răng ở góc trên bên phải, mục **Language**. Cửa sổ quay dùng cùng ngôn ngữ ở lần mở sau.

## Quay

Bấm **Quay** trong app, hoặc bấm chuột phải vào biểu tượng Outtake rồi chọn **Quay**. Cửa sổ quay chạy riêng, phần dựng không cần mở.

1. **Chọn màn hình.** Trên Zorin, máy sẽ hiện hộp hỏi chia sẻ màn hình nào. Chọn xong, tích **Remember this selection** rồi bấm **Share** để lần sau khỏi hỏi lại.
2. **Bật phím tắt trong game.** Bấm `…` ở góc trên của cửa sổ quay, bật **Ghi vào phím tắt của máy**. App thêm bốn phím vào Cài đặt của GNOME, bạn đổi được trong đó. Nếu đã bật từ bản 0.1.0 thì tắt rồi bật lại để có thêm phím chụp màn hình.

| Phím trên Linux | Phím trên Windows | Việc |
| --- | --- | --- |
| `Super+F9` | `Ctrl+Shift+F9` | Quay và dừng |
| `Super+F10` | `Ctrl+Shift+F10` | Lưu khoảnh khắc vừa qua |
| `Super+F8` | `Ctrl+Shift+F8` | Đánh dấu đoạn hay |
| `Super+F7` | `Ctrl+Shift+F7` | Chụp màn hình |

- **Tiếng:** game, Discord và micro nằm ba lớp riêng. Webcam ra một file riêng, sang phần dựng thì tự nằm đúng chỗ.
- **Giữ lại khoảnh khắc vừa qua:** app giữ sẵn 15 giây tới 3 phút gần nhất trong bộ nhớ. Bấm phím là lưu.
- **Quay xong** bấm **Dựng** là video, từng lớp tiếng và các dấu nằm sẵn trên timeline.
- Mất điện, đầy ổ đĩa hay app tắt giữa chừng thì file vẫn mở được tới lúc đó.

## Chụp màn hình rồi vẽ

Bấm phím chụp, hoặc nút máy ảnh trong cửa sổ quay. Lần đầu Zorin hỏi **Allow Applications to Take Screenshots?**, bấm **Allow**.

Màn hình đứng lại. Kéo một khung quanh chỗ cần chụp, rồi vẽ thẳng lên đó: bút, mũi tên, khung, bút dạ, chữ, số thứ tự, làm mờ chỗ cần giấu. `Enter` để chép ảnh, `Ctrl+S` để lưu, `Esc` để bỏ. Ảnh nằm trong thư mục Ảnh/Outtake. Có nút đưa thẳng vào video đang dựng.

## Dựng

Lần đầu nên bấm **Mở video mẫu** để xem một trailer 15 giây đã dựng sẵn. Muốn làm nhanh thì chọn một mẫu ở dòng **Bắt đầu từ mẫu có sẵn** (trailer Steam, short devlog, trước và sau, ảnh động trang Steam), rồi kéo clip của bạn vào từng chỗ trống.

- **Cho nó chuyển động:** chọn clip, bấm hình thoi cạnh một con số bên phải để đặt keyframe, dời đầu phát, đổi số. Bấm chuột phải vào hình thoi để chỉnh đường cong.
- **Hiệu ứng, chuyển cảnh, chữ, âm thanh:** kéo từ kệ bên trái vào timeline. Chỉnh được bộ hiệu ứng ưng ý thì bấm **Lưu các hiệu ứng này thành mẫu**, lần sau nó nằm ở mục **Của mình**.
- **Mặt nạ:** mục **Mặt nạ** bên phải. Kéo ngay trên hình, hoặc bấm **Vẽ** để khoanh tay.
- **Bám theo vật:** nút hình bia ngắm cạnh vị trí, mặt nạ hoặc điểm của hiệu ứng, rồi bấm vào vật trên hình. Chữ hay mặt nạ sẽ đi theo nó.
- **Kéo clip:** giữ `Ctrl` để chừa chỗ, giữ `Alt` để tạo bản sao.

### Kệ Công cụ

| Công cụ | Việc |
| --- | --- |
| Phụ đề | Nghe tiếng Việt hoặc tiếng Anh rồi viết phụ đề từng chữ, chạy ngay trên máy bạn. Lần đầu tải một file: **Nhanh** 181 MB, **Kỹ** 547 MB |
| Cắt khoảng lặng | Bỏ những đoạn không ai nói |
| Ngang thành dọc | Làm short 9:16, khung hình bám theo chỗ đang diễn ra |
| Phóng vào chỗ bấm chuột | Tự phóng to những chỗ bạn bấm lúc quay |
| Giọng nói rõ | Lọc ồn, nhạc tự nhỏ lại khi có người nói |
| Đánh dấu theo nhịp | Tìm nhịp nhạc để cắt cho khớp |
| Khoảnh khắc mạnh | Phóng gần, rung, tách màu và một tiếng va tại đầu phát |
| Trước và sau | Hai clip trong một khung, có vạch chạy ngang |
| Tua nhanh | Đoạn quay Blender dài thành nửa phút |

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

Video lớn hơn 1080p sẽ được app làm sẵn một bản nhẹ để xem cho mượt. Lúc xuất vẫn dùng file gốc.

## Khi có lỗi

App báo ngay trên màn hình, kèm nút chép chi tiết. Lỗi làm app tắt thì lần mở sau app nhắc lại, và phần chưa lưu nằm ở màn hình đầu để bạn mở tiếp. Lúc nào cũng chép được ở **Cài đặt**, mục **Khi có lỗi**. Nhật ký chỉ nằm trên máy bạn.

## Mã nguồn và GitHub

Giải nén `outtake-…-source.zip` vào chỗ bạn muốn giữ lâu dài, rồi:

```sh
./up.sh
```

(Windows: nhấp đúp `up.cmd`.) Lần đầu nó hỏi tên repo, tạo repo riêng tư và đẩy lên. Lần sau có sửa gì thì chạy lại đúng lệnh đó.

Khi có bản mới, bạn chỉ cần tải file `outtake-….bundle` về thư mục Tải xuống rồi chạy `./up.sh`. Nó tự tìm file, hỏi trước khi gộp, giữ lại chỗ bạn đã sửa, rồi đẩy lên.

Muốn tự build: cài app trước, chạy `tools/ffmpeg.sh`, rồi `cargo run --release`.

## Điều khiển bằng AI agent (MCP)

Cài Outtake như thường lệ. MCP chạy theo phiên của AI agent qua stdio, không phải dịch vụ chạy nền; FFmpeg/GPU chỉ được khởi động khi cần đọc hoặc xuất media. Xem [MCP.md](MCP.md) để cấu hình, chỉnh timeline, xem preview thật và lưu dự án mới mà không ghi đè file gốc.
