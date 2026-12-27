# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | **日本語** | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code、Codex、agy を小さなウィンドウひとつで。** 閉じても、作業は続きます。

![Lico](../assets/lico-demo.gif)

## はじめる

[Releases](https://github.com/abysslover/lico/releases) から Linux 用プログラムを入手して:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

**+** を押し、エージェントを選び、入力します。

## エージェント同士で質問させる

`@` と名前を入力します。やり取りは **Call** タブで見られます。

![エージェント同士で質問させる](../assets/call.gif)

## 選択肢を選んで決める

判断が必要なエージェントは、ダッシュボードにカードを出します。

![選択肢を選んで決める](../assets/card.png)

## 昔の会話を探す

虫眼鏡を押して、単語を入力します。

![昔の会話を探す](../assets/search.gif)

## 使用量を見る

![使用量を見る](../assets/usage.png)

## ローカルモデルを使う

このパソコンや SSH 先にある Ollama 形式、OpenAI 形式のサーバーを見つけます。選べば会話を始められます。

## スクリプトから使う

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## もっと知る

| したいこと | 読むもの |
|---|---|
| すべての画面を知る | [ガイド](../manual_end_to_end.md) |
| アカウントに対して Lico がすること、しないこと | [Lico について](../about.md) |
| 自分でビルドする | [Lico について](../about.md#build) |
| 変更点を見る | [変更履歴](../../CHANGELOG.md) |
| 手伝う | [貢献ガイド](../../CONTRIBUTING.md) / [スポンサー](https://github.com/sponsors/abysslover) |

Lico は `tmux` が `bash` を起動するように、各社のプログラムをそのまま起動します。利用制限や規約を回避しません。

[MIT](../../LICENSE). 独立したプロジェクトです。各社の名前は推奨や提携を意味しません。
