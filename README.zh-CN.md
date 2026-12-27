# Lico (Lightweight Interface for CLI Orchestration)

[English](README.md) | **简体中文** | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

面向智能体工作流的超轻量原生桌面工作台 (`v0.10.99`)

**Lico** 是一款轻量级原生桌面工作台，可在一个窗口内统一管理并监督跨目录、跨账号、跨主机长期运行的命令行编程智能体（如 Claude Code、Codex、`agy`）。

Lico 不追求成为臃肿的完整 IDE、内置浏览器（Electron / WebView）运行时或云端调度器。它类似 `bash` 之下的 `tmux`，直接以未修改的方式托管各提供方的官方 CLI 程序，同时集中管理上下文、审批、状态与检索。

![Lico Demo](doc/assets/lico-demo.gif)

## 核心特性

- **执行与界面分离：** 后台会话宿主（`lico host`）独立于界面窗口管理智能体进程、输出排空与持久化事件日志。关闭或隐藏 `lico gui` 不会中断正在运行的任务。
- **超轻量单文件 Rust 二进制：** 无内嵌 WebView，自带原生绘制客户端，打包为单个可执行文件（`lico`）。
  - 空闲窗口 RSS：约 `~26 MiB`（宿主 `~11 MiB`，目标 `< 50 MiB`）
  - 后台会话从 10 个扩展到 100 个时新增内存：`< +1 MiB`（预算 `<= +10 MiB`）
  - 两次干净克隆可构建出逐字节一致的可复现发布二进制文件
- **多智能体协作与远程控制：**
  - 支持本地目录、Git worktree 与 SSH 远程会话管理
  - Call Rooms、`@AgentName` 共享上下文提及、跨提供方会话创建
  - 实时追踪 Token 与配额（5 小时 / 7 天周配额），支持审批与权限模式控制
  - GUI（`lico gui`）、CLI（`lico`）、本地回环 HTTP（`/v1`）与本地回环 MCP 工具共享同一宿主契约
- **用仪表板卡片做决定：** 当智能体需要由人来选择时，它不会把问题埋在对话里，而是在仪表板（Dashboard）上放一张决定卡片，写明背景、每个选项的优点和缺点以及它的推荐。你选定后，答案会作为消息发给提问的智能体，工作随即继续。
- **本地模型，可在本机或通过 SSH 使用：** Lico 会在本机或 SSH 配置中的其他计算机上查找采用 Ollama 或 OpenAI 接口的模型服务器。选中一个即可开始对话。如果在其他计算机上，Lico 会自行建立 SSH 隧道，对话记录保存在那台计算机上。其他计算机上需要密钥的服务器暂不支持。
- **基于本地索引的全局对话搜索：** 点击工具栏放大镜图标或运行 `lico find WORDS`，即可搜索 Claude、Codex、`agy` 的全部对话（标题、目录、发言）。采用后台最低优先级构建的本地 FM-index（超过 64 MiB 的记录按 32 MiB 分片保存），并支持通过 `--ssh-host HOST` 在 SSH 连接内搜索远程主机对话（单次调用超时 8 秒）。
- **官方认证与严格账号隔离：** 仅使用提供方官方登录流程，应用自有密钥仅存于操作系统密钥环（密钥环不可用时直接 fail closed，不回退到明文）。切换默认账号不会影响正在运行的任务；遇到限额、过期或登录错误时，绝不自动切换其他账号或付费计费模式。自建智能体循环、API 客户端、Token 提取/复用、账号池与限额绕过均不在项目范围内。

## 支持平台

- **Linux：** 优先支持
- **Windows：** 计划基于同一宿主与协议契约后续支持

## 安装与运行

### 前置条件

- 需自行安装各提供方的官方 CLI（如 `claude`、`codex`）。
- 从源码构建需要 Rust 工具链（`cargo`）。

### 下载发行版

Linux x86_64 的可执行文件可在 [Releases](https://github.com/abysslover/lico/releases) 下载。不需要 Rust，需要 glibc 2.35 或更高版本（例如 Ubuntu 22.04 及以上）。发行版可能比源代码旧，本文中的版本号是源代码的版本。

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

### 从源码构建（基于干净公开克隆）

```sh
cargo build --release --locked -p lico    # target/release/lico
```

### 常用命令

- `lico` ：启动桌面工作台（按需自动启动 `lico host`；在脚本或智能体环境中输出常规命令列表）
- `lico gui` ：始终启动图形界面工作台
- `lico help` ：查看全部命令
- `lico status` / `lico capabilities` ：在 CLI 中查看本地宿主状态与能力
- `lico find WORDS` ：基于本地 FM-index 搜索全部对话（可配合 `--ssh-host HOST` 搜索远程主机）

### 可复现构建验证

```sh
PYTHONPATH=src python3 -m lico_measure.suite acceptance
```

## 项目文档导航

- 更新日志：[CHANGELOG.md](CHANGELOG.md)
- 产品规格说明：[product_spec.md](doc/product/202610/20261023/00001_product_spec/product_spec.md)
- 路线图：[roadmap.md](doc/product/202610/20261025/00001_roadmap/roadmap.md)
- 端到端指南：[manual_end_to_end.md](doc/manual_end_to_end.md)
- 宿主构建参考：[src/host/README.md](src/host/README.md)
- 当前状态与验收门禁：[PLAN.md](PLAN.md)
- 贡献指南：[CONTRIBUTING.md](CONTRIBUTING.md)

## 支持 Lico

Lico 是一个独立维护、采用 MIT 许可证、不含 Electron 或 WebView 的开源项目。

如果 Lico 帮助你更高效地管理 Claude Code、Codex 或多智能体 CLI 工作流，欢迎考虑赞助开发。赞助资金将直接用于持续维护、跨平台构建以及多智能体测试所需的 LLM API 费用。

- **GitHub Sponsors:** <https://github.com/sponsors/abysslover>

## 许可证

[MIT License](LICENSE)

Lico 为独立开源项目。文档中提及的提供方及 CLI 名称仅用于标识集成对象，不代表对应官方的背书或认可。
