# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | **Tiếng Việt** | [한국어](README.ko.md)

**Claude Code, Codex và agy trong một cửa sổ nhỏ Pure Rust.** Đóng cửa sổ, chúng vẫn tiếp tục làm việc — trên Linux và Windows 11.

![Lico](../assets/lico-demo.gif)

## Bắt đầu

Tải bản dựng Linux từ [Releases](https://github.com/abysslover/lico/releases) (hoặc tự biên dịch trên Linux và Windows 11 — xem [Giới thiệu Lico](../about.md#build)), rồi chạy:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Nhấn **+**, chọn agent, rồi gõ. Thiếu CLI của nhà cung cấp? Lico cài theo yêu cầu trong thư mục cá nhân, và bạn đổi giao diện Anh / Hàn chỉ với một cú nhấp.

## Để agent này hỏi và phối hợp với agent kia

Gõ `@` và tên của nó. Tab **Relay** riêng hiển thị cuộc trao đổi, còn điều khiển **Broadcast** / **Fleet** có xác nhận giúp tạm dừng, làm mới hoặc tiếp tục nhiều phiên cùng lúc.

![Để agent này hỏi và phối hợp với agent kia](../assets/call.gif)

## Quyết định trên Dashboard — hoặc bật chế độ Tự động

Agent cần bạn chọn sẽ đặt thẻ lên **Dashboard** kèm ưu, nhược điểm và đề xuất. Bật chế độ **Automatic** khi bạn vắng mặt: Lico chọn phương án đề xuất, theo dõi biểu đồ thủ công / tự động và cho phép xem lại hoặc đổi quyết định sau.

![Quyết định trên Dashboard — hoặc bật chế độ Tự động](../assets/card.gif)

## Tìm ngay mọi cuộc trò chuyện cũ

Mở tab **Search** và gõ từ khóa. Chỉ mục cục bộ trực tiếp tìm trong hội thoại chính, phiên chuyển tiếp giữa agent và sub-agent — kể cả khi nhật ký gốc đã hết hạn.

![Tìm ngay mọi cuộc trò chuyện cũ](../assets/search.gif)

## Xem bạn đã dùng bao nhiêu

Theo dõi lượng token theo ngày, tuần, tháng của Claude, Codex và agy trên một màn hình cục bộ.

![Xem bạn đã dùng bao nhiêu](../assets/usage.png)

## Xây dựng cho tác vụ dài hạn

- **Ngữ cảnh mới liền mạch**: hội thoại dài chuyển sang ngữ cảnh mới không cần nén và không mất tác vụ nền, swarm hay tin nhắn đang chờ.
- **Nhập giọng nói theo yêu cầu (Voice)**: bật biểu tượng điện thoại để truyền trực tiếp STT cục bộ vào khung nhập (nhãn `[voice]` + lệnh rảnh tay `send`/`clear`/`undo`, 0 RSS khi tắt).
- **Danh mục cục bộ tích hợp**: tìm dự án đã đăng ký và thư mục gốc bằng `lico catalog list` / `find` không cần cấu hình (hoặc gắn `~/.config/lico/catalog.json`).
- **Ảnh nguyên bản**: dán hoặc kéo PNG, JPEG, WebP, GIF với token nội tuyến và ảnh thu nhỏ khi rê chuột.
- **Mô hình cục bộ**: tự tìm máy chủ tương thích Ollama và OpenAI trên máy này hoặc qua SSH.
- **Chỉ dùng OS keyring**: chia sẻ các mục keyring đã chọn (như `gh`, tự động làm mới phía host) theo từng tài khoản, không lưu token dạng văn bản thuần.

## Dùng từ script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## Xem thêm

| Tôi muốn | Đọc |
|---|---|
| biết mọi màn hình | [Hướng dẫn](../manual_end_to_end.md) |
| biết Lico làm gì và không bao giờ làm gì với tài khoản của tôi | [Giới thiệu Lico](../about.md) |
| tự biên dịch (Linux / Windows 11) | [Giới thiệu Lico](../about.md#build) |
| xem có gì thay đổi | [Nhật ký thay đổi](../../CHANGELOG.md) |
| giúp đỡ | [Đóng góp](../../CONTRIBUTING.md) / [Tài trợ](https://github.com/sponsors/abysslover) |

Lico chạy nguyên bản chương trình của từng nhà cung cấp, giống như `tmux` chạy `bash`. Lico không bao giờ lách giới hạn hay điều khoản của nhà cung cấp.

[MIT](../../LICENSE). Dự án độc lập; tên các nhà cung cấp không có nghĩa là họ chứng thực.
