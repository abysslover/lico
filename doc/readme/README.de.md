# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | **Deutsch** | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex und agy in einem kleinen Pure-Rust-Fenster.** Schließen Sie es, und sie arbeiten weiter — auf Linux und Windows 11.

![Lico](../assets/lico-demo.gif)

## Loslegen

Laden Sie das Linux-Programm von [Releases](https://github.com/abysslover/lico/releases) herunter (oder bauen Sie es unter Linux und Windows 11 selbst — siehe [Über Lico](../about.md#build)), dann:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

**+** drücken, einen Agenten wählen, schreiben. Fehlt eine Anbieter-CLI, installiert Lico sie bei Bedarf im Benutzerverzeichnis; Englisch / Koreanisch lässt sich per Klick umschalten.

## Einen Agenten einen anderen fragen lassen

Tippen Sie `@` und seinen Namen. Der eigene **Relay**-Tab zeigt den Austausch, und freigegebene **Broadcast**- / **Fleet**-Befehle pausieren, erneuern oder setzen Sitzungen gemeinsam fort.

![Einen Agenten einen anderen fragen lassen](../assets/call.gif)

## Im Dashboard entscheiden — oder im Automatikmodus weiterlaufen lassen

Braucht ein Agent Ihre Entscheidung, legt er eine Karte mit Vor-, Nachteilen und Empfehlung auf das **Dashboard**. Im **Automatic**-Modus wählt Lico unterwegs die Empfehlung, zeigt manuelle vs. automatische Verläufe und lässt Sie Entscheidungen später prüfen oder ändern.

![Im Dashboard entscheiden — oder im Automatikmodus weiterlaufen lassen](../assets/card.gif)

## Jedes alte Gespräch sofort finden

Öffnen Sie den **Search**-Tab und geben Sie ein Wort ein. Ein lokaler Live-Index findet Treffer in Hauptchats, Agenten-Relays und Sub-Agenten — selbst nachdem Anbieter-Logs abgelaufen sind.

![Jedes alte Gespräch sofort finden](../assets/search.gif)

## Den Verbrauch sehen

Tägliche, wöchentliche und monatliche Tokens für Claude, Codex und agy auf einer lokalen Ansicht.

![Den Verbrauch sehen](../assets/usage.png)

## Für lange Aufgaben gebaut

- **Nahtlose neue Kontexte**: Lange Gespräche wechseln ohne Komprimierung in einen frischen Kontext — Hintergrundaufgaben, Swarms und Warteschlangen bleiben erhalten.
- **Spracheingabe bei Bedarf (Voice)**: Das Telefon-Symbol streamt lokale STT direkt ins Eingabefeld (`[voice]`-Klasse + freihändiges `send`/`clear`/`undo`, null Leerlauf-RSS).
- **Eingebauter lokaler Katalog**: Registrierte Projekte und optionale Scan-Wurzeln sofort mit `lico catalog list` / `find` finden (oder extern per `~/.config/lico/catalog.json`).
- **Unveränderte Bilder**: PNG, JPEG, WebP oder GIF einfügen oder ziehen, mit Inline-Tokens und Hover-Vorschau.
- **Lokale Modelle**: Findet Ollama- und OpenAI-kompatible Server lokal oder über SSH.
- **Nur OS-Schlüsselbund**: Ausgewählte Einträge (wie `gh` mit automatischer Host-Erneuerung) pro Konto teilen, ohne Klartext-Tokens.

## Aus einem Skript nutzen

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## Mehr

| Ich möchte | Lesen |
|---|---|
| jede Ansicht kennenlernen | [Anleitung](../manual_end_to_end.md) |
| wissen, was Lico mit meinen Konten tut und niemals tut | [Über Lico](../about.md) |
| selbst bauen (Linux / Windows 11) | [Über Lico](../about.md#build) |
| sehen, was sich geändert hat | [Änderungen](../../CHANGELOG.md) |
| helfen | [Mitwirken](../../CONTRIBUTING.md) / [Sponsern](https://github.com/sponsors/abysslover) |

Lico startet das eigene Programm jedes Anbieters unverändert, so wie `tmux` die `bash` startet. Es umgeht weder Limits noch die Bedingungen eines Anbieters.

[MIT](../../LICENSE). Unabhängiges Projekt; Anbieternamen bedeuten keine Empfehlung durch diese.
