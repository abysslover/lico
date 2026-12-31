# Lico

[English](../../README.md) | **简体中文** | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**在一个 Pure Rust 小窗口里使用 Claude Code、Codex 和 agy。** 关掉窗口，它们继续工作 — 支持 Linux 与 Windows 11。

![Lico](../assets/lico-demo.gif)

## 开始

从 [Releases](https://github.com/abysslover/lico/releases) 下载 Linux 程序，或在 Linux / Windows 11 上从源码构建（见 [关于 Lico](../about.md#build)），然后运行：

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

点 **+**，选一个代理，输入文字。缺少提供方 CLI 时可在用户目录内按需安装，并支持一键切换英文 / 韩文界面。

## 让一个代理询问并协作另一个

输入 `@` 和名字即可。专用 **Relay** 标签页展示它们的对话，经您批准的 **Broadcast** / **Fleet** 控制可批量暂停、续期或继续多个会话。

![让一个代理询问并协作另一个](../assets/call.gif)

## 在仪表板上做决定 — 离开时可开启自动模式

需要您决定的代理会在 **仪表板** 放一张带优缺点与建议的卡片。离开时开启 **Automatic** 模式，Lico 会按建议继续执行，以图表统计手动与自动趋势，并允许随时复核或修改决定。

![在仪表板上做决定 — 离开时可开启自动模式](../assets/card.gif)

## 即时查找任何历史对话

打开专用 **Search** 标签页并输入关键词。本地实时索引可在主对话、代理协作和子代理记录中瞬时检索，即使原始日志已过期也能找到。

![即时查找任何历史对话](../assets/search.gif)

## 查看用量

在一个本地页面中按日、周、月统计 Claude、Codex 和 agy 的令牌与缓存消耗。

![查看用量](../assets/usage.png)

## 为长任务而设计

- **无缝切换新上下文**：长对话无需压缩即可滚入全新上下文，后台任务、集群与排队消息不丢失。
- **按需语音听写(Voice)**：点击工具栏电话图标即可将本地 STT 实时流式输入编辑器（`[voice]` 记录分类 + 免提 `send`/`clear`/`undo` 指令，关闭时零常驻内存）。
- **内置本地目录**：零配置通过 `lico catalog list` / `find` 瞬间检索已注册项目与扫描目录（也可通过 `~/.config/lico/catalog.json` 接入外部目录）。
- **原图直传**：粘贴或拖入 PNG、JPEG、WebP、GIF，支持内联标记与悬停缩略图。
- **本地模型**：自动发现本机或 SSH 远端的 Ollama 与 OpenAI 兼容服务器。
- **仅限系统钥匙串**：零明文令牌存储，按账号精细共享指定钥匙串条目（如 `gh`，支持宿主机自动刷新）。

## 在脚本中使用

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## 更多

| 我想 | 阅读 |
|---|---|
| 了解每个界面 | [使用指南](../manual_end_to_end.md) |
| 了解 Lico 会用我的账号做什么、不做什么 | [关于 Lico](../about.md) |
| 自己构建 (Linux / Windows 11) | [关于 Lico](../about.md#build) |
| 查看变更 | [变更记录](../../CHANGELOG.md) |
| 帮忙 | [贡献指南](../../CONTRIBUTING.md) / [赞助](https://github.com/sponsors/abysslover) |

Lico 像 `tmux` 启动 `bash` 一样，原样启动各家自己的程序。它不绕过任何限额或服务条款。

[MIT](../../LICENSE). 独立项目；提及各家名称不代表其认可。
