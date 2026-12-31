# About Lico

Version 1.0.0

What Lico is made for, what it never does, and how to build it. The short introduction with pictures is the
[README](../README.md).

## Purpose

Command-line agents already edit code, run tools, and carry out multi-step tasks,
but supervising several long-running sessions across folders, accounts, and
machines in raw terminals scatters context, approvals, and state. Lico provides a
fast supervisory workbench around installed provider CLIs without turning into a
full IDE, an embedded browser runtime, or an autonomous cloud scheduler.

## Design philosophy

- **A host for the providers' own programs, in the family of `bash` under `tmux`:
  not a replacement for any provider's harness, and not a way around any
  provider's terms.** Lico starts the installed, unmodified programs of each
  provider (`claude`, `codex`, `agy`) the way a terminal multiplexer starts a
  shell: it keeps them running, shows what they print, and passes on what the
  person types or approves (including a message the person has allowed one of
  their sessions to send to another). It does not re-implement, wrap, patch or
  stand in for any provider's agent loop, tools, prompts, models or API client;
  it makes no request of its own to a provider's hosted models; it does not
  read, copy, share or reuse a provider's sign-in tokens (signing in is the
  provider's own official flow, run in the program's own account home); of a
  program of the person that Lico did not start it reads only what keeps one
  conversation from two writers (its folder, its command line, Claude Code's own
  record of the process, and of its environment the two names that say which
  home it uses, `CLAUDE_CONFIG_DIR` and `HOME`, kept in memory and written
  nowhere), and it sends such a program nothing; and it
  never works around a rate limit, a quota, a billing mode or a usage policy (a
  limit stops the work and says so). It is made for one person's supervised use
  of that person's own accounts, and each person stays bound by the terms of
  each provider they use. Lico is not made to violate, evade or weaken those
  terms, and a change that would cross this line is out of scope: an API client
  of Lico's own for a provider's hosted models, extraction or reuse of tokens,
  pooling or sharing of accounts, evasion of limits.
- **Separate execution from presentation.** A background session host owns agent
  processes, output draining, and durable event logs independently of the window.
  Closing or hiding `lico gui` never stops running work; hidden tabs release UI
  resources and reattach from a host snapshot plus subsequent events.
- **A decision is a card, not a line lost in a conversation.** An agent that
  needs the person's choice puts a decision card on the Dashboard: the
  background, each option with what speaks for it and against it, and the
  agent's own recommendation. The person picks one; the answer reaches the agent
  that asked as a message, and its work goes on.
- **Local models, on this computer or over SSH.** Lico finds model servers that
  speak the Ollama or the OpenAI interface, on this computer or on another one of
  the person's SSH configuration. Pick one and a conversation begins. For another
  computer Lico makes the SSH tunnel itself, and the record of the conversation
  is kept on that computer. A server on another computer that asks for a key is
  not supported yet.
- **Pure Rust, measured lightweight single executable.** Lico is written in **Pure Rust** (product, CLI, native GUI, MCP server, tooling, and tests — zero bundled webview, zero Python runtime) and ships as one self-contained binary (`lico`). Resource budgets are enforced by automated measurement: an
  idle window stays well under `50 MiB` RSS (`~26 MiB` window;
  `~11 MiB` host), scaling from `10` to `100` background sessions adds
  under `+1 MiB` (`<= +10 MiB` budget), and two clean clones build byte-for-byte
  identical release binaries.
- **Human GUI, programmatic CLI / MCP / HTTP.** `lico gui` gives the human
  administrator direct interactive control over sessions, Relay tabs, approvals,
  permission modes, accounts, quotas (`5h` and weekly `7d`), on-demand local
  Voice dictation (`[voice]` transcript class + hands-free `send`/`clear`/`undo`
  commands with zero idle RSS), and on-demand local/SSH directory browsing, while
  scripts and agents use the exact same host contract through the `lico` CLI
  (including zero-config `lico catalog list` / `find`), loopback HTTP (`/v1`),
  and loopback MCP tools.
- **A word search of every conversation on the machine, on a local index.** The
  sixth icon of the toolbar (a magnifying glass) and `lico find WORDS` list the
  conversations of Claude, Codex and agy that hold every word typed, in their
  title, their folder (a word of a path finds the conversations held there) or
  one saying. The index (an FM-index of what was said, kept in the owner-only
  state folder, built in the background at the lowest priority) only rules
  conversations out and never answers; a record over 64 MiB is held in pieces of
  32 MiB, so a saying anywhere in a record of a gigabyte is found. A call ends
  at 8 seconds and says what it left out (`spec/bot-index.md`). While the left side
  shows a folder of another computer, the same icon (and `lico find WORDS
  --ssh-host HOST`) searches the conversations kept on that computer, there:
  the Local LLM chats and the Claude and Codex conversations of your accounts
  on it. The words go inside the ssh connection, never on a command line.
- **Official authentication and strict account isolation.** Lico uses official
  provider sign-in flows only and stores application-owned secrets exclusively in
  the OS keyring (failing closed when unavailable, with no plaintext fallback).
  Multiple accounts per provider keep separate credentials, private state homes,
  and session bindings. Changing a default account never retargets running work,
  and a quota limit, expiration, or login error never silently switches to
  another account or paid billing mode (`no silent account or billing fallback`).
- **Explicit platform boundaries.** Linux ships first behind explicit windowing,
  keyring, process, and display interfaces; Windows follows on the same host and
  protocol contract without claiming cross-platform completion from Linux-only
  evidence.

## Build

Ready-made programs for Linux x86_64 are on the
[Releases](https://github.com/abysslover/lico/releases) page. They need no Rust, only
glibc 2.35 or newer (Ubuntu 22.04 or newer, for example). A release can be older
than the source.

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Build the single executable from a clean public clone (Rust `1.89` or newer). The first
line is needed once: Lico carries a small helper program for other computers, and it is
built for these two targets.

```sh
rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl
cargo build --release --locked -p lico    # target/release/lico
```

Run `lico` to open the desktop workbench (starting `lico host` automatically
when needed; a script or an agent that runs it gets the common commands
instead, `lico help` lists every command, and `lico gui` always opens the
workbench), `lico status` or `lico capabilities` to inspect the local host from
the CLI, and `cargo xtask accept` to verify reproducible
two-clone release builds. Provider CLIs (`claude`, `codex`) are installed
independently.

## Project map

- [Changelog and milestone history](../CHANGELOG.md)
- [Product specification](../spec/product.md) and [protocol v1](../spec/protocol/protocol_v1.md)
- [Specifications index](../spec/README.md) and [component specifications](../spec/components.md)
- [Owner end-to-end guide](manual_end_to_end.md) and [host build reference](../src/host/README.md)
- [Current status and roadmap](../PLAN.md)
- [Versions: the rules for the program, the components and the documents](../spec/versioning.md)
- [Documentation index](README.md), [source](../src/README.md), and [tests](../tests/README.md)
- [Contributing](../CONTRIBUTING.md)
