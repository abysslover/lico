# Lico

**English** | [简体中文](doc/readme/README.zh-CN.md) | [हिन्दी](doc/readme/README.hi.md) | [Español](doc/readme/README.es.md) | [العربية](doc/readme/README.ar.md) | [Français](doc/readme/README.fr.md) | [Português](doc/readme/README.pt.md) | [Bahasa Indonesia](doc/readme/README.id.md) | [Русский](doc/readme/README.ru.md) | [Deutsch](doc/readme/README.de.md) | [日本語](doc/readme/README.ja.md) | [Tiếng Việt](doc/readme/README.vi.md) | [한국어](doc/readme/README.ko.md)

**Claude Code, Codex and agy in one small window.** Close it, and they keep working.

![Lico](doc/assets/lico-demo.gif)

## Start

Get the Linux program from [Releases](https://github.com/abysslover/lico/releases), then:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Press **+**, pick an agent, type.

## Let one agent ask another

Type `@` and its name. The **Call** tab shows what they said.

![Let one agent ask another](doc/assets/call.gif)

## Decide by picking an option

An agent that needs your decision puts a card on the Dashboard.

![Decide by picking an option](doc/assets/card.png)

## Find any old conversation

Click the magnifying glass and type a word.

![Find any old conversation](doc/assets/search.gif)

## See what you used

![See what you used](doc/assets/usage.png)

## Use a local model

Lico finds Ollama and OpenAI-style servers, on this computer or over SSH. Pick one and talk.

## Use it from a script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## More

| I want to | Read |
|---|---|
| learn every screen | [Guide](doc/manual_end_to_end.md) |
| know what Lico does and never does with my accounts | [About Lico](doc/about.md) |
| build it myself | [About Lico](doc/about.md#build) |
| see what changed | [Changelog](CHANGELOG.md) |
| help | [Contributing](CONTRIBUTING.md) / [Sponsor](https://github.com/sponsors/abysslover) |

Lico starts each provider's own program unchanged, as `tmux` starts `bash`. It never works around a limit or a provider's terms.

[MIT](LICENSE). Independent project; provider names do not imply endorsement.
