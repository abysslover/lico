# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | **Português** | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex e agy em uma pequena janela Pure Rust.** Feche-a, e eles continuam trabalhando — no Linux e Windows 11.

![Lico](../assets/lico-demo.gif)

## Começar

Baixe o binário para Linux em [Releases](https://github.com/abysslover/lico/releases) (ou compile do código-fonte no Linux e Windows 11 — veja [Sobre o Lico](../about.md#build)) e depois:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Clique em **+**, escolha um agente e escreva. Falta o CLI de um provedor? O Lico instala sob demanda na sua pasta pessoal, e você alterna entre inglês e coreano com um clique.

## Deixe um agente perguntar a outro

Digite `@` e o nome dele. A aba dedicada **Relay** mostra o que disseram, e os controles aprovados **Broadcast** / **Fleet** permitem pausar, renovar ou continuar sessões em conjunto.

![Deixe um agente perguntar a outro](../assets/call.gif)

## Decida no painel — ou deixe o modo Automático seguir

Um agente que precisa da sua escolha coloca um cartão no **Dashboard** com prós, contras e recomendação. Ative o modo **Automatic** ao se ausentar: o Lico escolhe a recomendação, acompanha tendências manual vs automático e permite revisar ou alterar decisões depois.

![Decida no painel — ou deixe o modo Automático seguir](../assets/card.gif)

## Encontre qualquer conversa antiga na hora

Abra a aba **Search** e digite uma palavra. Um índice local em tempo real busca em chats principais, relés entre agentes e subagentes — mesmo após os logs expirarem.

![Encontre qualquer conversa antiga na hora](../assets/search.gif)

## Veja quanto você usou

Acompanhe tokens diários, semanais e mensais de Claude, Codex e agy em uma única tela local.

![Veja quanto você usou](../assets/usage.png)

## Feito para tarefas longas

- **Novos contextos sem interrupção**: conversas longas seguem em um contexto limpo sem compactar nem perder tarefas em segundo plano, enxames ou mensagens na fila.
- **Ditado por voz sob demanda (Voice)**: ative o ícone de telefone para enviar STT local direto ao editor (classe `[voice]` + comandos livres `send`/`clear`/`undo`, zero RSS ocioso).
- **Catálogo local integrado**: encontre projetos registrados e raízes opcionais com `lico catalog list` / `find` sem configuração (ou conecte `~/.config/lico/catalog.json`).
- **Imagens originais**: cole ou arraste PNG, JPEG, WebP ou GIF com tokens integrados e miniaturas ao passar o mouse.
- **Modelos locais**: descobre servidores compatíveis com Ollama e OpenAI nesta máquina ou via SSH.
- **Apenas chaveiro do sistema**: compartilhe entradas escolhidas (como `gh`, com renovação automática no host) por conta, sem tokens em texto puro.

## Use a partir de um script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## Mais

| Eu quero | Ler |
|---|---|
| conhecer cada tela | [Guia](../manual_end_to_end.md) |
| saber o que o Lico faz e nunca faz com minhas contas | [Sobre o Lico](../about.md) |
| compilar eu mesmo (Linux / Windows 11) | [Sobre o Lico](../about.md#build) |
| ver o que mudou | [Registro de mudanças](../../CHANGELOG.md) |
| ajudar | [Contribuir](../../CONTRIBUTING.md) / [Patrocinar](https://github.com/sponsors/abysslover) |

O Lico inicia o programa de cada provedor sem alterações, como o `tmux` inicia o `bash`. Ele nunca contorna um limite nem os termos de um provedor.

[MIT](../../LICENSE). Projeto independente; os nomes dos provedores não implicam endosso.
