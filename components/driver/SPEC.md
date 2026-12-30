# lico-driver 0.0.9: the specification

**Purpose.** Let a kind of session that is not a provider program (today: `local`, a model server on this machine; and `agy`) plug into the hubs of the host, and let an adapter (the terminal, the browser, the decision board) serve operations besides its sessions, through registries the hubs ask, so that the hubs name neither the driver nor the adapter, and so that the port names nothing of the program: the host's own types cross it as type-erased handles that the one who knows them downcasts. It owns three process-wide lists (the drivers by kind, the adapters' operations, the ports the host listens on) and the two small value types a local session needs (`Target`, `Api`). It runs nothing, starts no thread, reads no file.

The code is the host's `driver` module (`M16-P06`, `M17-P06`), moved without a change of behaviour (M28-P06c): every name of the module is public, as it was. The one test that scanned the module's own source for paths into other modules became a test of the manifest, because in a crate the dependency line is the fence (see Tests).

## Public API

| Name | Meaning |
|---|---|
| `Opaque` | `Arc<dyn Any + Send + Sync>`: the host's `Arc<Shared>` and `Arc<Mutex<Session>>`, type-erased. |
| `Api` (`OpenAi`, `Ollama`), `Api::word()` | The wire format of a model server and its lower-case name (`openai`, `ollama`). |
| `Target` | Loopback address, `Api`, model name, `context_tokens`, optional `ssh_host`, `pane_host` (`PaneHost`), optional `vision`, `effort`, `enable_thinking`, and `response_format` (`Target::simple` provides defaults). |
| `PaneHost`, `InputImage`, `parse_pane_host`, `parse_response_format` | Terminal host routing (`Auto`/`Local`/`Ssh`), image attachment carrier, and parsers. |
| `trait Link` | What a session of a driver kind holds while it is alive: `send_input(request_id, text)`, `join_input(request_id, text)` (`send_input`), `stop()`, `purge()`; defaults: `takes_images()` (`false`), `send_input_with_images` (refuses non-empty images), `alive()` (`true`), `answer(approval_id, allow)` (`Err("unknown_approval")`), `choose(token, what, value)` (`Err("option_unavailable")`). |
| `trait Driver` | `kind()`, `accepts(Option<&Target>)`, `start(&Opaque, &Opaque) -> Result<Box<dyn Link>, &'static str>`, `takes_folder()` (false), and `accepts_cwd()` (false). |
| `Stand { holds, runs, asks, not_shortened }`, `Told` | What a program that runs holds and waits for (`Link::stand`; default: nothing): something would end with it, work was seen to begin and not to end beside its turn, a question of it is open, its conversation could not be shortened when that was tried last. `Link::has` names the inputs its program has not begun on (default: none); `Link::shorten(Told)` has the conversation made short in the program that runs, and `Told` hears whether it was (default: `option_unavailable`); `Link::no_answers` names inputs that were written before its program asked something and are no answer to it (default: nothing is done) (M36-P08). |
| `Given { said, input, output }`, `HandOver` | What the next build of the host needs to go on with a program that runs (`Link::hand_over` gives the work that makes it, `Driver::take_over` is the other side), and the numbers of its two pipes. None: the program is ended and started again. |
| `register(Arc<dyn Driver>)`, `get(kind)` | The driver of a kind; a second registration of a kind replaces the first. |
| `trait Ops` | `names()`, `valid(op, request)`, `call(shared, op, request)`, `stop()`: the operations an adapter serves besides its sessions. |
| `register_ops(Arc<dyn Ops>)`, `ops_valid(op, request)`, `ops_call(shared, op, request)`, `stop_all()` | An adapter is registered; a request whose name an adapter lists is asked of it (`Some(valid)`, `Some(reply)`; `None` when none serves the name), for the socket and for `POST /v1` alike; the host's stop tells every adapter. |
| `ops_served(op)`, `hand_over_all(until)`, `take_over_all(&said)` | Whether an adapter serves `op`; what every adapter says for the next build with the descriptors that stay open, and its other side, by the first name of each. |
| `note_listening(port)`, `listening()` | The host tells the port which TCP port its loopback door listens on; an adapter that lets a page reach loopback must never let it reach these. |
| `parse_endpoint(text)`, `parse_api(text)` | `ADDRESS:PORT` with a loopback address and a port from 1 to 65535 (else none); `openai` or `ollama` (else none). |
| `local_kind(kind)` | Whether `kind` is one the driver of a model server is registered under: `local`, or a name that begins with `local-` (a test registers its own under such a name). No other kind takes a `Target`. The hubs ask the port, never the adapter (0.0.5, M30-P08). |

The public names are exactly these. `serving` and the three lists (`DRIVERS`, `OPS`, `LISTENING`) are private.

## Invariants

- **I1** The port names nothing of the program: the only crate it takes is `serde_json`; a driver and an adapter are written outside it and see the host through `Opaque` only.
- **I2** One driver per kind: a second registration of a kind replaces the first. A kind nobody registered, the provider kinds included, is not found.
- **I3** One adapter per operation name: a registration that lists a name already served replaces the whole earlier adapter, with every name it listed, not only the one that was taken. An adapter that shares no name is not touched.
- **I4** The handles are the host's own: `start` and `call` get the same allocations the host passed, not copies.
- **I5** No lock of the port is held while a driver or an adapter runs: `get` and `serving` clone the `Arc` and let go, and `stop_all` copies the list first, so an adapter may register another (or take its time) when it is told. An adapter registered during `stop_all` is not told in that round.
- **I6** The defaults are the older kinds' behaviour: a driver takes no folder and accepts no separate `cwd`, a link is alive, has no approval to answer and no choice to offer.
- **I7** `listening` lists a port once, in the order it was first noted, and returns a copy.
- **I8** An endpoint is loopback only: `localhost`, `0.0.0.0`, any other host, port 0, a port over 65535, text with a space or with a character that is not ASCII, and text over 64 bytes are none.

## Errors

None cross the boundary as a type: a driver's and an adapter's failures are `&'static str` codes of the protocol, handed back unchanged. The three lists are behind a mutex that panics on a poisoned lock, as before (a driver that panics while the lock is held is a programming error; the port never holds it while a driver runs, I5).

## Dependencies

`serde_json` (the request and reply of an adapter's operation are JSON maps). Nothing of the host. `external = []`.

## Versioning

A change of a trait (a method added without a default, a changed signature), of the rule that replaces a registration, of the defaults, or of what counts as an endpoint is a new version. Adding a name is a patch (0.0.9, M36-P08: `Stand`, `Told`, `Link::stand`, `Link::has`, `Link::shorten`, `Link::no_answers`; 0.0.8, M31-P12: `Given`, `HandOver`, `Link::hand_over`, `Driver::take_over`, `Ops::hand_over`, `Ops::take_over`, `ops_served`, `hand_over_all`, `take_over_all`, by which what runs goes on in another build of the host; the default hands nothing over; 0.0.7, M31-P07u: `Link::join_input`, an input that is to reach the program also while a turn runs; default: `send_input`; 0.0.6, M31-P07r: `Link::interrupt`, which ends the turn that runs; default: `option_unavailable`) (0.0.5, M30-P08: `local_kind`, which the hubs asked of the adapter by name before). The host, the window and the executable pin `=0.0.3` (the path dependency and the receipt).

## Tests

Unit tests (`src/tests.rs`, 5: the four moved with the code (registration, the defaults, the endpoint table, and the manifest as the fence of I1) and the kinds of the model server driver, M30-P08) and the contract (`tests/`, one file per list because each list is the process's: `drivers.rs` 5, `ops.rs` 4, `listening.rs` 1, `parse.rs` 2): a kind is found, replaced and not found; the handles reach `start` and `call` unchanged; what an adapter says of validity and the code it fails with come back unchanged; a registration replaces the whole earlier adapter; `stop_all` tells each adapter once and does not deadlock when an adapter registers another; a port is listed once and the list is a copy; the endpoint and wire-format words. The hubs through the port (a dummy driver creates, feeds, closes, resumes and purges a session; a dummy adapter is validated, dispatched and stopped) stay in the host as `driver_hubs_tests` and `ops_hubs_tests`: they test the hubs, not the port.
