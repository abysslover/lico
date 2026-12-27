# Lico (Lightweight Interface for CLI Orchestration)

[English](README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | **Deutsch** | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

Eine ultraleichte native Desktop-Workbench für agentische CLI-Workflows (`v0.10.97`)

**Lico** ist eine schlanke, native Desktop-Workbench, um langlebige CLI-Coding-Agenten wie Claude Code, Codex und `agy` über mehrere Ordner, Konten und Remote-Maschinen hinweg in einem einzigen Fenster zu steuern und zu überwachen.

Lico ist bewusst weder eine vollständige IDE noch eine eingebettete Browser-Runtime (Electron / WebView) oder ein Cloud-Scheduler. Ähnlich wie `tmux` unter `bash` hostet es die offiziellen CLI-Programme der Anbieter unverändert und bündelt Kontext, Freigaben, Status und Suche.

![Lico Demo](doc/assets/lico-demo.gif)

## Kernfunktionen

- **Trennung von Ausführung und Oberfläche:** Der Hintergrund-Host (`lico host`) verwaltet Agentenprozesse, Output-Draining und persistente Ereignisprotokolle unabhängig vom Fenster. Das Schließen oder Ausblenden von `lico gui` unterbricht laufende Aufgaben nicht.
- **Ultraleichte einzelne Rust-Binärdatei:** Direkt gerenderter nativer Client ohne eingebettete WebView als Einzelbinärdatei (`lico`).
  - Leerlauf-RSS des Fensters: ca. `~26 MiB` (Host `~11 MiB`, Ziel `< 50 MiB`)
  - Zusätzlicher Speicher bei 10 → 100 Hintergrundsitzungen: `< +1 MiB` (Budget `<= +10 MiB`)
  - Byte-identische reproduzierbare Release-Builds über zwei saubere Klone
- **Multi-Agenten-Zusammenarbeit & Remote-Steuerung:**
  - Lokale Verzeichnisse, Git Worktrees und SSH-Remote-Sitzungen
  - Call Rooms, geteilte Kontext-Erwähnungen (`@AgentName`) und anbieterübergreifende Sitzungen
  - Echtzeit-Tracking von Tokens und Kontingenten (5 Stunden & 7 Tage), Freigaben und Berechtigungsmodi
  - GUI (`lico gui`), CLI (`lico`), Loopback-HTTP (`/v1`) und Loopback-MCP-Tools teilen denselben Host-Vertrag
- **Lokale Volltextsuche mit Index:** Über das Lupensymbol oder `lico find WORDS` lassen sich alle Gespräche von Claude, Codex und `agy` (Titel, Ordner, Beiträge) durchsuchen – per lokalem FM-Index mit niedrigster Hintergrundpriorität (32-MiB-Segmente ab 64 MiB Verlauf) sowie Remote-Suche per `--ssh-host HOST` innerhalb der SSH-Verbindung (8 s Limit).
- **Offizielle Authentifizierung & strikte Kontoisolation:** Nutzt ausschließlich offizielle Login-Flows und speichert App-Geheimnisse nur im OS-Schlüsselbund (fail closed ohne Klartext-Fallback). Ein Wechsel des Standardkontos ändert laufende Aufgaben nicht; bei Limit- oder Anmeldefehlern erfolgt niemals ein automatischer Wechsel auf ein anderes Konto oder kostenpflichtige Abrechnung.

## Unterstützte Plattformen

- **Linux:** Zuerst unterstützt
- **Windows:** Nachfolgend auf demselben Host- und Protokollvertrag geplant

## Installation & Nutzung

### Voraussetzungen

- Anbieter-CLIs (`claude`, `codex` usw.) müssen separat installiert sein.
- Für den Build aus dem Quellcode ist die Rust-Toolchain (`cargo`) erforderlich.

### Aus dem Quellcode bauen

```sh
cargo build --release --locked -p lico    # target/release/lico
```

### Wichtige Befehle

- `lico` : Desktop-Workbench starten (startet `lico host` bei Bedarf automatisch)
- `lico gui` : GUI immer explizit starten
- `lico help` : Alle Befehle anzeigen
- `lico status` / `lico capabilities` : Status und Fähigkeiten des lokalen Hosts prüfen
- `lico find WORDS` : Alle lokalen Gespräche durchsuchen (`--ssh-host HOST` für Remote-Hosts)

### Reproduzierbaren Build prüfen

```sh
PYTHONPATH=src python3 -m lico_measure.suite acceptance
```

## Dokumentationsübersicht

- Änderungsprotokoll: [CHANGELOG.md](CHANGELOG.md)
- Produktspezifikation: [product_spec.md](doc/product/202610/20261023/00001_product_spec/product_spec.md)
- Roadmap: [roadmap.md](doc/product/202610/20261025/00001_roadmap/roadmap.md)
- End-to-End-Handbuch: [manual_end_to_end.md](doc/manual_end_to_end.md)
- Host-Build-Referenz: [src/host/README.md](src/host/README.md)
- Aktueller Stand & Abnahmekriterien: [PLAN.md](PLAN.md)
- Mitwirken: [CONTRIBUTING.md](CONTRIBUTING.md)

## Lico unterstützen

Lico ist ein unabhängiges Open-Source-Projekt unter MIT-Lizenz – entwickelt ohne Electron oder WebViews.

Wenn Lico dir Zeit im Umgang mit Claude Code, Codex oder Multi-Agenten-CLI-Workflows spart, ziehe ein Sponsoring in Betracht. Beiträge fließen direkt in Wartung, plattformübergreifende Builds und LLM-API-Kosten für Multi-Agenten-Tests.

- **GitHub Sponsors:** <https://github.com/sponsors/abysslover>

## Lizenz

[MIT License](LICENSE)

Lico ist ein unabhängiges Open-Source-Projekt. Genannte Anbieternamen dienen ausschließlich der Identifikation kompatibler Integrationen und stellen keine offizielle Empfehlung dar.
