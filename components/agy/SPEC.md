# lico-agy 0.0.27: the specification

**Purpose.** Run `agy acp` (Antigravity's program) as a session: start it as the person with a minimal environment and never the flag that skips its permissions, speak the Agent Client Protocol to it in the order the protocol needs (nothing before `initialize` is answered, the conversation opened before the first prompt, the person's words sent into the turn that runs and other inputs queued behind it, a deadline for what must be answered), map what it says to plain transcript lines and approvals with a cap on every size, keep a queue of 1024, answer an approval once and never wider than that one request, switch the model and the effort, and end the process group with the conversation. It owns no session, account, registry, notice or tool: whatever has to reach the host goes through the port `Surface`, which the host implements for one session.

The code is the host's `agy` module (`M25`), moved without a change of behaviour (M28-P06g). What changed is only where the host's things are reached: the session, the account, the tools, the note of the place, the registry and the notices are behind `Surface`, and the effects of a turn are given to the host in one call (`Surface::apply`) so that it applies them under one lock of its session, in order, as it did. One thing had to be made explicit: the version of the program that `initialize` carries (`clientInfo.version`) was `env!("CARGO_PKG_VERSION")` of the host; inside a component that would be the version of the component, so the host gives it (`Begin::client_version`) and a contract test pins it.

## Public API

| Name | Meaning |
|---|---|
| `Agy::new(program, args)` | The adapter: the program, and the arguments the host was given for it (`--agy-arg`); `acp --disable-telemetry` always follows them. |
| `Agy::accepts(Option<&Target>)` | `Ok` for no target; `option_unavailable` for any (the model is the program's own). |
| `Agy::start(Arc<dyn Surface>) -> Result<Box<dyn Link>, &'static str>` | Asks `begin`, starts the process, asks `attach`, starts the threads and returns the handle the driver port gives the host. |
| `Agy::take_over(Arc<dyn Surface>, pid, &said, home, input, output) -> Result<Box<dyn Link>, &'static str>` | The program `pid`, which another build of the host started, goes on: `said` is what `Link::hand_over` gave there, with the two pipes of the program; `home` is the home of its account, for a build that did not say it (none: not known). |
| `trait Surface: Send + Sync` | The host's side, for one session: `begin() -> Result<Begin, &str>`, `attach(pid) -> bool`, `note() -> Option<String>`, `apply(&Wire, pid, heard, Vec<Effect>) -> Applied`, `ended(pid)`. |
| `struct Begin { workspace, stored, home, bus, gh_config, tmp_dir, servers, session, client_version }` | What a start needs: the folder, the conversation to bring back, the home of the account (none: the person's own places), the bus and private `gh` configuration folder for an account session (none: not passed), an optional per-session temporary directory (`TMPDIR`, and `TEMP`/`TMP` on Windows), the MCP servers the program is given, the id of the session (the program is told it as `LICO_SESSION`), the version of the program that speaks. |
| `struct Applied { fatal, answers, lead }` | What the host did with a batch: whether the connection cannot go on, the answers (`true` allows, `false` refuses) to the requests of the program that it decided at once, and after `Effect::Shortened` the words the conversation goes on with, before all that waits, under a request id of their own. |
| `struct Wire` | `send(&Value)` (a line for the program), `turn_ended()` (one input less is taken and not answered), `taken(request_id)` (the program has begun on an input, or never will: `Link::has` does not name it any more), `ask(number, request_id)` (an approval put to the person under this number), `forget_asked()`. |
| `enum Effect` | `Send(Value)`, `Rec(Rec)`, `Submitted(id)`, `Observed(id)`, `Failed(id)`, `Session(id)`, `Model(name)`, `Usage { input, again, output }` (what the turn has used so far, as the program counts it; `again` is the part of `input` that came from the cache), `Fill { used, size }` (0.0.4, M31-P07f: how full the conversation is, as the program says it), `Turn { ok, more }`, `Approval(Approval)`, `Offer(Offered)`, `Chosen { token, what, value, result }`, `Fatal`: what the conversation decided; the host applies them in order. |
| `enum Rec { Agent { raw, text }, Note(text) }`, `struct Approval { request_id, prompt, options, tool, command, cut }`, `struct Opt { option_id, kind, name }` | The words of the transcript and the request for a permission (`cut` is true when the line reader truncated an oversized payload string). |
| `SERVER = "lico"` | The name of the one MCP server the host gives the program; the program shows a tool as `mcp_<server>_<tool>`. |
| `testing::{map_stream, Mapped, Answered, answer, loose, Loose}` | Only with the feature `testing`: the mapping of a whole recorded stream and the answer to an approval, for the host's test that holds the mapping to the files the reference is held to; and a `Wire` that is joined to no process (`loose(pending)`, with the lines it was given, the count of inputs taken and the numbers asked), for the host's tests of what it does with a batch of effects. |

The public names are exactly the ones above.

## Invariants

- **I1** The program runs with `env_clear` and these names only: `PATH`, `LANG`, `HOME` and the four `XDG_*` of the person when the session has no account; `PATH`, `LANG`, the account's `HOME` and `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` when it has one (keeping isolated account OAuth tokens strictly in the account's private home instead of the host OS keyring or `key_door`); plus `TMPDIR` (and `TEMP`/`TMP` on Windows) when `Begin::tmp_dir` is given. No variable of the host reaches it. The arguments end with `acp --disable-telemetry`; the flag that skips its permissions is never passed.
- **I2** Nothing is sent before `initialize` is answered; the conversation is opened (`session/new`, or `session/resume` and `session/load` for a stored one) before the first prompt; an input that joins (`Conn::join`) is sent into the turn that runs as soon as the prompt before was taken up and no permission waits, at most two prompts are open, and any other input waits for the end of the turn; words the program refuses to take into its turn are kept and sent again; the request of `initialize` and of the opening have a deadline (20 s, 60 s) and a switch is taken only by an open, idle conversation.
- **I3** An approval is answered once and only as wide as that one request: allow means the one-shot yes of that request, a request whose id or options were cut is refused at once while payload-string truncation carries `cut: true` so manual confirmation refuses it and `auto` mode can allow it, at most 8 wait at once (the next is cancelled), and a request the turn left unanswered is over with the turn.
- **I4** A message of the person goes to a line of 1024 inputs taken and not yet answered, each handed over in its order when the program can take it (`busy` for the next, `session_disconnected` after the end); an input that was written to the program and not answered is not failed and never sent a second time, and one that was never written is failed.
- **I5** What the program says is untrusted display data: a line is capped (4,096 bytes a record, 200 a prompt, 8 options, 256 tool calls followed), plain (no control characters), and a line over 1 MiB is cut where it is a long string and said with its size where it is not (`[line N omitted]`).
- **I6** A refusal of the start is the host's own (`begin`) or `busy` (the program cannot start, its pipes are not there, or the session was deleted while it started: `attach` is false); the process of a refused start is killed and reaped, and the surface is let go.
- **I7** The process group is killed when the output ends, whoever ended it; `Surface::ended(pid)` is called once, after the last effects were applied and the process was reaped; the surface is let go with the actor, so what the host put in it (the key of a tool) ends with the process.
- **I8** `clientInfo.version` of `initialize` is `Begin::client_version`.
- **I9** A conversation is taken for shortened only when a step `CHECKPOINT` was written into its transcript after `/compact` was sent; the end of that prompt, an older step and the word in somebody's text are no sign. Where the transcript cannot be read `Link::shorten` asks nothing of the program (`option_unavailable`), and a `/compact` of the person ends with `Effect::NotCompacted { blind: true }`. A question of the program never gets a `/compact` as its answer. No word but the person's answers one: not a word of the host, and not what was written before it was asked (`Link::no_answers`).
- **I10** After the sign of a `/compact` of the person the turn takes words again, whether its prompt is answered or not. A `/compact` that failed is not forgotten: the program tries it again with its next question to the model and says nothing, so the transcript is looked at until another one goes out, and the sign is told whenever it comes. What the program says to a `/compact` of the host with no turn open, and the line that says that it failed, are records and no answer to anybody.

## Errors

None cross the boundary as a type: `start` and the `Link` methods answer with the host's own words (`busy`, `session_disconnected`, `unknown_approval`, the error of `begin`).

## Dependencies

`lico-driver` (`Link`, `Target`), `lico-text` (the line reader, the record of a line, the clips), `lico-offered` (what the program offers for its model and effort), `lico-agy-store` (`NOTE_URI`), `lico-util` (the shape of a conversation id), `lico-procs` (the one thread that spawns every provider), `serde_json`. The contract tests start a shell script as the program: `external = ["sh", "cat"]`; no real `agy`, no sign-in. Nothing of the host.

## Versioning

0.0.8 (M31-P07u): `Conn::join`, `Effect::Joined`: words go into the turn that runs. Before, every input waited for its end, which for an agent that waits for its swarm is hours. Measured with agy 1.6.4 and a stand-in model.

0.0.7 (M31-P07t): the call that opens a conversation asks the program to show the tools of the host's server to its model at once (`_meta.antigravity.eagerMcpServers`); without it agy 1.6.4 shows only `call_mcp_tool`.

0.0.6 (M31-P07r): `Conn::interrupt` ends the turn that runs with `session/cancel`, and answers every permission that is open with `cancelled`; the inputs that wait go on.

A change of what is sent to the program (a request, its order, its `clientInfo`), of the words of a transcript line or an approval, of a cap, of the environment the program gets, or of what `Surface` is asked is a new version. The host pins `=0.0.3` (the path dependency and the receipt). 0.0.3: the effect `Usage` (M31-P07d). The version of the protocol the host speaks (`PROTOCOL = 1`) is pinned by `src/host/adapters/agy/capabilities.json` and the drift check, not here. 0.0.5 (M31-P07q): a line of what the agent says is recorded whole up to 64 KiB (it was cut at 4 KiB); the other records keep `MAX_RECORD`.

## Tests

Unit tests (`src/tests.rs` and `src/tests/`, 77): the mapping (bounds, records, approvals, answers), the order of the conversation without a process, the deadlines (20 s and 60 s), the note and the servers of a conversation, the environment of the program and the queue of the handle, and an id the program uses again in a later turn. The contract (`tests/contract.rs`, 20; and `tests/between.rs`, 1: the sign of a `/compact` that is written between two builds of the host): a shell script as the program and a recording surface as the host: the order of the start and the version, the arguments and the folder of the program, the note with the first prompt only, a turn in order, an approval put to the person and answered once, an approval decided at once, a request that the reader cut refused, a switch, the queue of 16 and a full queue that uses up nothing, a refused start, the end of the output (what was said and not ended, the inputs that never reached the program, a switch nobody answered), the stop of the handle, the environment, a line too long (held and cut, and one that is no whole message). What the host does with a batch of effects (the log, the state, the approvals, the key of the tool, the process that becomes the session's, the Port, one real round through the component with a shell script) and the mapping against the three files the reference is held to are tests of the host (13).

## Changes

0.0.27: added `Effect::SwarmRests(bool)` with a 2 s settle timer (`SWARM_REST_SETTLE`) for open swarm/helper turns with zero unfinished tool calls, persisted `settled_rest` across hand-over (defaulting to `false` for older builds), and paced `say_rest` queue promotion to at most `MAX_REST_PROMOTE` (4) non-`/compact` items per rest cycle (M33-P99).

0.0.26: account-bound `agy` invocations (`agy acp` and `agy usage --json`) now set `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` so OAuth tokens stay strictly in the account's isolated `$HOME/.gemini/antigravity-cli/antigravity-oauth-token` instead of touching the host OS keyring or failing against a scoped read-only `key_door` `DBUS_SESSION_BUS_ADDRESS`; own-home sessions without an account keep native keyring behaviour unchanged.

0.0.25: raised `MAX_LINE` from 256 KiB to 1 MiB and added `Approval::cut`; permission requests whose payload strings were truncated (with intact `request_id` and `options`) now emit `Effect::Approval` with `cut: true` instead of being silently rejected in `map.rs`, allowing `auto` mode sessions to auto-allow large `write_file` requests while manual confirmation (`default` mode) still refuses truncated requests with an explicit diagnostic note.

0.0.24: a conversation is made short in the program that runs (`Link::shorten`): `/compact` with one line goes alone, into the turn that is open too, and only a new step `CHECKPOINT` in the transcript of the conversation says that it was done; the words of the host follow at once (`Applied::lead`), before all that waits. `Effect::{Shortened, NotCompacted, Unsent, Passed}`; `Effect::Compacted` comes only with that sign, also for a `/compact` of the person. While a permission or a question of the program is open none is sent. `Link::stand` says what would end with the program (its open calls, helpers, a goal), `Link::has` which inputs it has not begun on (`Wire::taken`). With no turn open the model may think 60 s before it says its line after the summary, and be silent for 3 s in it, before its prompt is taken for a turn that goes on. `Link::no_answers`: what waited is no answer to a question. What agy says to the host's own `/compact` is a note that begins with `[after the summary]`, and its error to it is a note too: neither is an answer to anybody, and no hand-over tells them. `Agy::take_over` takes the home of the account. A conversation that went over from a build of the host before this one counts as holding something, and can be made short (M36-P08).

0.0.23: `Effect::Open`: the conversation is open, a new one or an earlier one. Only then is a program that was started taken for one that is there (M36-P01).

0.0.22: what 0.0.19 brought for Windows and what 0.0.21 brought are in one program (M34).

0.0.21: an input that waits for the end of the turn goes into it when the agent only waits for its own work (`Effect::Rests`), in its order; `/compact` still waits for the end (M33-P47).

0.0.20: The last line of an answer is a record as soon as the program counted the answer (`usage_update`), also when it has no newline. It was held back to the end of the turn, which stays open while a call runs, and stood below the next words of the person (M33-P45).

0.0.19: `Begin::tmp_dir`: an optional per-session temporary directory passed as `TMPDIR` (and `TEMP`/`TMP` on Windows) for both own-home and account sessions (M34-P06).

0.0.18: `Begin::gh_config`: a private `gh` configuration folder that the program is given in the home of an account when its account is allowed a `gh:*` entry of the keyring; without a home it is not used (M33-P33).

0.0.17: `Begin::bus`: the address of a bus that the program is given in the home of an account; without a home it is not used (M33-P28).

0.0.16: `Approval` names the tool and the line of the shell (`CommandLine` of agy 1.6.4 or `command`), and `only_reads(line, folder)` says whether every program of a line is known to read only that folder: a list of what reads, so whatever is not on it is asked (M33-P22).

0.0.15: `Effect::Usage` says apart what came from the cache (M33-P21).

0.0.14: An input waits in a line of 1024 instead of 16; before, messages of other sessions filled the line and the person was refused. A picture goes to the program as an image block before the words, into the turn that runs (`Conn::join` with `pictures`, `Link::takes_images`), waits and goes over to another build of the host with them, and is let go when the program took it up; a program that says no `promptCapabilities.image` is told that one came (M33-P19).

0.0.13: `Agy::usage` asks the program for its limits with `agy usage --json`, which is no turn; `Effect::Rests` names the calls that run on, each with its title (M31-P16).

0.0.12: `Agy::take_over` and `Link::hand_over`: a program goes on through a change of the host's build, with its turn, its approvals and the inputs that wait; `Surface::said` is what the host's side needs again (M31-P12).

0.0.11: `Effect::Rests`: the agent said its words and only its calls run on; a full map of calls drops the finished ones first (M31-P10).

0.0.10: `Effect::Commands`: the commands the program names (M31-P07y).

0.0.9: `Effect::Compacted`: a `/compact` has ended (M31-P07v).
