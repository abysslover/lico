# M25-P40 Plan: The Tool `bot` For agy, So That An agy Session Of The Bots Place Can Pin Itself After A Yes As Claude Does

- Status: done (2026-12-01; local, not pushed; approved by the second half of the owner's answer A to the dashboard card OD-184: "then build in its own phase whatever the program accepts (the tool bot, a start note, or both)"; the start note was P39, this is the tool; the branch prefix `phase/M25-P40-` is taken from that answer)
- Version: 1.1.0 (this document's own version; the product rises by one patch at the end of this phase: 0.9.26; the librarian P28c and the moving of a Bot with its folder P28d follow it)
- Branch: `phase/M25-P40-agy-tool-bot` from `2264d1f` (the tip of M25-P39; local, nothing is pushed or merged without the owner's word)
- Approved: OD-184, answer A (2026-12-01 21:08); the card stays open until this phase is done, because the answer authorized both halves
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P39](20261201_06_M25-P39_agy_knows_its_place_plan.md) (an agy session is told where it is; the note says "you have no way to pin yourself" and names no tool, because agy had none)

## What is wanted

An agy session of the Bots place, asked "where are you in Lico?", answers "in the Bots place, shall I pin it?" (P39 did that), and when the person says yes it **pins itself**, as a Claude session does with `mcp__lico__bot(action="pin")`: the session moves into the folder the person is in after the turn and becomes a pinned Bot. A pinned agy Bot can let itself go the same way after the person says so.

## What the real program was measured to do (P39, the plan of that phase has the table)

A stdio MCP server given in `session/new` `mcpServers` (`{name, command (absolute), args, env: []}`) is started by agy; agy asks `server/discover` first (our tool server already answers `-32601` to it), then `initialize`, `notifications/initialized`, `tools/list`, `notifications/roots/list_changed`, and calls the tool with `tools/call`; the tool is shown as `mcp_<server>_<tool>`, its call has the kind `other`, and **no permission request is made**. That last fact decides the scope: whatever the server offers, agy may call at once, so the server offers `bot` and nothing else.

**Measured again for this phase, free (no prompt was sent, nothing billed; `agy` 1.5.21, one new throwaway conversation with no turn, `58ad74ea-7ba5-4e85-9a44-66677bd73230`, three starts of the program, the logging server of the P39 measure, a probe written for the occasion and kept in the scratchpad)**: the program starts the stdio server it is given and asks it `server/discover`, `initialize`, `notifications/initialized` and `tools/list` **during the open call itself, before any prompt**, at `session/new`, at `session/load` (in another folder, as after a pin) and at `session/resume`. So the server is there for a conversation that is loaded again after a pin or an unpin, not only for a new one.

**Still not measured, so not claimed**: whether the model of a loaded conversation calls the tool (that needs a prompt, so a billed turn; it was measured to call it in a new one), whether the program passes `env` entries to the server (the measure gave `env: []`; the design does not depend on `env`: the key is in a file whose path is an argument), and the real program with this relay (the doubles follow the measured sequence).

## Decisions

- **D1 The stdio server is the executable itself, in a hidden role: `lico mcp-stdio FILE`** (like `lico xjob`; no usage text names it). It reads the file the host wrote for it, passes every line of its standard input to the host's tool server as one HTTP request, and writes the answer as one line. It adds nothing, removes nothing and holds nothing open; what tools exist, and for whom, is the host's. A notification (HTTP 202) writes nothing; a refusal or an unreachable host writes a JSON-RPC error with the id of the request, so that agy does not wait for an answer that never comes.
- **D2 The file is the one a Claude session already gets** (`tools::write_config`: the loopback address and `Authorization: Bearer key.secret`, mode 0600, in the owner-only folder of the host). The relay accepts only an address of the shape `http://127.0.0.1:PORT/mcp`, so a file cannot make it talk to anything but the host's loopback tool server. The key and the secret are in no argument, environment or log; only the path is an argument.
- **D3 The key is bot-only.** A key made for agy has a scope: `tools/list` shows `bot` and nothing else, `tools/call` of any other name is an unknown tool, `initialize` carries a short text of its own (the shared text talks of `send` and `create`, which agy does not have). The decision is the host's and is made for each request from the key, so a relay that is changed or replaced cannot widen it. A bot-only key does not count as "the program is on the tool connection" (`tools::works`), which makes the host send the notices to `read_handoff`.
- **D4 The file stays while the key lives**, not until the first `initialize` as a Claude config does: agy starts the server itself and may start it again, and a second start needs the file. It goes when the key ends: the process ends, the session is closed or deleted, a newer key replaces it, or the host starts or stops. (The key is useful only against the bot-only scope of this one session, on the loopback, and the file is mode 0600 in a mode 0700 folder.)
- **D5 Only a session that is offered the tool at the start gets the server in `mcpServers`**: a session in the Bots place or a pinned Bot (`offers_the_bot_tool`), the same rule that decides the list. A session of agy in a folder that is no Bot's gets `mcpServers: []` as before. A pin or an unpin moves the session and starts the program again, so the next start decides again. The server is also left out when the executable is not at its path any more (it was replaced while the host runs) or the key cannot be made; the start goes on without the tool and the note then does not name it.
- **D6 The note names the tool only when it was set up for this start**: `mcp_lico_bot` (the shape `mcp_<server>_<tool>` that was measured), with the same words as Claude's note about checking with the tool, asking the person and pinning after a yes, and the line that it replaces any earlier note. Without the tool the note is the one of P39.
- **D7 The key ends with the process**: released where the actor ends and where a start fails after the key was made; `tools::forget` of a session already ends the keys of a closed or deleted one.

## What the owner will be able to do

Open an agy session of the Bots place (the robot, the agy picture), ask "너는 지금 lico 어디에 있지?"; it answers that it is in the Bots place and asks whether to pin it; say yes (and open a folder on the left first); the session moves into the folder after the turn, the tab becomes the first of the pinned Bots. Ask again and it says it is the pinned Bot of the folder; say "let go" and it unpins itself.

## Changes

- `mcp_stdio.rs` (new, a leaf): the relay (`run`, `exchange`, the file reader, a bounded line reader, a small HTTP client); `unified.rs` gets the module and the hidden role.
- `mcp.rs`: `handle_scoped` (`handle_with` is `handle_scoped` with the full scope), the bot-only list and call rule, the short `initialize` text.
- `tools.rs`: `Key.bot_only`, `issue_bot_only`, `is_bot_only` (an unknown key counts as bot-only, so a key that vanished between two checks is never widened), `works` ignores bot-only keys, the file of a bot-only key stays until release, the scope is read for each request in `serve_one`; `offers_the_bot_tool` is shared with `agy`.
- `agy/mod.rs` and `agy/conn.rs`: the server entry made at the start (D5), `Conn::set_servers` puts it into the params of `session/new`, `session/load` and `session/resume`, the key is released with the process, `give_note` knows whether the tool was set up. `bots.rs`: the note with the tool for agy.
- `src/host/adapters/agy/simulator.py`: the double starts the servers it was given and calls a tool when the prompt asks it to (`tool:{...}`), as the real program was measured to.
- Tests: Rust for the relay, the scope, the table, the params and the note; Python host tests through the real host with the doubles (`tests/test_agy_bot_tool.py`): the Bots place gets the server and its call says "bots", a pin through the tool moves the session after the turn and the next start has a new key, a session in a folder gets none, a direct request with the bot-only key sees only `bot` and cannot call another tool, the key and the file end with the process.
- The guide, `CHANGELOG.md` and the version `0.9.26`.

## Steps

1. [x] the relay and its tests;
2. [x] the scope in `mcp.rs` and `tools.rs`, with tests;
3. [x] the server entry at the start of agy, the params, the release, the note with the tool;
4. [x] the double and the host tests through the real host;
5. [x] mutation checks of the rules;
6. [x] the guide, the CHANGELOG, the version, the changed-files suite, the commit, `~/bin/lico` rebuilt.

## Not changed, said to the owner

- **The real program with the relay is not tried**: the doubles follow the measured sequence, and the free probe above showed that the real agy starts a server it is given at `session/new`, `session/load` and `session/resume` and lists its tools; but a call of the tool by the real model through `lico mcp-stdio`, and above all in a conversation that was loaded again after a pin, is the owner's own try (G3), or one more tiny real turn on the owner's word.
- The start note of the program (`_meta.antigravity.systemPrompt.append`, shape unknown) is still not used.
- A session of agy in a folder that is no Bot's has no tool and is told nothing (P39).
- The permission of the program is not used for this tool: the program asks none for an MCP tool, which was measured; the scope of the key is what limits it.

## Report

**Done on 2026-12-01 as `lico 0.9.26`, local, not pushed** (the commit is the one whose message begins `feat(M25-P40)`).

### What was built

- `mcp_stdio.rs` (new, 184 lines) with its tests: the relay, `lico mcp-stdio FILE`, a hidden role of the executable (`unified.rs`). One request for each line of the program, one line for each answer; a notification writes nothing; a refused or unanswered request gets an error with its own id (code -32000, never the credential); a line over 128 KiB is dropped with an error and the next is read; an unfinished last line and a blank line are no requests; the relay ends when the program closes its input or can no longer be written to.
- `mcp.rs`: `Reach` (`Whole`, `BotOnly`), `handle_scoped` (the entry of the host's server; `handle_with` is a test wrapper with the whole scope), the bot-only list, the unknown-tool rule for any other name, the short `initialize` text, and the alias `Run` for the closure type of a tool (clippy now says `type_complexity` once in `mcp.rs`, for the older `handle` of the tests, where it said it twice).
- `tools.rs`: `Key.bot_only`, `Table::issue_bot_only`, `Table::limited` (an unknown credential counts as limited), the early return of `begin` for a bot-only key (the file stays, and the key is never "on the connection"), `issue_bot_only`, the reach read for each request in `serve_one`, and `offers_the_bot_tool_to` (below).
- `agy/mod.rs` and `agy/conn.rs`: `bot_server` makes the key and the entry of the server, `ToolKey` releases the key where the start ends (a refusal on the way or the end of the process), `Conn::set_servers` puts the entry into the open call of `session/new`, `session/load` and `session/resume`, and `give_note` names `mcp_lico_bot` only when this start was given the tool. `bots.rs`: the four words of the note, and `Pinning`.
- `src/host/adapters/agy/simulator.py`: the double starts the servers it is given and calls a tool when the prompt says `tool:{...}`, in the order that was measured.

### What the plan did not foresee (found by running it)

- **The program is started before its session is in the registry.** The first version asked the registry whether the session was in the Bots place, found nothing, and gave every new session `mcpServers: []`. The host test through the real host showed it at once; the rule now asks about the session in hand (`offers_the_bot_tool_to(shared, session, folder)`).
- **A Bot made by `bot.pin` of a folder is written after its program started** (the same lesson as P39, for the tool now). `bots::Pinning` marks the folder while its pin is made, so that the first start of that session is offered the tool too; it is a guard that ends where the pin ends, and a folder is named whole, not by its beginning.
- The plan said an unknown key counts as bot-only; the code calls the check `limited` and keeps that fail-safe.

### Measured

- Free, with the real program, no prompt, nothing billed (above): the server is started and asked for its tools at `session/new`, `session/load` and `session/resume`, during the open call. The throwaway conversation `58ad74ea-7ba5-4e85-9a44-66677bd73230` has no turn and stays in the program's list.
- Not measured, so not claimed: a call of the tool by the real model through the real relay (above all in a conversation loaded again after a pin), `env` entries, the start note of the program.

### Tests, and what each pins

- Rust, 20 new: the relay (11: the file taken only when it names the loopback server and a credential of the usual shape; the wrong words; a request goes as written with the credential and the answer comes back as one line; a notification writes nothing and a refusal has the request's id and never the credential; a host that is not there or says nothing or says what is not JSON; a line over the limit; a blank line and an unfinished last line are never sent; the end of the relay; the answer cut at the length it says; only a number or a string is an id), the scope (3: list, call, `initialize`), the keys (2: limited, the file stays, never on the connection; the end of the process, of the session and of the host), `bots` (2: the pin that is being made, the note with the tool), the open call (2).
- Python host tests with the double through the real host, 9 (`tests/test_agy_bot_tool.py`), and `tests/test_agy_place_note.py` now says the relation "the note names the tool exactly when the start was given it".
- **30 mutants of the rules, all caught** (the driver was `mutate_p40.py` in the scratchpad): the scope of the key (whole for every key, a folder session given the server, the unlimited unknown key, the file removed at the first `initialize`, a limited key that is not limited, the shared `initialize` text), the wiring (the executable not checked, the key that does not end, the note that always names the tool, the registry instead of the session in hand, the open call with no server, the role missing), the relay (a notification that writes, an error with no id, no answer for a refused request, the credential in the error, any credential taken, port 0 taken, the length ignored, the limit off by one, an unfinished line taken, a blank line sent, the relay that goes on when the program is gone) and the pin guard (not made, forced false, not removed, matched by its beginning). **Three survived the first tests** and each showed a test that promised more than it pinned: the blank-line test used a port with no listener, so a sent blank line looked the same as one not sent; the "program is gone" test could not see whether the relay went on reading; and the assertion that a folder is named whole came after the pin had ended, so it was true of anything. Each test was made to pin its relation (a listener that counts what it is sent, the position of the input after the relay ended, the assertion while the pin lasts) and the three were caught.

### The suite and the lint

- The changed-files suite (the change of the version selects the whole binary's tests): **795 tests in 174 files passed in 273.6 s, at a peak of 998.5 MiB.** That is over the owner's 180 s figure and is said so. The first run was cut by the 300 s hook limit at 131.5 s of its test clock: the cold release build took 89.0 s and about 80 s more went before its first test line, which the rerun did not need. The four files that were in flight when it was cut show FAIL in that log and are not failures (the same files passed in the rerun). The same command was run again by hand with the builds made, and it passed. Nothing was raised or bypassed.
- clippy shows the six errors that were there before (`gui/editor/app.rs` five, `llm/net.rs` one); the warnings left in the files this phase touched are the ones that were there before it.
- The clean-clone acceptance run is due (the Cargo files changed) and waits for the owner's word.

### Not changed, said to the owner

As above: the real model with the real relay is the owner's own try (G3), or one more tiny real turn on the owner's word, which is a card on the dashboard.
