# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | **Tiếng Việt** | [한국어](README.ko.md)

**Claude Code, Codex và agy trong một cửa sổ nhỏ.** Đóng cửa sổ, chúng vẫn làm việc tiếp.

![Lico](../assets/lico-demo.gif)

## Bắt đầu

Tải chương trình cho Linux từ [Releases](https://github.com/abysslover/lico/releases), rồi:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Nhấn **+**, chọn một agent, rồi gõ.

## Để agent này hỏi agent kia

Gõ `@` và tên của nó. Tab **Call** cho thấy chúng đã nói gì.

![Để agent này hỏi agent kia](../assets/call.gif)

## Quyết định bằng cách chọn

Agent nào cần bạn quyết định sẽ đặt một thẻ lên Dashboard.

![Quyết định bằng cách chọn](../assets/card.png)

## Tìm mọi cuộc trò chuyện cũ

Bấm vào kính lúp và gõ một từ.

![Tìm mọi cuộc trò chuyện cũ](../assets/search.gif)

## Xem bạn đã dùng bao nhiêu

![Xem bạn đã dùng bao nhiêu](../assets/usage.png)

## Dùng mô hình cục bộ

Lico tìm các máy chủ kiểu Ollama và OpenAI, trên máy này hoặc qua SSH. Chọn một máy chủ và trò chuyện.

## Dùng từ script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## Xem thêm

| Tôi muốn | Đọc |
|---|---|
| biết mọi màn hình | [Hướng dẫn](../manual_end_to_end.md) |
| biết Lico làm gì và không bao giờ làm gì với tài khoản của tôi | [Giới thiệu Lico](../about.md) |
| tự biên dịch | [Giới thiệu Lico](../about.md#build) |
| xem có gì thay đổi | [Nhật ký thay đổi](../../CHANGELOG.md) |
| giúp đỡ | [Đóng góp](../../CONTRIBUTING.md) / [Tài trợ](https://github.com/sponsors/abysslover) |

Lico chạy nguyên bản chương trình của từng nhà cung cấp, giống như `tmux` chạy `bash`. Lico không bao giờ lách giới hạn hay điều khoản của nhà cung cấp.

[MIT](../../LICENSE). Dự án độc lập; tên các nhà cung cấp không có nghĩa là họ chứng thực.
