# Lico

[English](../../README.md) | **简体中文** | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**在一个小窗口里使用 Claude Code、Codex 和 agy。** 关掉窗口，它们继续工作。

![Lico](../assets/lico-demo.gif)

## 开始

从 [Releases](https://github.com/abysslover/lico/releases) 下载 Linux 程序，然后：

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

点 **+**，选一个代理，输入文字。

## 让一个代理询问另一个

输入 `@` 和它的名字。**Call** 标签页会显示它们的对话。

![让一个代理询问另一个](../assets/call.gif)

## 选一个选项来做决定

需要您决定的代理会在仪表板上放一张卡片。

![选一个选项来做决定](../assets/card.png)

## 查找以前的对话

点放大镜，输入一个词。

![查找以前的对话](../assets/search.gif)

## 查看用量

![查看用量](../assets/usage.png)

## 使用本地模型

Lico 会在本机或通过 SSH 找到 Ollama 和 OpenAI 风格的服务器。选一个就能对话。

## 在脚本中使用

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## 更多

| 我想 | 阅读 |
|---|---|
| 了解每个界面 | [使用指南](../manual_end_to_end.md) |
| 了解 Lico 会用我的账号做什么、不做什么 | [关于 Lico](../about.md) |
| 自己构建 | [关于 Lico](../about.md#build) |
| 查看变更 | [变更记录](../../CHANGELOG.md) |
| 帮忙 | [贡献指南](../../CONTRIBUTING.md) / [赞助](https://github.com/sponsors/abysslover) |

Lico 像 `tmux` 启动 `bash` 一样，原样启动各家自己的程序。它不绕过任何限额或服务条款。

[MIT](../../LICENSE). 独立项目；提及各家名称不代表其认可。
