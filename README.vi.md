# Lico (Lightweight Interface for CLI Orchestration)

[English](README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | **Tiếng Việt** | [한국어](README.ko.md)

Bàn làm việc desktop native siêu nhẹ để điều phối các quy trình agent CLI (`v0.10.99`)

**Lico** là một ứng dụng desktop native gọn nhẹ giúp bạn quản lý và giám sát trong một cửa sổ duy nhất các agent lập trình dòng lệnh chạy dài hạn (như Claude Code, Codex, `agy`) trải rộng trên nhiều thư mục, tài khoản và máy từ xa.

Lico không hướng tới việc trở thành một IDE cồng kềnh, một runtime trình duyệt nhúng (Electron / WebView) hay bộ lập lịch đám mây. Tương tự `tmux` bên dưới `bash`, Lico chạy nguyên bản các CLI chính thức của từng nhà cung cấp mà không chỉnh sửa, đồng thời thống nhất ngữ cảnh, phê duyệt, trạng thái và tìm kiếm.

![Lico Demo](doc/assets/lico-demo.gif)

## Tính năng nổi bật

- **Tách biệt thực thi và hiển thị:** Host phiên chạy nền (`lico host`) quản lý tiến trình agent, luồng đầu ra và nhật ký sự kiện bền vững độc lập với cửa sổ giao diện. Đóng hoặc ẩn `lico gui` không bao giờ làm gián đoạn tác vụ đang chạy.
- **Một tệp nhị phân Rust duy nhất siêu nhẹ:** Giao diện native vẽ trực tiếp không dùng WebView nhúng, gói gọn trong một binary (`lico`).
  - RSS cửa sổ khi nhàn rỗi: khoảng `~26 MiB` (host `~11 MiB`, mục tiêu `< 50 MiB`)
  - Bộ nhớ tăng thêm khi mở rộng từ 10 lên 100 phiên nền: `< +1 MiB` (ngân sách `<= +10 MiB`)
  - Bản dựng phát hành tái lập giống hệt từng byte (reproducible build) giữa hai bản clone sạch
- **Cộng tác đa agent & điều khiển từ xa:**
  - Quản lý thư mục cục bộ, Git worktree và phiên SSH từ xa
  - Call Rooms, nhắc ngữ cảnh dùng chung `@AgentName`, tạo phiên xuyên nhà cung cấp
  - Theo dõi token & hạn mức theo thời gian thực (5 giờ và 7 ngày hằng tuần), kiểm soát phê duyệt và chế độ quyền
  - GUI (`lico gui`), CLI (`lico`), HTTP loopback (`/v1`) và công cụ MCP loopback dùng chung một hợp đồng host
- **Quyết định bằng thẻ trên Dashboard:** Khi agent cần bạn lựa chọn, câu hỏi không bị chìm trong hội thoại: agent đặt một thẻ quyết định lên Dashboard, gồm bối cảnh, ưu và nhược điểm của từng phương án cùng khuyến nghị của nó. Câu trả lời của bạn được gửi dưới dạng tin nhắn tới agent đã hỏi và công việc tiếp tục.
- **Mô hình cục bộ, trên máy này hoặc qua SSH:** Lico tìm các máy chủ mô hình dùng giao diện Ollama hoặc OpenAI trên máy này hoặc trên máy khác trong cấu hình SSH của bạn. Chọn một máy chủ là hội thoại bắt đầu. Với máy khác, Lico tự tạo đường hầm SSH và bản ghi hội thoại được giữ trên máy đó. Máy chủ ở máy khác yêu cầu khóa hiện chưa được hỗ trợ.
- **Tìm kiếm toàn bộ hội thoại bằng chỉ mục cục bộ:** Nhấn biểu tượng kính lúp hoặc chạy `lico find WORDS` để tìm kiếm mọi hội thoại của Claude, Codex, `agy` (tiêu đề, thư mục, nội dung) nhờ FM-index cục bộ xây dựng ở mức ưu tiên thấp nhất trong nền (lịch sử vượt 64 MiB được chia mảnh 32 MiB), hỗ trợ tìm trên máy từ xa qua `--ssh-host HOST` ngay trong kết nối SSH (giới hạn 8 giây).
- **Xác thực chính thức & cô lập tài khoản nghiêm ngặt:** Chỉ sử dụng luồng đăng nhập chính thức của nhà cung cấp và lưu bí mật ứng dụng duy nhất trong keyring hệ điều hành (fail closed, không lưu văn bản thuần). Đổi tài khoản mặc định không ảnh hưởng tác vụ đang chạy và không bao giờ tự động chuyển sang tài khoản khác hay chế độ trả phí khi hết hạn mức hoặc gặp lỗi.

## Nền tảng hỗ trợ

- **Linux:** Hỗ trợ ưu tiên trước
- **Windows:** Dự kiến hỗ trợ tiếp theo trên cùng hợp đồng host và giao thức

## Cài đặt & Sử dụng

### Yêu cầu trước

- Cần cài đặt riêng các CLI chính thức của nhà cung cấp (`claude`, `codex`, v.v.).
- Cần bộ công cụ Rust (`cargo`) để biên dịch từ mã nguồn.

### Tải bản phát hành

Tệp chạy cho Linux x86_64 có tại [Releases](https://github.com/abysslover/lico/releases). Không cần Rust; cần glibc 2.35 trở lên (ví dụ Ubuntu 22.04 trở lên). Bản phát hành có thể cũ hơn mã nguồn: phiên bản ghi trên trang này là phiên bản của mã nguồn.

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

### Biên dịch từ mã nguồn

```sh
cargo build --release --locked -p lico    # target/release/lico
```

### Các lệnh chính

- `lico` : Mở bàn làm việc desktop (tự khởi chạy `lico host` nếu cần)
- `lico gui` : Luôn khởi chạy giao diện đồ họa
- `lico help` : Xem danh sách đầy đủ các lệnh
- `lico status` / `lico capabilities` : Kiểm tra trạng thái và khả năng của host cục bộ
- `lico find WORDS` : Tìm kiếm toàn bộ hội thoại cục bộ (thêm `--ssh-host HOST` để tìm từ xa)

### Kiểm tra bản dựng tái lập (Reproducible Build)

```sh
PYTHONPATH=src python3 -m lico_measure.suite acceptance
```

## Bản đồ tài liệu dự án

- Nhật ký thay đổi: [CHANGELOG.md](CHANGELOG.md)
- Đặc tả sản phẩm: [product_spec.md](doc/product/202610/20261023/00001_product_spec/product_spec.md)
- Lộ trình: [roadmap.md](doc/product/202610/20261025/00001_roadmap/roadmap.md)
- Hướng dẫn toàn trình: [manual_end_to_end.md](doc/manual_end_to_end.md)
- Tham chiếu biên dịch host: [src/host/README.md](src/host/README.md)
- Trạng thái hiện tại: [PLAN.md](PLAN.md)
- Hướng dẫn đóng góp: [CONTRIBUTING.md](CONTRIBUTING.md)

## Ủng hộ Lico (Support Lico)

Lico là dự án mã nguồn mở độc lập theo giấy phép MIT, được xây dựng không dùng Electron hay WebView.

Nếu Lico giúp bạn tiết kiệm thời gian quản lý Claude Code, Codex hoặc quy trình CLI đa agent, hãy cân nhắc tài trợ cho quá trình phát triển. Mọi đóng góp đều phục vụ trực tiếp cho việc bảo trì, bản dựng đa nền tảng và chi phí LLM API dùng để kiểm thử đa agent.

- **GitHub Sponsors:** <https://github.com/sponsors/abysslover>

## Giấy phép

[MIT License](LICENSE)

Lico là dự án mã nguồn mở độc lập. Tên các nhà cung cấp và CLI được nhắc đến chỉ nhằm xác định tích hợp hỗ trợ và không hàm ý sự chứng thực chính thức.
