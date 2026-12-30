# Component Specifications Index

Each workspace component keeps its own `SPEC.md` beside its manifest and receipt so `cargo xtask check` verifies both the specification file and its receipt hash in place.

| Directory | Package | Version | Specification | Summary |
|---|---|---|---|---|
| `agy` | `lico-agy` | `0.0.26` | [SPEC.md](../components/agy/SPEC.md) | `agy acp` session adapter, ACP protocol ordering, and event mapping |
| `agy-store` | `lico-agy-store` | `0.0.5` | [SPEC.md](../components/agy-store/SPEC.md) | Read-only reader for the `agy` conversation SQLite store and WAL without external SQLite |
| `archive` | `lico-archive` | `0.0.7` | [SPEC.md](../components/archive/SPEC.md) | Bounded, byte-exact background archive copy of Claude Code, Codex, and `agy` records |
| `board` | `lico-board` | `0.0.17` | [SPEC.md](../components/board/SPEC.md) | Owner-only project decision board SQLite store, cards, and append-only answers |
| `browser` | `lico-browser` | `0.0.3` | [SPEC.md](../components/browser/SPEC.md) | On-demand sandboxed browser tab adapter using the pinned, hash-checked engine |
| `browser-view` | `lico-browser-view` | `0.9.1` | [SPEC.md](../components/browser-view/SPEC.md) | Display-free browser tab model: address parsing, history, viewport, and input mapping |
| `calls` | `lico-calls` | `0.0.40` | [SPEC.md](../components/calls/SPEC.md) | Session transfers, handoffs, send/history tools, approvals, mentions, and call rooms |
| `cdp` | `lico-cdp` | `0.3.0` | [SPEC.md](../components/cdp/SPEC.md) | Synchronous local Chrome DevTools Protocol client over one WebSocket |
| `cdp-fake` | `lico-cdp-fake` | `0.3.0` | [SPEC.md](../components/cdp-fake/SPEC.md) | Scripted fake CDP endpoint over local HTTP/WebSocket for tests |
| `chats` | `lico-chats` | `0.0.29` | [SPEC.md](../components/chats/SPEC.md) | Chat indexing, external-process detection, transcript seeding/following, and record checks |
| `claude-record` | `lico-claude-record` | `0.0.3` | [SPEC.md](../components/claude-record/SPEC.md) | Safe single-file reader for Claude Code session conversation records |
| `cli` | `lico-cli` | `0.0.42` | [SPEC.md](../components/cli/SPEC.md) | `lico` command-line client, socket request builders, and `mcp-stdio` tool relay |
| `convo` | `lico-convo` | `0.1.4` | [SPEC.md](../components/convo/SPEC.md) | Owner-only JSONL conversation log for local sessions and context-window fitting |
| `core` | `lico-core` | `0.0.61` | [SPEC.md](../components/core/SPEC.md) | Host kernel: shared state, session lifecycle, log, and core operations |
| `creds` | `lico-creds` | `0.0.6` | [SPEC.md](../components/creds/SPEC.md) | Secret Service D-Bus client, credential metadata store, and `lico-cred` command |
| `driver` | `lico-driver` | `0.0.9` | [SPEC.md](../components/driver/SPEC.md) | Host driver port for non-provider session kinds and adapter operations |
| `engine` | `lico-engine` | `0.1.0` | [SPEC.md](../components/engine/SPEC.md) | Pinned browser engine version, contract metadata, and ledger record |
| `far` | `lico-far` | `0.0.2` | [SPEC.md](../components/far/SPEC.md) | Small static remote helper binary sent over SSH for remote host operations |
| `fmindex` | `lico-fmindex` | `0.0.2` | [SPEC.md](../components/fmindex/SPEC.md) | FM-index builder, file format, and lookup over a list of documents |
| `frame` | `lico-frame` | `0.2.2` | [SPEC.md](../components/frame/SPEC.md) | Bounded PNG and baseline JPEG decoder for browser tab frames |
| `gui-editor` | `lico-gui-editor` | `0.0.3` | [SPEC.md](../components/gui-editor/SPEC.md) | Pure text-editor engine for the input box (draft, cursor, selection, grapheme wrapping) |
| `gui-filelist` | `lico-gui-filelist` | `0.0.2` | [SPEC.md](../components/gui-filelist/SPEC.md) | Pure model for the folder file-list window (paths, sorting, history, selection) |
| `gui-files` | `lico-gui-files` | `0.0.3` | [SPEC.md](../components/gui-files/SPEC.md) | Pure GUI helpers for directory ops, archive vetting, and sidebar labels/palettes |
| `gui-primitives` | `lico-gui-primitives` | `0.0.53` | [SPEC.md](../components/gui-primitives/SPEC.md) | Layer-0 GUI primitives: pixel blitting, clipping, themes, scroll planning, and text cache |
| `gui-terminal` | `lico-gui-terminal` | `0.0.8` | [SPEC.md](../components/gui-terminal/SPEC.md) | GUI terminal tab grid, selection, key routing, `agy` discovery, and `TermHost` RPC |
| `gui-transcript` | `lico-gui-transcript` | `0.0.13` | [SPEC.md](../components/gui-transcript/SPEC.md) | Pure transcript model: line styling, block boundaries, timestamps, and folding |
| `host-fs` | `lico-host-fs` | `0.0.21` | [SPEC.md](../components/host-fs/SPEC.md) | Host filesystem safety, settings, directory/file preview, capture temp files, and worktrees |
| `host-guard` | `lico-host-guard` | `0.0.21` | [SPEC.md](../components/host-guard/SPEC.md) | Host guardrails, telemetry, handoff storage, socket helper, memory/rate/quota/token logic |
| `llm-fake` | `lico-llm-fake` | `0.1.1` | [SPEC.md](../components/llm-fake/SPEC.md) | Scripted fake OpenAI/Ollama loopback server for tests |
| `llm-http` | `lico-llm-http` | `0.2.1` | [SPEC.md](../components/llm-http/SPEC.md) | Loopback-only HTTP/1.1 client for local LLM servers with streaming, deadlines, and caps |
| `llm-wire` | `lico-llm-wire` | `0.1.2` | [SPEC.md](../components/llm-wire/SPEC.md) | Pure OpenAI-compatible and Ollama wire request/stream/error codecs |
| `local` | `lico-local` | `0.0.13` | [SPEC.md](../components/local/SPEC.md) | Local loopback model server session adapter with owner-only persistent records |
| `markdown` | `lico-markdown` | `0.0.1` | [SPEC.md](../components/markdown/SPEC.md) | Pure Markdown parser and cell-based layout model without pixel rendering |
| `memguard` | `lico-memguard` | `0.1.2` | [SPEC.md](../components/memguard/SPEC.md) | Pure memory-guard decisions: levels, episodes, resume queues, loop guard, and idle checks |
| `offered` | `lico-offered` | `0.0.6` | [SPEC.md](../components/offered/SPEC.md) | Normalization and validation of models and effort levels offered by live sessions |
| `os` | `lico-os` | `0.0.2` | [SPEC.md](../components/os/SPEC.md) | Zero-dependency platform boundary crate for Linux and Windows compilation |
| `pages` | `lico-pages` | `0.0.2` | [SPEC.md](../components/pages/SPEC.md) | Remembered browser pages (URL, title, timestamp, capped at 100) in an owner-only file |
| `png` | `lico-png` | `1.0.1` | [SPEC.md](../components/png/SPEC.md) | Streaming 8-bit RGB non-interlaced PNG writer with width-bounded memory |
| `procs` | `lico-procs` | `0.0.3` | [SPEC.md](../components/procs/SPEC.md) | Dedicated host spawner thread running each provider in its own process group |
| `proxy` | `lico-proxy` | `0.4.3` | [SPEC.md](../components/proxy/SPEC.md) | Loopback HTTP/CONNECT fetch guard proxy for browser engines |
| `reach` | `lico-reach` | `0.0.2` | [SPEC.md](../components/reach/SPEC.md) | Isolated helper probe to check whether network-mounted folders respond |
| `records` | `lico-records` | `0.0.3` | [SPEC.md](../components/records/SPEC.md) | Readers for external Claude Code JSONL and Codex rollout conversation records |
| `said` | `lico-said` | `0.0.3` | [SPEC.md](../components/said/SPEC.md) | Owner-only SQLite line store and live FM-index over what was said across conversations |
| `sandbox` | `lico-sandbox` | `0.2.1` | [SPEC.md](../components/sandbox/SPEC.md) | Landlock child launcher with file/TCP confinement, cleared env, and resource limits |
| `sandbox-runner` | `lico-sandbox-runner` | `0.0.2` | [SPEC.md](../components/sandbox-runner/SPEC.md) | Owner-only sandbox profile reader and allowlisted CLI subcommand runner |
| `sayings` | `lico-sayings` | `0.0.3` | [SPEC.md](../components/sayings/SPEC.md) | Extraction of user/assistant sayings and timestamps from Claude Code and Codex records |
| `screen` | `lico-screen` | `0.0.10` | [SPEC.md](../components/screen/SPEC.md) | Screen capture, X11 clipboard CLI, pasted image slots, Xvfb displays, and job dispatch |
| `screen-tools` | `lico-screen-tools` | `0.0.5` | [SPEC.md](../components/screen-tools/SPEC.md) | Host screen tools (`capture`, `clipboard_read`, `clipboard_write`, `computer`) and grants |
| `search` | `lico-search` | `0.0.4` | [SPEC.md](../components/search/SPEC.md) | Conversation word search: query terms, secret redaction, and FM-index corpora |
| `ssh` | `lico-ssh` | `0.0.16` | [SPEC.md](../components/ssh/SPEC.md) | Agentless SSH host discovery, bounded remote exec, and local/remote LLM discovery |
| `terminal` | `lico-terminal` | `0.0.6` | [SPEC.md](../components/terminal/SPEC.md) | Host PTY terminals, emulator wiring, and seven terminal operations |
| `testkit` | `lico-testkit` | `0.0.1` | [SPEC.md](../components/testkit/SPEC.md) | Test-only helper that writes stand-in executables or copies files via a child process |
| `text` | `lico-text` | `0.0.6` | [SPEC.md](../components/text/SPEC.md) | Untrusted provider text sanitization (escape, control, and hidden characters) |
| `toolloop` | `lico-toolloop` | `0.1.2` | [SPEC.md](../components/toolloop/SPEC.md) | Pure bounded tool-calling loop over model/tool ports for local sessions |
| `usage` | `lico-usage` | `0.0.2` | [SPEC.md](../components/usage/SPEC.md) | Daily per-provider token accounting from Claude Code and Codex records |
| `util` | `lico-util` | `0.0.7` | [SPEC.md](../components/util/SPEC.md) | Shared pure helpers: base64, hex, SHA-256, random hex, cadence knobs, and sizing |
| `vt` | `lico-vt` | `0.1.3` | [SPEC.md](../components/vt/SPEC.md) | Pure terminal emulator and input encoder (styled cell grid, scrollback, cursor) |
| `ws` | `lico-ws` | `0.3.0` | [SPEC.md](../components/ws/SPEC.md) | Local loopback WebSocket (RFC 6455) client and test-only server |
| `zstd` | `lico-zstd` | `0.0.1` | [SPEC.md](../components/zstd/SPEC.md) | Bounded RFC 8878 zstd frame decoder for compressed provider records |
