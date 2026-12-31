# lico-cli 0.0.47: the specification

**Purpose.** Implement the `lico` CLI command dispatch and socket request builders (`cli`, `session_cli`, `board_cli`, `catalog_cli`, `choices_cli`, `continue_cli`, `decision_cli`, `find_cli`, `login_cli`, `real_screen_cli`, `sandbox_cli`, `settings_cli`, `terminal_cli`, `archive_cli`, `wait_cli`) plus the `mcp-stdio` JSON-RPC relay (`mcp_stdio`), with `browser_cli` injected via `BrowserCliPort` and zero dependency on `lico-host`.

The code was extracted from `src/host/hostd/src/` without changing behaviour.

## Public API

### `cli`
| Name | Meaning |
|---|---|
| `USAGE: &str` | Top-level `lico` CLI usage text and flag documentation. |
| `BrowserCliPort` | Port trait injecting `browser_cli` (`request`, `installing_line`, `finished_line`) from `lico-host` so `lico-cli` stays independent of `lico-host`. |
| `DisplayCliPort` | Port trait injecting `vdisplay::cli` from `lico-host` without coupling `lico-cli` to `lico-host`. |
| `run_with(args, browser, display)` | Dispatches `lico` CLI subcommands over `$LICO_SOCKET` / `$XDG_RUNTIME_DIR/lico/host.sock` or local screen/display tools. |

### Request builders & subcommand helpers
| Module | Entry points |
|---|---|
| `bare` | `here()` and `choose(at_terminal, screen, agent)`: `Bare::Window` or `Bare::Guide` for `lico` with nothing after it; `window_asked(args, at_terminal)`: the words for the window and whether it opens apart from the terminal; `GUIDE`, `window_line_here()`, `AGENT_NAMES`. |
| `archive_cli` | Re-exports `lico_archive::run`. |
| `board_cli` | `project_request`, `board_request`, `confirmed_request`, `finish`, `typed_id`, `purge_target`. |
| `catalog_cli` | `USAGE`, `MAX_ENTRIES`, `Entry`, `Command`, `default_state_dir()`, `default_roots_file()`, `read_projects(state_dir)`, `read_roots(path)`, `collect(state_dir, roots)`, `filter_entries(entries, keywords)`, `format_entries(entries, json_out, query)`, `parse(args)`, `answer(args, state_dir, roots_file)`, `run(args)`: on-demand read-only `catalog list|find <keyword...> [--json]` over `projects.json` and optional `catalog_roots.txt` (bounded depth `1..=2`, symlink/dot-dir/`node_modules`/`target` skip, cap 512), no host. |
| `choices_cli` | `request(verb, session, args, generation)`. |
| `continue_cli` | `request(session, args)`. |
| `decision_cli` | `request`, `answer_target`, `typed_card`, `answer_request`. |
| `find_cli` | `request(args)`: `find WORDS [--sort main\|between\|sub]... [--limit N] [--after NAME] [--ssh-host HOST]`; `--sort` names the conversations looked in (sent as `sorts`, a list, each once; any other word is a usage error; without it nothing is sent and all are looked in); with `--ssh-host` the words are searched in the chats kept on that computer (M30-P03: the Local LLM chats; M30-P09: also the Claude and Codex conversations of the person's accounts there). `--after` takes the place the last answer gave as `next`, as it is. |
| `login_cli` | `NO_CODE`, `code_of`, `end_earlier`, `read_code`. |
| `mcp_stdio` | `run(args)` — bounded loopback JSON-RPC stdio-to-HTTP relay for `lico mcp-stdio FILE`. |
| `real_screen_cli` | `parse_request(args)`, `cli(args, socket)`. |
| `sandbox_cli` | `request_with_stdin(args, cwd, read_stdin)`. |
| `session_cli` | `wants_help`, `create_request`, `parse_history`, `run_history`, `parse_send`, `run_send`, `TurnWaiter`, `validate_png_bytes`, `decode_rec_text`. |
| `settings_cli` | `request(args, flag)`. |
| `skill_cli` | `BASIC_NAME`, `BASIC`, `REPO_LAYOUT_NAME`, `REPO_LAYOUT`, `BUILTIN_SKILLS`, `Skill`, `home_skills`, `project_skills(cwd)`, `description_of(text)`, `list(home, project)`, `keep_basic(home)`, `elsewhere(person, loaded)`: the skills of the other programs that no place of `loaded` holds, `answer(args, home, cwd, others)`, `run(args, cwd, usage)`: `skill list|show NAME [--cwd DIR]`, files read by this process, no host. |
| `terminal_cli` | `request(args, cwd)`, `plain_text(args, reply)`. |
| `wait_cli` | `USAGE`, `run(args)`: `wait file\|change\|process ... [--limit SECONDS]`: what happened and the exit (0, or 124 when the limit came first); inotify and a pidfd on Unix, Win32 directory change notifications and process wait handles on Windows, no host. |

## Invariants

- **I1** `lico-cli` has zero dependency on `lico-host` or `lico-gui`; host-owned browser and display CLI entrypoints enter only through `BrowserCliPort` and `DisplayCliPort`.
- **I2** Terminal confirmation commands (`board purge|aside`, `decision answer|change`) refuse non-terminal stdin and mismatched confirmations before issuing socket requests.
- **I3** `mcp_stdio` connects only to `127.0.0.1` at the validated port with a `Bearer <32hex>.<64hex>` header, caps request/response sizes (`128 KiB` / `1 MiB`), and never echoes credentials.
- **I4** `cli::USAGE` documents the CLI flags accepted by the subcommand parsers without `U+00B7` or private workspace strings.

## Errors

Request builders return `Result<Value, &'static str>` (`Err("usage")` or `Err("not_confirmed")`) without contacting the host; CLI dispatch exits `0` (ok), `1` (usage), `2` (host error / runner non-zero), `3` (unreachable), or `4` (timeout).

## Dependencies

`lico-archive`, `lico-core`, `lico-host-guard`, `lico-screen`, `serde_json`, `std` (plus `lico-terminal` and `lico-util` in `[dev-dependencies]`). Zero dependency on `lico-host`.

## Versioning

`0.0.12` (`Cargo.toml` and `RECEIPT.json`): the skill `lico` begins with what a person asks and the one thing to do for it, the new name of a conversation first (M31-P07t). 0.0.11: `[auto-allowed] ...` is no part of an answer (M31-P07s). 0.0.10: `settings` takes `--agent-talk on|off` (M31-P07j). 0.0.9: `skill_cli` added (M31-P06a): the skills of the person and of the project, and the program's own skill `lico` whose text is `skill/lico/SKILL.md`. 0.0.8: `session choose` takes `--planner NAME` and `--executor NAME` (the two roles of agy's Orchestrator, sent as `planner` and `executor` of `session.choose`; the host checks the values) and the usage text has their line (M31-P07). 0.0.7: `session send` takes the name of a session, or the first 7 or more characters of its id, where it took an id (`session_name`, private; the names are read from `status`, asked only when a word is not an id), and `--from` with `--wait` prints the answer of the turn the text starts (`SendMode::PeerWait`); the request sent is the `transfer.send` it was (M31-P05). 0.0.6: the usage text of `find --ssh-host` names what is searched there since M30-P09; no call changed. 0.0.5: `find` takes `--ssh-host HOST`, once (M30-P03). 0.0.4: `cli::USAGE` says how a Local LLM chat kept on another computer is listed (`chat list --ssh-host HOST --cwd DIR`) and opened by its name (`session create --kind local --ssh-host HOST --resume NAME`) (M30-P02). 0.0.3: `session place ID [BEFORE]` added to the commands and to `cli::USAGE` (M29-P18).

## Tests

Unit tests across `src/*.rs` and `src/mcp_stdio/tests.rs`, plus public contract tests (`tests/contract.rs`).

## Changes

0.0.48: strengthened `skill/lico/SKILL.md` Dashboard section to explicitly require `decision` (`action: "ask"`) before ending or parking any turn (including `/swarm`, post-compaction `[new context]`, and milestone/phase summary endings) instead of closing with a plain-text next-step question (M33-P102).

0.0.47: added built-in read-only `catalog_cli` (`lico catalog list [--json]` and `lico catalog find <keyword...> [--json]`) reading registered projects (`projects.json`) and optional owner-configured scan roots (`catalog_roots.txt`) with no host or daemon, updated `bare::GUIDE`, `cli::USAGE`, and `skill/lico/SKILL.md` (M33-P86).

0.0.46: updated `skill/lico/SKILL.md` to present `repo-layout` as an optional Rust project layout reference and document optional `$XDG_CONFIG_HOME/lico/instructions.txt` alongside `catalog.json` for owner-configured session instructions (M33-P84).

0.0.45: generalized `skill/lico/SKILL.md` local catalog wording (`local assets`, `restricted or sensitive`) so public docs carry no domain-specific terminology (M33-P83).

0.0.44: added generic `Local catalog` guidance (`$XDG_CONFIG_HOME/lico/catalog.json`) to `skill/lico/SKILL.md` so sessions prefer an owner-configured local catalog over recursive directory scans while preserving restricted/sensitive metadata-only boundaries (M33-P83).

0.0.43: added built-in `repo-layout` skill (`skill/repo-layout/SKILL.md`, `REPO_LAYOUT_NAME`, `REPO_LAYOUT`, `BUILTIN_SKILLS`) kept by `keep_basic`, and linked it from `skill/lico/SKILL.md` so other Rust projects follow the slim `doc/` + unified `spec/` + impl-only `components/`/`src/` + per-component `tests/` + gitignored `private/` standard (M33-P82).

0.0.42: added `fleet_cli` (`lico session pause-all`, `lico session renew-all`, `lico session continue-stopped`, `lico fleet status|cancel`), `cli::USAGE` entries, and `skill/lico/SKILL.md` fleet row (M33-P75).

0.0.41: added `broadcast_cli` (`lico session broadcast TEXT|- [--folder-prefix PATH] [--include-disconnected]`), `cli::USAGE` entry, and `skill/lico/SKILL.md` broadcast row (M33-P74).

0.0.40: `skill/lico/SKILL.md` updated to reflect `agy_chrome` enabled by default (`--agy-chrome on|off`).

0.0.39: `settings --agy-chrome on|off` in `settings_cli` and `cli::USAGE`, plus `agy` `/browser` guidance in `skill/lico/SKILL.md` (M33-P68).

0.0.38: retired `lico bot ...` subcommands and `lico-bots` dependency, handled `lico find` text/JSON reply output inline in `cli.rs`, and made `session_ops_cli` refuse `lico session focus` when `LICO_SESSION` is set (`focus_allowed`) so agent sessions cannot steal the user's active GUI tab (M33-P67).

0.0.37: `report_cli`: `lico report [--period day|week|month|all] [--bucket YYYY-MM-DD] [--by all|manual|automatic] [--dir PATH] [--limit N] [--offset N] [--json]` (M33-P66).

0.0.36: `session_ops_cli`: `lico session archive` (`<ID|NAME|PREFIX|PROVIDER:CONV>` with `--unarchive`/`--force`), `lico session focus` (`<ID|NAME|PREFIX>`), and `lico session close` (`<ID|NAME|PREFIX>` with `--hide-tab`); `session_cli`: `--full` on `lico session send --conversation` (M33-P64).

0.0.35: `migrate_cli`: `lico session move` and `lico project migrate` commands and request builders (M33-P63).

0.0.34: the help of `session renew` says that agy that has background work goes on with it in a short context (M36-P08).

0.0.33: the help of `session renew` says that Claude goes on with its background work, and that that of Codex and agy ends (M36-P02).

0.0.32: `find --sort main|between|sub`, more than once if wanted (M33-P52).

0.0.31: `settings --claude-ai on|off` (M33-P58).

0.0.30: `settings --global-rules on|off` (M33-P49).

0.0.28: `account keys ID entries NAME`. The skill `lico` says how a picture is named in a card and where a key is renewed (M33-P29).

0.0.27: `account keys ID [allow|refuse NAME]`; `allow` is refused inside a session. The skill `lico` says what a session of an account finds in the keyring (M33-P28).

0.0.26: `skill list` ends with the skills on this computer that the asking session does not load, and `skill show` prints one; `browser own URL` is in the help, and the skill `lico` says how the sign-in page of a command-line tool is opened (M33-P27).

0.0.25: The skill `lico` says how the session of a project is opened, and that an offer to begin is a card (M33-P20).

0.0.24: `bare::window_asked(args, at_terminal)`: `lico gui` opens the window apart from a terminal, as `lico` does; `--verbose` (`-v`) stays in it (M33-P18).

0.0.23: `settings --go-on on|off` (M33-P17).

0.0.22: `settings --claude-chrome on|off`, and the skill `lico` says what "browser", `/browser` and `/claude-in-chrome` mean and which browser is for what (M33-P16).

0.0.21: `session send --wait` leaves out what the session sent to others, and the skill `lico` says who reads what an agent writes (M33-P14).

0.0.20: the skill says that no question window of a program reaches the person, and how to write a removal (M33-P13).

0.0.19: `bare`: what `lico` with nothing after it does (the window for a person at a terminal, the common commands for an agent or a script); `-h` is the short text, `help` the long one (M33-P12).

0.0.18: `lico session renew ID [PROGRAM]` goes on in a new session of another program (M33-P09).

0.0.17: the skill `lico` says that a choice of the person goes on the Dashboard, and how (M31-P15).

0.0.16: the skill `lico` says how an agent in a terminal tab is found, read and written to (M31-P13).

0.0.15: `lico wait file|change|process`: a command that ends when it happens; the kernel wakes it, and the host is not asked (M31-P10).

0.0.14: `lico session choose ID --ultracode on|off` (M31-P07y).

0.0.13: `lico session renew ID` (M31-P07v).
