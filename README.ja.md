# Lico (Lightweight Interface for CLI Orchestration)

[English](README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | **日本語** | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

エージェントワークフロー向けの超軽量ネイティブデスクトップワークベンチ (`v0.10.99`)

**Lico** は、複数のフォルダ・アカウント・リモートマシンに分散して長時間稼働する CLI コーディングエージェント（Claude Code、Codex、`agy` など）を 1 つのウィンドウで統合管理・監督できる軽量ネイティブデスクトップワークベンチです。

重い統合 IDE、Electron / 埋め込み WebView ランタイム、クラウドスケジューラは目指していません。`bash` の下で動く `tmux` のように、各プロバイダの公式 CLI バイナリを無改変のままホストし、コンテキスト・承認・状態・検索を一元管理します。

![Lico Demo](doc/assets/lico-demo.gif)

## 主な特徴

- **実行と表示の分離:** バックグラウンドセッションホスト（`lico host`）がエージェントプロセス、出力ドレイン、永続イベントログをウィンドウから独立して管理します。`lico gui` を閉じたり隠したりしても実行中のタスクは中断されません。
- **超軽量な単一 Rust バイナリ:** WebView を使わないネイティブ描画クライアントを単一バイナリ（`lico`）に統合しています。
  - アイドル時のウィンドウ RSS：約 `~26 MiB`（ホスト `~11 MiB`、目標 `< 50 MiB`）
  - バックグラウンドセッションを 10 → 100 件に増やした際の追加メモリ：`+1 MiB` 未満（予算 `<= +10 MiB`）
  - 2 回のクリーンなクローンでバイト単位で同一の再現可能リリースビルドを実現
- **マルチエージェント協調とリモート制御:**
  - ローカルディレクトリ、Git worktree、SSH リモートセッションを統合管理
  - Call Rooms、`@AgentName` 共有コンテキストメンション、クロスプロバイダでのセッション作成
  - トークン・クォータ（5 時間および 7 日間週間枠）のリアルタイム追跡、承認・権限モード制御
  - GUI（`lico gui`）、CLI（`lico`）、ループバック HTTP（`/v1`）、ループバック MCP ツールが同一のホスト契約を共有
- **判断はダッシュボードのカードで:** エージェントが人の選択を必要とするとき、質問は会話に埋もれません。背景、各選択肢の長所と短所、エージェントの推奨を記した決定カードがダッシュボード（Dashboard）に表示されます。選んだ答えは質問したエージェントにメッセージとして届き、作業が続きます。
- **ローカルモデルを、このコンピューターでも SSH 経由でも:** このコンピューター、または SSH 設定にある別のコンピューターで動く、Ollama または OpenAI 方式のモデルサーバーを Lico が探します。選ぶと会話が始まります。別のコンピューターの場合は Lico が SSH トンネルを作り、会話の記録はそのコンピューターに残ります。別のコンピューターにあり、キーを要求するサーバーにはまだ対応していません。
- **ローカルインデックスによる全会話検索:** ツールバーの虫眼鏡アイコンまたは `lico find WORDS` で Claude、Codex、`agy` の全会話（タイトル・フォルダ・発言）を即座に検索できます。バックグラウンド最低優先度で構築するローカル FM-index を採用し（64 MiB 超の履歴は 32 MiB 単位で分割保持）、リモートマシンも `--ssh-host HOST` で SSH 接続内から検索可能です（タイムアウト 8 秒）。
- **公式認証と厳格なアカウント分離:** プロバイダ公式のログインフローのみを使用し、アプリ固有のシークレットは OS キーリングのみに保存します（利用不可時は平文フォールバックせず fail closed）。デフォルトアカウントを変更しても実行中タスクは切り替わらず、上限到達・期限切れ・ログインエラー時に別アカウントや従量課金へ自動切替することもありません。

## 対応プラットフォーム

- **Linux:** 先行対応
- **Windows:** 同一のホスト・プロトコル契約上で順次対応予定

## インストールと使い方

### 前提条件

- 連携するプロバイダの公式 CLI（`claude`、`codex` など）を別途インストールしてください。
- ソースからビルドするには Rust ツールチェーン（`cargo`）が必要です。

### リリース版のダウンロード

Linux x86_64 用の実行ファイルは [Releases](https://github.com/abysslover/lico/releases) から入手できます。Rust は不要で、glibc 2.35 以降（例: Ubuntu 22.04 以降）が必要です。リリース版はソースより古い場合があります。このページに書かれたバージョンはソースのものです。

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

### ソースからのビルド

```sh
cargo build --release --locked -p lico    # target/release/lico
```

### 主なコマンド

- `lico` : デスクトップワークベンチを起動（必要に応じて `lico host` を自動起動）
- `lico gui` : 常に GUI ワークベンチを起動
- `lico help` : 全コマンド一覧を表示
- `lico status` / `lico capabilities` : ローカルホストの状態と機能を確認
- `lico find WORDS` : ローカル FM-index で全会話を検索（`--ssh-host HOST` でリモート検索対応）

### 再現可能ビルドの検証

```sh
PYTHONPATH=src python3 -m lico_measure.suite acceptance
```

## ドキュメントマップ

- 変更履歴: [CHANGELOG.md](CHANGELOG.md)
- 製品仕様書: [product_spec.md](doc/product/202610/20261023/00001_product_spec/product_spec.md)
- ロードマップ: [roadmap.md](doc/product/202610/20261025/00001_roadmap/roadmap.md)
- エンドツーエンドガイド: [manual_end_to_end.md](doc/manual_end_to_end.md)
- ホストビルドリファレンス: [src/host/README.md](src/host/README.md)
- 現在の進捗と受入ゲート: [PLAN.md](PLAN.md)
- コントリビュートガイド: [CONTRIBUTING.md](CONTRIBUTING.md)

## Lico を支援する (Support Lico)

Lico は Electron や WebView を使わずに個人で開発・保守している MIT ライセンスのオープンソースプロジェクトです。

Claude Code や Codex など複数の CLI エージェント運用に Lico が役立っている場合、ぜひスポンサーとして開発を応援してください。いただいた支援は継続的なメンテナンス、クロスプラットフォームビルド、マルチエージェント検証用の LLM API 費用に充てられます。

- **GitHub Sponsors:** <https://github.com/sponsors/abysslover>

## ライセンス

[MIT License](LICENSE)

Lico は独立したオープンソースプロジェクトです。本文中に記載されたプロバイダ名および CLI 名は連携対象の識別を目的としたものであり、各社による公式の推奨（endorsement）を意味するものではありません。
