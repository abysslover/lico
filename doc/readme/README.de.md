# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | **Deutsch** | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex und agy in einem kleinen Fenster.** Schließen Sie es, und sie arbeiten weiter.

![Lico](../assets/lico-demo.gif)

## Loslegen

Laden Sie das Linux-Programm von [Releases](https://github.com/abysslover/lico/releases), dann:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

**+** drücken, einen Agenten wählen, schreiben.

## Einen Agenten einen anderen fragen lassen

Tippen Sie `@` und seinen Namen. Der Tab **Call** zeigt, was sie gesagt haben.

![Einen Agenten einen anderen fragen lassen](../assets/call.gif)

## Entscheiden durch Auswahl

Braucht ein Agent Ihre Entscheidung, legt er eine Karte auf das Dashboard.

![Entscheiden durch Auswahl](../assets/card.png)

## Jedes alte Gespräch finden

Auf die Lupe klicken und ein Wort eingeben.

![Jedes alte Gespräch finden](../assets/search.gif)

## Den Verbrauch sehen

![Den Verbrauch sehen](../assets/usage.png)

## Ein lokales Modell nutzen

Lico findet Server im Stil von Ollama und OpenAI, auf diesem Rechner oder über SSH. Wählen Sie einen und legen Sie los.

## Aus einem Skript nutzen

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## Mehr

| Ich möchte | Lesen |
|---|---|
| jede Ansicht kennenlernen | [Anleitung](../manual_end_to_end.md) |
| wissen, was Lico mit meinen Konten tut und niemals tut | [Über Lico](../about.md) |
| selbst bauen | [Über Lico](../about.md#build) |
| sehen, was sich geändert hat | [Änderungen](../../CHANGELOG.md) |
| helfen | [Mitwirken](../../CONTRIBUTING.md) / [Sponsern](https://github.com/sponsors/abysslover) |

Lico startet das eigene Programm jedes Anbieters unverändert, so wie `tmux` die `bash` startet. Es umgeht weder Limits noch die Bedingungen eines Anbieters.

[MIT](../../LICENSE). Unabhängiges Projekt; Anbieternamen bedeuten keine Empfehlung durch diese.
