# lico-local 0.0.13: the specification

**Purpose.** Run a model server on this machine as a session of its own: ask it over loopback (OpenAI or Ollama), keep the conversation in an owner-only record that survives a stop and a resume, run the tool loop with a limit on rounds, calls, time and answer size, fit the conversation to the model's window by whole turns and say so, send a key only when the server asks for one and never write it anywhere, and say in plain words how a turn ended. It owns no session, account, socket, log or keyring: whatever has to reach the person (a line, a tool, the end of a turn) goes through the port `Surface` that the host implements for one session.

The code is the host's `local` module (`M16-P06`), moved without a change of behaviour (M28-P06e). What changed is only where the host's things are reached: the session's lock, the log, the host's tools and the notices were named in the module (`Session`, `Shared`, `codex::note`, `transfer`, `calls`, `notify`, `mcp`, `ipc`, `tools`) and are now the six methods of `Surface`; the keyring, the command `lico local-key` and the downcast of the host's handles stayed in the host.

## Public API

| Name | Meaning |
|---|---|
| `Local::new(keys: Arc<dyn Keys>)` | The adapter, with the place the keys are kept. |
| `Local::accepts(Option<&Target>)` | `Ok` for a target with a model; `bad_request` for none or an empty model. |
| `Local::start(Arc<dyn Surface>) -> Result<Box<dyn Link>, &'static str>` | Starts the session's work (also after a restart or a resume): asks the surface to `begin`, opens the record, starts the thread that runs the turns and returns the `Link` the host keeps (`send_input`, `stop`, `purge`). |
| `trait Keys { fn get(&self, SocketAddr) -> Option<String> }` | The key stored for an endpoint, if any; the host reads it from the person's keyring, a test from memory. |
| `trait Surface: Send + Sync + 'static` | What the component asks of the host for one session. `begin() -> Result<Begin, &'static str>`; `turn_start()` marks active turn start; `used(fresh, again, out)` the tokens of one answer, when the server says them; `note(&str)` a line of the host (`[...]`); `agent_line(&str)` a line the model said; `tools(vision) -> Vec<ToolDef>` the tools offered now; `call(name, &Map, vision) -> Result<Answer, String>` runs a tool of the host; `finish(ok, &[String])` the end of a turn; `earlier(&[Message], &[Option<u64>])` what the record held at this start and when each message was said (none for a message whose line says no time), told once after the record was opened and never for a record that held nothing. |
| `Begin { target: Target, connect_addr: Option<SocketAddr>, record: RecordAt, cwd: Option<String> }` | The model server the person chose, an optional loopback tunnel socket to connect to instead of `target.addr`, where the record is kept, and an optional context working directory (`cwd`). |
| `enum RecordAt { File(PathBuf), Place(Box<dyn lico_convo::Store>) }` | A file of this computer, which the component opens and `purge` removes; or a place the host opened (M30-P01: the record of a session that works on another computer is kept in the home of that computer), which the host removes. |
| `enum Answer { Text(String), Blocks(Vec<AnswerBlock>) }` | What a tool of the host answered (`AnswerBlock::{Text, Image { mime, data }}`). |

`Target`, `Api` and `Link` are the types of the driver port (`lico-driver`). The public names are exactly the ones above.

## Invariants

- **I1** `start` with a surface whose `begin` refuses is that refusal and starts nothing; a record that cannot be opened (damaged, readable by others, not a regular file, full, held by another Lico, in a place that does not answer) is `bad_request` after one `note` that says which; a torn last line of the record is cut off and said (`note`) and the session starts; a thread that cannot start is `busy`.
- **I2** A message goes to a line of 1024, in its order: `busy` when it is full, `session_disconnected` after a stop. A stop cancels the open connection (the turn ends within about a second and ends in `[turn stopped]`) and ends the worker after the turn it is in; `purge` removes the record when it is a file of this computer (`RecordAt::File`) and leaves a place to the host.
- **I3** The record holds both sides of every round that finished; a stream that was cut by a stop or a failure leaves no half answer in it.
- **I4** The key is looked for only when `target.ssh_host` is `None` and after the server said it wants one (a `401` that says so), goes only into an `Authorization: Bearer` header, is wiped after the request, and is in no line, no `note`, no `finish` and no record. With no key stored on a local endpoint the line says `lico local-key set ADDRESS:PORT`; for a remote tunneled target the local keyring is never queried and the line explains that only keyless remote servers are supported over SSH.
- **I5** The conversation sent is fitted to the model's window by whole turns (the oldest first), each time the number of dropped turns grows it says so, and a message that cannot fit even alone is refused (`the window is N`); the window is the person's if chosen, else what Ollama (`/api/show`) or OpenAI (`/v1/models`) says of the model (asked once, best effort), else 8,192 tokens.
- **I6** A server that refuses the tools is asked again without them, the session says so and stays text only; a server that says it cannot call tools is never offered any.
- **I7** A tool call whose arguments are not a JSON object is refused without asking the host. A tool of the host that answers `{"status": "pending"}` ends the turn waiting (`[waiting for the person]`, `ok`) and the next message goes on; a refusal is told to the model in the host's words; an answer that is a picture or another block (`Answer::Blocks`) is refused with an explicit text-only warning on text-only models, and passed to the next round via `DoneWithImages` when vision is enabled.
- **I8** The end of a turn is told once, through `finish`, with `ok` true for a finished or waiting turn and false for every other end, and with the plain lines of `end_lines` (24 arms; the words are pinned by a test).
- **I9** The component speaks to the model only over loopback (`lico-llm-http`'s rule) and knows no address of the host.
- **I10** The system prompt grounds the session's authoritative `target.ssh_host` and `Begin::cwd` (or states plainly that no folder or shell is attached when `cwd` is `None`) and explicitly forbids fabricating paths, hostnames, or unseen screen/image contents.
- **I11** Streamed assistant text buffered without a trailing line break is flushed through `agent_line` before emitting `[tool <name>] <outcome>` so round-1 prose cannot stick to subsequent rounds.
- **I12** Each tool call emits `[tool <name>] <outcome>[ (<action>)]` followed by bounded `> args: ...` and `> result: ...` detail lines (`MAX_TOOL_DETAIL_BYTES = 2048`, `MAX_TOOL_RESULT_LINES = 20`) through `Surface::note` so folded transcript cards reveal arguments and results when expanded.

## Errors

None cross the boundary as a type: `start` answers with the host's own words (`bad_request`, `busy`), `send_input` with `busy` or `session_disconnected`; what goes wrong in a turn is a line told through `finish`.

## Dependencies

`lico-driver` (`Link`, `Target`, `Api`), `lico-convo` (the record), `lico-llm-http` (loopback client), `lico-llm-wire` (the formats of OpenAI and Ollama), `lico-toolloop` (the loop and its ports) and `serde_json`. Dev: `lico-llm-fake`. Nothing of the host. `external = []`: the tests start the fake server on loopback in the test process and no program.

## Versioning

A change of what is sent to a server, of the record format, of the words of an end line, of the limits or of what `Surface` is asked is a new version. The host pins `=0.0.10` (the path dependency and the receipt). 0.0.10 (M31-P07r): `interrupt` ends the turn that runs and the worker takes the next message; `stop` ends the session, as before. 0.0.9 (M30-P02): `Surface::earlier` is also given the times, and a record in a place (`RecordAt::Place`) is written with the time of each message (`lico_convo::Convo::append_at`); a record that is a file of this computer is written as before, without times.

## Tests

Unit tests (`src/tests.rs`, 6): the end lines for every kind of end and every kind of failure, the words for a record that cannot be opened, what `accepts` takes. The contract (`tests/contract.rs`, 13), through the public names and a `Surface` that records what the host would be told, against the fake server: the stream and the record and the request; a tool call, a refusal and a picture; a waiting tool and the next message; the key; a cut answer and a gone server; the stop, the record and the purge; the full queue and a second start on the same record; a record in a place (`tests/record_place.rs`, 3: the turns go into the place, a new start goes on with them, a purge leaves the place, a place that stops answering fails the turn in plain words and one that another holds does not start); a torn and a damaged record and a surface that refuses; a server with no tools; the window; an Ollama server; SSH/local cwd grounding in the system prompt. The host's side (the real log and state, the host's tools and cards, close, resume, purge) is the host's own hub tests, and the real executable is checked by the four system tests of `tests/system_tests.toml`.

## Changes

0.0.13: `Surface::used`: the tokens of one answer of the server, what is new in the prompt apart from what was sent before (M33-P21).

0.0.12: An input waits in a line of 1024 instead of 16 (M33-P19).

0.0.11: `Surface::turn_start` is given the request id of the input whose turn starts, so that the host knows which inputs wait no longer (M31-P07x).
