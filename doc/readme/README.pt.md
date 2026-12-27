# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | **Português** | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex e agy em uma única janela pequena.** Feche-a, e eles continuam trabalhando.

![Lico](../assets/lico-demo.gif)

## Começar

Baixe o programa para Linux em [Releases](https://github.com/abysslover/lico/releases) e depois:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Clique em **+**, escolha um agente e escreva.

## Deixe um agente perguntar a outro

Digite `@` e o nome dele. A aba **Call** mostra o que eles disseram.

![Deixe um agente perguntar a outro](../assets/call.gif)

## Decida escolhendo uma opção

Um agente que precisa da sua decisão coloca um cartão no painel.

![Decida escolhendo uma opção](../assets/card.png)

## Encontre qualquer conversa antiga

Clique na lupa e digite uma palavra.

![Encontre qualquer conversa antiga](../assets/search.gif)

## Veja quanto você usou

![Veja quanto você usou](../assets/usage.png)

## Use um modelo local

O Lico encontra servidores do tipo Ollama e OpenAI, neste computador ou por SSH. Escolha um e converse.

## Use a partir de um script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## Mais

| Eu quero | Ler |
|---|---|
| conhecer cada tela | [Guia](../manual_end_to_end.md) |
| saber o que o Lico faz e nunca faz com minhas contas | [Sobre o Lico](../about.md) |
| compilar eu mesmo | [Sobre o Lico](../about.md#build) |
| ver o que mudou | [Registro de mudanças](../../CHANGELOG.md) |
| ajudar | [Contribuir](../../CONTRIBUTING.md) / [Patrocinar](https://github.com/sponsors/abysslover) |

O Lico inicia o programa de cada provedor sem alterações, como o `tmux` inicia o `bash`. Ele nunca contorna um limite nem os termos de um provedor.

[MIT](../../LICENSE). Projeto independente; os nomes dos provedores não implicam endosso.
