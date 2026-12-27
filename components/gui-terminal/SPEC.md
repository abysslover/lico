# lico-gui-terminal 0.0.7: the specification

**Purpose.** Provide the GUI terminal tab component: wire screen parser, colour/attribute styling, grid/cell/selection geometry (`screen`), shell vs Lico key routing (`keys`), local `agy` binary discovery (`agy`), terminal tab state machine, blocking watch helper, and host port trait (`view`, `TermHost`), and software pixel grid painting (`paint`), with zero dependency on `lico-gui`, `lico-host`, or `winit`.

The code was extracted from `src/host/gui/src/gui/terminal/` (`mod.rs`, `agy.rs`, `agy_tests.rs`, `keys.rs`, `keys_tests.rs`, `screen.rs`, `screen_tests.rs`, `view.rs` split into `view.rs` + `paint.rs`, `view_tests.rs`), replacing `browser_view::call_watch` with a self-contained `call_watch` and replacing direct `App` access with the `TermHost` port trait.

## Public API

### `screen`
| Name | Meaning |
|---|---|
| `DEFAULT_FG`, `DEFAULT_BG`, `SELECTION_BG` | Default cell foreground/background and selection highlight (`0xAARRGGBB`). |
| `BOLD`, `DIM`, `UNDERLINE`, `INVERSE`, `HIDDEN`, `STRIKE` | Wire attribute bitflags matching `lico-vt`. |
| `MAX_COLS`, `MAX_ROWS`, `MIN_GRID` | Grid size bounds (`lico_vt::MAX_COLS`, `MAX_ROWS`, and `(2, 1)`). |
| `palette`, `colour`, `look`, `Look` | 256-colour/truecolour resolution and attribute look computation. |
| `Run`, `Wire`, `Screen`, `Screen::parse`, `Screen::plain_lines` | Bounded wire screen snapshot parser and mode converter. |
| `Span`, `Piece`, `spans`, `pieces`, `char_at` | Display-column span, narrow/wide glyph piece splitting, and column lookup. |
| `grid_of`, `cell_at`, `cell_near`, `Sel` | Grid sizing, pointer hit-testing, and absolute-line selection spans. |
| `caption`, `agent_word`, `ssh_place`, `ssh_caption_place`, `header`, `status_row` | Tab captions, foreground agent tags, SSH place labels, header, and bottom status row. |

### `keys`
| Name | Meaning |
|---|---|
| `Lico`, `Routed`, `Held`, `NamedKey`, `Logical` | Window actions, routing outcomes, held modifiers, and window-crate-free key inputs. |
| `named_key`, `route` | Maps terminal keys to `lico_vt::encode_key` sequences while reserving Lico chords and window shortcuts. |

### `agy`
| Name | Meaning |
|---|---|
| `installed(path, home) -> bool`, `installed_here() -> bool` | Checks whether an executable regular `agy` binary (or symlink to one) exists in `PATH` or `~/.local/bin` / `~/bin`. |

### `view` & `paint`
| Name | Meaning |
|---|---|
| `TermJob`, `TTab`, `TabGeom`, `TermState`, `ScrollDelta`, `StartContext` | Terminal tab state, queued input, selection, and start-target inputs. |
| `TermHost` | Port trait (`term`, `term_mut`, `socket`, `spawn_call`, `spawn_watch`, `copy_text`, `start_paste`, `set_flash`, `set_dirty`, `obscured`, `overlay_open`, `preedit`, `on_activate`, `on_drop`, `with_pane_cue`). |
| `call_watch(socket, request) -> Value` | Self-contained blocking Unix-socket single-line JSON watch RPC helper. |
| `start_dir`, `start_target` | Resolves `(ssh_host, cwd)` for opening local or remote SSH terminals. |
| `paint::paint`, `paint::header`, `paint::status_row`, `paint::hint_items`, `paint::tab_agent`, `paint::tab_picture`, `paint::strip`, `paint::tab_entries`, `paint::to_json`, `paint::text_request` | Software pixel painting of the terminal grid/cursor/selection and tab strip/dump helpers. |

## Invariants

- **I1** Untrusted host JSON replies are bounded (`MAX_COLS`, `MAX_ROWS`, `MAX_RUN_CHARS = 1000`, `MAX_TITLE_CHARS = 256`, counts clamped to `1_000_000_000`) and malformed rows/runs are dropped without panicking.
- **I2** Watch generation monotonicity: scrolling or re-activating increments `tab.gen` and drops stale `TermJob::Watch` replies from earlier generations; scrolled-back views do not re-arm live watches until returning to `scroll == 0`.
- **I3** Input ordering and limits: queued bytes for the same tab join up to `JOIN = 4096` bytes, pastes chunk at `CHUNK = 32 KiB`, non-UTF-8 sequences travel base64-encoded, and `terminal_ended` / `unknown_tab` clears the pending queue.
- **I4** Zero dependency on `lico-gui`, `lico-host`, or `winit`.

## Errors

`call_watch` returns `{"ok": 0, "error": "host_unreachable"}` on socket/EOF/parse failures. `TermState` translates `terminal.open` errors into user-facing flash messages and drops tabs on `unknown_tab`.

## Dependencies

`lico-vt`, `lico-gui-primitives`, `cosmic-text = "=0.19.0"`, `serde_json`, and `std`. Zero dependency on `lico-gui` or `lico-host`.

## Versioning

`0.0.2` (`Cargo.toml` and `RECEIPT.json`). 0.0.2 (M29-P22): every terminal tab has a picture (`paint::tab_picture`: the agent's that runs in it, else the terminal's; `paint::strip` gives it for every tab and the state says its name), and the caption of a tab is its name alone (`screen::caption` no longer begins with the text of a prompt; `screen::without_prompt` is gone). Patch bumps (`+1`) for internal fixes; minor/major only per workspace versioning rules.

## Tests

Unit tests (`src/agy_tests.rs`, 2; `src/keys_tests.rs`, 11; `src/screen_tests.rs`, 25; `src/view_tests.rs`, 27; total 65) plus public contract tests (`tests/contract.rs`).

## Changes

0.0.7: A key asks for no frame of its own: what it does is drawn when the program answers (M33-P10).

0.0.6: The text of a terminal is drawn as the program wrote it, whatever the language of the window is (M33-P06).

0.0.5: A terminal that is not opened says why in plain words (M33-P04).

0.0.4: The wheel goes to a program that asked for the mouse as the wheel, one report a step (three for Codex, which moves one line a report), and no more as the arrow keys. The keys of the person always go as `data` (M31-P13).

0.0.3: a terminal does not start in a folder that does not answer (M31-P07w).
