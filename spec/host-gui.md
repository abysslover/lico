# The program in three packages: what the window and the executable take from the host library

Version: 1.0.2

Kind: a general specification of a part of the product. It is not a dated artifact and it is changed in place

Written for: Lico 0.9.50 (the window was cut out of the host crate in 0.9.43, M26-P03; the small shared leaves left the list in 0.9.44, M28-P01, and the words search in 0.9.45, M28-P02; the decision board of 0.9.46, M28-P03, was a private module and changes nothing here, nor does the zstd decoder of 0.9.48, M28-P05; the text of what the programs say left in 0.9.49, M28-P05b, and the window names `lico_text::leads::TAG` and `agent_text` from the component; the reader of the store of `agy` left in 0.9.50, M28-P05c, and changes nothing here; the driver port left in 0.9.56, M28-P06c: the window names `lico_driver::{parse_api, parse_endpoint}` from the component and the host no longer has the module `driver`)

Authority: the code. The tables of section 3 are compared with the code by `cargo check -p lico -p lico-gui --tests` (a name that is not `pub` stops the build) and the last table is the list that `private/scratch/202612/20261210/00006_m26_p03_probe/` produced from the compiler's own errors

Privacy of this document: it holds names of modules and functions and counts. It holds no path of this machine and no content of any conversation

## 1. What this is

The program `lico` is built from three packages of one workspace, because the executable needs both the host and the window and Cargo allows no cycle of packages:

| Package | Path | Kind | Holds |
|---|---|---|---|
| `lico-host` | `src/host/hostd` | library `lico_host` (and the test double `lico-synth-agent`) | every module of the program except the window; `build.rs` (the commit baked into the program) |
| `lico-gui` | `src/host/gui` | library `lico_gui` | the window: the module `gui` and everything under it |
| `lico` | `src/host/lico` | the executable `lico` | `main.rs`: the dispatch of the roles (`host`, `cred`, `gui`, the command line and the others) |

The window is a leaf: nothing in `lico-host` names `lico_gui`, and only `main.rs` calls it (`lico_gui::run`). The module in the window crate is still called `gui` (`lib.rs` is `pub mod gui; pub use gui::run;`), so that the name of every window test, `gui::...`, and every path inside the window is what it was in one crate; the selection of tests by module name (`tests/testmap.toml`, `src/lico_measure/testmap.py`) relies on that.

## 2. Rules

1. **The library never names the window.** The direction is `lico` to `lico-gui` to `lico-host`; a name the host would need from the window is a decision for the owner, not a dependency.
2. **Only what the list names is public.** A host module is `pub mod` in `lib.rs` only if the window or `main.rs` names it; an item inside it is `pub` only if the window names it (a `pub(crate)` item that the window needed was made `pub`; nothing else was widened). The list below is the record of the widening; a name the window takes that is not public stops the build, and the table is brought to the code in the same commit.
3. **Test-only names reach the window's tests through a feature.** `handoff::Scratch` (a folder that goes with a test) and `clipboard::x_support` (a fake X server, its owner and a fake picture; the scenarios stay in `tests_x`, which only the host compiles) are compiled in the library under `#[cfg(any(test, feature = "testing"))]`; the window crate asks for the feature as a dev-dependency only, so the program never contains them. `testgate` is the same (a gate that lets tests that start X servers or load fonts run one set at a time).
4. **One version.** The three packages carry the version of the program; `tests/stage/tests/all/tree/versions.rs` fails when they differ. `lico --version` reads the library's version (`ident.rs`), which is the program's.
5. **The window's own dependencies stay with it**: `winit`, `softbuffer`, `cosmic-text` and `unicode-linebreak` are dependencies of `lico-gui` alone, so building or testing the library compiles none of them.
6. **The feature `install_seam`** of the test builds belongs to the library (where the code is); the executable forwards it (`install_seam = ["lico-host/install_seam"]`).

## 3. The list

What the window takes from the host library (13 modules, 27 names; counted from the `lico_host::` paths in `src/host/gui/src/gui`, a mention in a comment is not counted):

| Module | Names |
|---|---|
| `call_room` | `strip_call_done`, `strip_call_done_display_line` |
| `core` | `build_id` |
| `folders` | `MAX_NAME`, `shows_nothing`, `valid_name` |
| `handoff` | test support `Scratch` |
| `ident` | `builds`, `title`, `window_line` |
| `ipc` | `MAX_INPUT_TEXT`, `valid_label` |
| `memory` | the module; `Figure`, `own` |
| `mention` | `parse_slash_rename` |
| `native` | `CLAUDE_ID`, `CODEX_ID` |
| `pending` | `PAGE` |
| `stamps` | `Stamps` |
| `testgate` | test support `FONT_SYSTEMS`, `Pass`, `X_SERVERS` |
| `transfer` | the module; `INLINE_MAX`, and made `pub`: `line_count`, `lines_word` (`civil` and `utc_offset`, which were here too, are `lico_util::time` since 0.9.55, M28-P06b) |

(Moved out of `lico-host` in 0.9.77 / M28-P11: `host_settings`, `png_head`, `safe_open`, and `worktree` moved to `lico-host-fs`; `capture` and `clipboard` plus test support `clipboard::x_support` moved to `lico-screen`; the window imports them directly from those components.)

(Extracted out of `lico-gui` in M28-P13: `lico-gui-primitives`, `lico-gui-editor`, `lico-gui-files`, `lico-gui-terminal`, and `lico-gui-transcript`; `lico-gui` depends on them directly. Since M32 also `lico-gui-filelist`, the model of the files window, and since M33 `lico-markdown`, which lays out the Markdown it shows.)

Made `pub` by the cut, all of them (the rest was `pub` already inside a module the window can now reach): `transfer::line_count`, `transfer::lines_word` (and `transfer::utc_offset`, until it went down to `lico-util 0.0.5`), and the test support of `clipboard::x_support` (`Xvfb` and its field `name`, `Serve`, `Owner`, `serve`, `fake_png`) and of `handoff` (`Scratch`, its `new`).

The small shared leaves (`base64`, `hex`, `knob`, `random_hex`, `size_text`, `trim_heap`, the shape check of a path with `dropped`, the synthetic payload makers) are the component `lico-util` (M28-P01), and the words search (`bot_find`, `bot_corpus`, `bot_index`, `hist_corpus`, `hist_pieces`) is the component `lico-search` (M28-P02), and the text of what the programs say (`lines`, `marks`, `leads`, `sanitize`, `strip`, `clip`) is the component `lico-text` (M28-P05b), and the reader of the store that `agy` keeps (`agy_store`) is the component `lico-agy-store` (M28-P05c; the shape check of a session id went down to `lico-util 0.0.2`), and the reader of Claude's record (`provider_record`) is the component `lico-claude-record` (M28-P05d; the two `open` flags it defined went down to `lico-util 0.0.3`, and `home_of` stayed in the host as `claude_home`): the window names them as `lico_util::...`, `lico_search::...`, `lico_text::...` and `lico_claude_record::versions_text`, dependencies of its own, and the host library names them there too; none is listed above. The copy of the programs' conversations (`conv_archive`) is the component `lico-archive` (M28-P06b); the executable reaches its command through `archive_cli`, a one-line module (`pub use lico_archive::run;`), and not by naming the component in its own dispatch, because the dispatch is the one file every test of the binary runs through and naming a component there would make every change of the component select all of them.

What `main.rs` takes (14 modules, each named in its `use lico_host::{...}` line): `archive_cli`, `board_ops`, `browser`, `cli`, `credcmd`, `host`, `ident`, `local`, `mcp_stdio`, `memory`, `records`, `sandbox_ops`, `terminal`, `xjob`. (`main.rs` registered the session kind `local` through the driver port; it calls `local::register()` now, as it calls `terminal::register()`, so that the executable does not take the port component for one line.)

## 4. Changing this

A new name that the window or the executable needs from the host is added to the table and made `pub` in the same commit, as a patch of the program. A cycle is never closed by making the library name the window: the name moves down into the library instead.
