# lico-gui-files 0.0.2: the specification

**Purpose.** Provide pure GUI helpers for folder validation and filesystem operations (`dirops`), archive listing/vetting and `zip`/`unzip`/`tar` execution (`archive`), and sidebar tab labels and palette colors (`sidebar_tabs`), with zero dependency on `lico-gui`, `lico-host`, or any window/UI state.

The code was extracted from `src/host/gui/src/gui/` (`archive.rs`, `archive_tests.rs`, `dirops.rs`, `dirops_tests.rs`, `sidebar_tabs.rs`) without changing behaviour, replacing `lico_host::wire::shows_nothing` with `lico_core::wire::shows_nothing`.

## Public API

### `dirops`
| Name | Meaning |
|---|---|
| `MAX_NAME_BYTES` (255), `COUNT_LIMIT` (5,000) | Maximum folder/file name length in bytes and recursive delete-count cap. |
| `name_problem(name) -> Option<&'static str>` | Validates a trimmed folder/file name (non-empty, not `.`/`..`, no `/`/`\0`/control, not invisible via `lico_core::wire::shows_nothing`, `<= 255` bytes). |
| `make_dir(parent, name) -> Result<PathBuf, String>` | Creates a validated folder inside `parent` without touching existing entries. |
| `rename(parent, old, new) -> Result<PathBuf, String>` | Renames `old` to validated `new` inside `parent`, refusing if target exists (including dangling symlinks). |
| `remove(path) -> Result<(), String>` | Removes a file, symlink (without following), or directory tree. |
| `describe(path) -> Result<String, String>`, `describe_limited(path, limit)` | Summarizes an entry for delete confirmation (link target, item count up to `limit`/250 ms, or `human_bytes` file size). |
| `human_bytes(n) -> String` | Formats bytes (`< 1024`) or one-decimal `KiB`/`MiB`/`GiB`. |
| `protected(entry, home) -> bool` | True for `/`, `home`, and ancestors of `home` (never resolving the entry's final component). |

### `archive`
| Name | Meaning |
|---|---|
| `MAX_MEMBERS` (100,000), `MAX_TOTAL` (8 GiB), `RUN_LIMIT` (1800 s) | Member count, uncompressed byte sum, and tool execution time caps. |
| `Format` (`Zip`, `Tar`), `Member { kind, size, name }`, `Ran { ok, out, err }` | Archive format, parsed listing entry, and bounded command result. |
| `kind_of(name)`, `stem_of(name)`, `free_name(parent, wanted, ending)` | Archive extension recognition (`.zip`, `.tar`, `.tar.gz`/`.tgz`, `.tar.bz2`/`.tbz2`, `.tar.xz`/`.txz`), stem extraction, and non-clobbering name selection (`1..=1000`). |
| `member_problem(members) -> Option<String>` | Vets listing members before writing anything: rejects links (`l`/`h`), devices/pipes, empty names, leading `/`, `..` segments, control chars, `> MAX_MEMBERS`, or total `> MAX_TOTAL`. |
| `zip_listing(text)`, `tar_listing(text)` | Parses `unzip -Z` and `tar --list --verbose --numeric-owner --quoting-style=escape` output, rejecting forged or line-split listings. |
| `find_tool(name)`, `tool_missing(format)`, `zip_missing()`, `lang_from(var)` | Looks up tools in `/usr/local/bin:/usr/bin:/bin` and selects UTF-8 locale (`C.UTF-8` fallback). |
| `run(cmd, cwd, limit, keep_out)` | Runs a tool with cleared env (`PATH`, `LANG`), null stdin, capped stdout/stderr, and timeout kill. |
| `compress_within(parent, name, limit)`, `extract_within(archive, limit)` | Atomic-staged zip compression and pre-vetted extraction into a free directory, removing partial output on failure/timeout. |

### `sidebar_tabs`
| Name | Meaning |
|---|---|
| `TAB_LABELS` (`["Directories", "Chats", "Bots"]`) | Labels for the three sidebar tabs. |
| `TabPalette { fill, ink, bar }` | `0xAARRGGBB` fill, label ink, and active indicator bar color. |
| `palette(tab, active) -> TabPalette` | Returns tab colors by index and active state. |

## Invariants

- **I1** Folder and archive operations never overwrite an existing entry (files, folders, or dangling symlinks) and never follow symlinks during deletion, counting, or `zip` compression.
- **I2** Archive extraction always lists and vets every member (`member_problem`) before creating the destination folder or extracting any bytes; forged or split listings are rejected whole.
- **I3** External tools run without a shell, with a cleared environment (`PATH=/usr/local/bin:/usr/bin:/bin`, UTF-8 `LANG`), null stdin, bounded output/error capture, and hard timeout cleanup.
- **I4** Sidebar tab colors maintain distinct hues per tab and WCAG contrast `>= 4.5` between `ink` and `fill`.

## Errors

Operations return `Result<_, String>` or `Option<&'static str>` with plain user-facing descriptions; no panic occurs on malformed archive listings or bad paths.

## Dependencies

`lico-core` (`lico_core::wire::shows_nothing`), `lico-util` (`lico_util::random::random_hex`), and `std`. Zero dependency on `lico-gui` or `lico-host`. `external = ["zip", "unzip", "tar", "sh", "sleep", "mkfifo", "truncate"]`.

## Versioning

`0.0.1` (`Cargo.toml` and `RECEIPT.json`). A breaking change to any public signature, vetting limit, or tab label order requires a version bump.

## Tests

Unit tests (`src/archive_tests.rs`, 15; `src/dirops_tests.rs`, 13; `src/sidebar_tabs.rs`, 5) plus public contract tests (`tests/contract.rs`).

## Changes

0.0.2: nothing is done in a folder that does not answer (M31-P07w).
