# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | **日本語** | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code、Codex、agy を Pure Rust の小さなウィンドウひとつで。** 閉じても作業は続きます — Linux と Windows 11 に対応。

![Lico](../assets/lico-demo.gif)

## はじめる

[Releases](https://github.com/abysslover/lico/releases) から Linux 用バイナリを入手するか、Linux / Windows 11 でソースからビルド([Lico について](../about.md#build))して実行します:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

**+** を押し、エージェントを選び、入力します。プロバイダー CLI がなくてもホームフォルダにオンデマンドで導入でき、英語 / 韓国語 UI もワンクリックで切り替えられます。

## エージェント同士で質問し連携させる

`@` と名前を入力します。専用の **Relay** タブでやり取りを確認でき、ユーザー承認制の **Broadcast** / **Fleet** 操作で複数セッションを一括停止、更新、再開できます。

![エージェント同士で質問し連携させる](../assets/call.gif)

## ダッシュボードで判断する — 離席中は自動モードで継続

判断が必要なエージェントは長所、短所、推奨案を添えたカードを **ダッシュボード** に出します。離席時に **Automatic** モードを有効にすると推奨案で進行し、手動 / 自動の推移をグラフで追跡でき、後から判断を変更できます。

![ダッシュボードで判断する — 離席中は自動モードで継続](../assets/card.gif)

## 昔の会話を瞬時に探す

専用の **Search** タブで単語を入力します。ローカルのライブインデックスが通常会話、エージェント間リレー、サブエージェントまで即座に検索し、プロバイダーのログ期限切れ後も残ります。

![昔の会話を瞬時に探す](../assets/search.gif)

## 使用量を見る

Claude、Codex、agy の日次 / 週次 / 月次トークンとキャッシュ利用量をひとつのローカル画面で確認できます。

![使用量を見る](../assets/usage.png)

## 長時間作業のための機能

- **途切れない新しいコンテキスト**: 長い会話も圧縮せず新しいコンテキストへ引き継ぎ、バックグラウンド処理、スウォーム、待機中メッセージを失いません。
- **オンデマンド音声入力(Voice)**: ツールバーの電話アイコンでローカル STT を入力欄へ直接ストリーミングします(`[voice]` 記録クラス + ハンズフリー `send`/`clear`/`undo`、待機時 RSS 0)。
- **内蔵ローカルカタログ**: 設定不要で `lico catalog list` / `find` により登録プロジェクトやスキャン対象を即座に検索できます(`~/.config/lico/catalog.json` 連携対応)。
- **原本のままの画像添付**: PNG、JPEG、WebP、GIF の貼り付け / ドラッグに対応し、インライントークンとホバーサムネイルで扱えます。
- **ローカルモデル**: この端末や SSH 先の Ollama / OpenAI 互換サーバーを自動検出して会話できます。
- **OS キーリング専用**: 平文トークンを一切保存せず、アカウントごとに選んだキーリング項目(`gh` のホスト側自動更新を含む)のみを安全に共有します。

## スクリプトから使う

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## もっと知る

| したいこと | 読むもの |
|---|---|
| すべての画面を知る | [ガイド](../manual_end_to_end.md) |
| アカウントに対して Lico がすること、しないこと | [Lico について](../about.md) |
| 自分でビルドする (Linux / Windows 11) | [Lico について](../about.md#build) |
| 変更点を見る | [変更履歴](../../CHANGELOG.md) |
| 手伝う | [貢献ガイド](../../CONTRIBUTING.md) / [スポンサー](https://github.com/sponsors/abysslover) |

Lico は `tmux` が `bash` を起動するように、各社のプログラムをそのまま起動します。利用制限や規約を回避しません。

[MIT](../../LICENSE). 独立したプロジェクトです。各社の名前は推奨や提携を意味しません。
