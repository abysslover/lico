# Lico

**English** | [简体中文](doc/readme/README.zh-CN.md) | [हिन्दी](doc/readme/README.hi.md) | [Español](doc/readme/README.es.md) | [العربية](doc/readme/README.ar.md) | [Français](doc/readme/README.fr.md) | [Português](doc/readme/README.pt.md) | [Bahasa Indonesia](doc/readme/README.id.md) | [Русский](doc/readme/README.ru.md) | [Deutsch](doc/readme/README.de.md) | [日本語](doc/readme/README.ja.md) | [Tiếng Việt](doc/readme/README.vi.md) | [한국어](doc/readme/README.ko.md)

**Claude Code, Codex and agy in one small Pure Rust window.** Close it, and they keep working — on Linux and Windows 11.

![Lico](doc/assets/lico-demo.gif)

## Start

Get the Linux binary from [Releases](https://github.com/abysslover/lico/releases) (or build from source on Linux and Windows 11 — see [About Lico](doc/about.md#build)), then:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Press **+**, pick an agent, type. Missing a provider CLI? Lico installs it on demand in your home folder, and you can switch the UI between English and Korean in one click.

## Let one agent ask another

Type `@` and its name. The dedicated **Relay** tab shows what they said, and user-approved **Broadcast** / **Fleet** controls let you pause, renew, or continue sessions together.

![Let one agent ask another](doc/assets/call.gif)

## Decide on the Dashboard — or let Automatic mode keep going

An agent that needs your choice puts a card on the **Dashboard** with pros, cons, and a recommendation. Turn on **Automatic** mode while you are away: Lico picks the recommended option, tracks manual vs automatic trends, and lets you review or change any decision later.

![Decide on the Dashboard — or let Automatic mode keep going](doc/assets/card.gif)

## Find any old conversation instantly

Open the **Search** tab and type a word. A local live index finds matches across main chats, agent calls, and sub-agents — even after provider logs expire.

![Find any old conversation instantly](doc/assets/search.gif)

## See what you used

Track daily, weekly, and monthly tokens across Claude, Codex, and agy on one local screen.

![See what you used](doc/assets/usage.png)

## Built for long-running work

- **Seamless new contexts**: long conversations roll over into a fresh context without compacting or losing background work, swarms, or queued messages.
- **On-demand Voice dictation**: toggle the toolbar phone icon to stream local STT directly into the composer (`[voice]` transcript class + hands-free `send`/`clear`/`undo` commands, zero idle RSS).
- **Built-in local catalog**: find registered projects and optional scan roots instantly via `lico catalog list` / `find` with zero setup (or plug in an external catalog via `~/.config/lico/catalog.json`).
- **Verbatim images**: paste or drag PNG, JPEG, WebP, or GIF with inline tokens and hover thumbnails.
- **Local models**: discover Ollama and OpenAI-compatible servers on this machine or over SSH.
- **OS keyring only**: share selected keyring entries (such as `gh`, with automatic host-side refresh) per account with zero plaintext tokens.

## Use it from a script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## More

| I want to | Read |
|---|---|
| learn every screen | [Guide](doc/manual_end_to_end.md) |
| know what Lico does and never does with my accounts | [About Lico](doc/about.md) |
| build it myself (Linux / Windows 11) | [About Lico](doc/about.md#build) |
| see what changed | [Changelog](CHANGELOG.md) |
| help | [Contributing](CONTRIBUTING.md) / [Sponsor](https://github.com/sponsors/abysslover) |

Lico starts each provider's own program unchanged, as `tmux` starts `bash`. It never works around a limit or a provider's terms.

[MIT](LICENSE). Independent project; provider names do not imply endorsement.
