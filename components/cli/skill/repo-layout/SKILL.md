---
name: repo-layout
description: Standard public repository layout for Rust projects managed in Lico: slim external-user doc/, unified spec/, implementation-only components/ and src/, per-component tests/ tree, and gitignored private/ for internal dev logs.
---

# Standard Public Repository Layout

Follow this layout across public Rust repositories so any external reader who clones the repository gets a clean, self-contained tree without internal diaries, unreferenced media, or tests mixed into production source folders.

## Top-level structure

```text
README.md                 Concise landing page (<= 90 lines, visual demo/screenshots, language bar, sponsor link)
LICENSE                   Open-source license (MIT)
CONTRIBUTING.md           How to build, verify, and contribute
PLAN.md                   Current status and roadmap summary only (no phase diaries)
Cargo.toml / Cargo.lock   Workspace manifest and pinned lockfile
.github/
  FUNDING.yml             Sponsor configuration
  workflows/release.yml   Release builds with SHA-256 checksums
doc/                      External user documentation only
  README.md               Documentation index
  readme/README.<lang>.md Translated READMEs (12 languages, all links verified)
  assets/                 Only live images/GIFs referenced by README or doc/
spec/                     Unified public specifications (single source of truth)
  README.md               Specification index
  components.md           Index linking every components/<name>/SPEC.md
  proposals/              Draft architecture/design proposals
components/<name>/        Versioned workspace components (implementation only)
  Cargo.toml              With `autotests = false` and explicit `[[test]]` paths into `tests/`
  SPEC.md                 Component contract, public API, invariants, and change log
  RECEIPT.json            Input/surface hash and test verification receipt
  src/                    Production code only (no inline `#[cfg(test)]` blocks or `*_tests.rs`)
src/                      Application/host/GUI crates (implementation only)
tests/                    All tests organized cleanly by target
  components/<name>/      Integration tests, fixtures, and `unit/` white-box unit tests per component
  host/ (or app/)         Application/host/GUI unit and integration tests
  tools/                  Workspace tooling tests (e.g. `tests/tools/xtask/`)
  stage/                  End-to-end binary/system stage suites
  fixtures/               Shared test fixtures
private/                  Gitignored local-only directory (internal dev logs, archives, worktrees, scratch)
```

## Mandatory rules

1. **`doc/` is strictly for external users and adopters.**
   - Keep only active guides, manuals, runbooks, translated READMEs (`doc/readme/`), and live visual assets (`doc/assets/`) referenced by tracked Markdown files.
   - Move historical milestone reports, phase diaries, audit notes, and scratch captures into gitignored `private/` (never commit them to `doc/`).
2. **`spec/` is the single public specification tree.**
   - Consolidate product, architecture, protocol, security, and versioning specs under `spec/` with a `spec/README.md` index.
   - Keep each component's contract at `components/<name>/SPEC.md` and index all of them in `spec/components.md`.
3. **`components/` and `src/` are implementation-only.**
   - Do not keep `components/<name>/tests/`, `src/**/tests.rs`, `*_tests.rs`, or inline `#[cfg(test)] mod ... { ... }` bodies inside production source trees.
   - Place integration tests under `tests/components/<name>/` (declared via `autotests = false` and explicit `[[test]] path = "../../tests/components/<name>/..."` in `Cargo.toml`).
   - Place white-box unit tests under `tests/components/<name>/unit/` (or `tests/host/<crate>/unit/`) and link them from the owning module with a 2-line `#[cfg(test)] #[path = "..."] mod ...;` stub.
   - Feature-gated library helpers (`#[cfg(feature = "testing")]`) that downstream dev-dependencies import may remain in `components/<name>/src/`.
4. **Hygiene and release gates.**
   - Pure Rust workspace/tooling/tests (no Python test suites or ad-hoc helper scripts).
   - Start every new project, crate, tool, or component at `0.0.1` and bump `patch +1` by default (never bump `minor` or `major` without explicit approval or `patch` rollover past `99`).
   - Never commit `AGENTS.md`, `CLAUDE.md`, `private/`, secrets, absolute local paths, or middle dot (`U+00B7`) characters in code or documentation.
   - Keep component receipts, solid records (if used), and release checksum workflows green before any public release.
