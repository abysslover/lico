# lico-core 0.0.11: the specification

**Purpose.** Hold the kernel of the host: the shared state and the operations on it (status, snapshot, input, create, close, delete, resume, stop, views), the session with its record, states, approvals and subscriptions, the two ports the host owns with their registries (`Program` for the provider programs, `Part` for the parts that take a share in the life of a session), the safe cell `Slot` in which each module of the host keeps its own value in the shared state, and the plain-data leaves the kernel is made of. It owns no provider, account, tool, window, sign-in, clipboard or call room: the host adds those through the two ports and the slots.

The code is the host's `core`, `session`, `program`, `hooks`, `slot`, `wire`, `flags`, `kept`, `peer_turn`, `pending_state`, `grants`, `echo` and `stamps` (M28-P07a to P07e), moved without a change of behaviour (M28-P07f), plus `approvals` (three methods of `Session` that `pending` used to add from the host: a crate cannot add a method to a type of another crate). What changed is only where the registries start: a test build of the host used to find them filled with the real adapters and parts; they start empty and the host's tests fill them once (`seed_for_tests` in the host).

## Public API

| Name | Meaning |
|---|---|
| `core::{Shared, Config, ViewEntry, Reply}` | The shared state of one host (the configuration, the sessions, the views, the slots) and its answer type. |
| `core::{status, snapshot, hello, session_one, session_list, session_resume, session_purge, session_purge_with, start_session, start_driver, start_provider, host_stop, resources, view_attach, view_detach, drop_connection, events, replay, find, check_generation, end_providers, within, build_id, state_name}` | The operations on the shared state; each validates its target and answers a body or a v1 error word. |
| `session::{Session, State, InputState, Origin, Log, LogView, Sub, Recovery, obj, encode, now_secs, rec_line}` and the caps | One session: its record on disk, its states, the queue of its connections, its approvals. `Log`, `LogView` and `Recovery` live in the module `log` (0.0.10) and are named through `session` as before. A log is kept in files or, after `Session::lines_in_memory()`, in the memory of the host only (`Session::keeps_lines_in_memory()`): the lines it had in files are read into memory (the newest 16 MiB of whole segments), every file of it is removed, the times file too, and it writes no file from then on; reading, the times (`Session::stamps`), pruning and purging answer the same way. `Session::unshown` (in memory only) says that the conversation is kept on another computer and its lines are not on the screen yet. `Session::looked` (`session::Looked`, 0.0.11, in memory only) is the look at the record of such a conversation when its tab is looked at: one under way (`busy`), one that failed and was said (`failed`), and how many messages of the record one put on the screen (`shown`). |
| `approvals` (methods of `Session`) | `add_card`, `drop_program_approvals`, `drop_requests`, `waits_for_person`. |
| `trait Program` and `program::{register, of_kind, of_link, note_provider, takes_picture, handle, Picture, Reply}` | The port of a provider program: start, resume, send an input, answer, control, restart after a change, note a line. A kind that is not `claude` is Codex's. |
| `trait Part` and `hooks::{register, entry, entry_late, account_entry, account_reply, check_removal, remove_checked, program_ended, removed, stopping, refuse_input, input_text, input_sent, tool, offers_tool, status_prepare, status_host, waits, running_logins, save_registry, folder_removed, session_renamed, recovered, looked_at, complete_create, perform, tool_works, pending_notice, route_person_input, before_peer_deliver, format_explicit_peer_reply, after_peer_deliver, PerformRequest, PersonInput, PersonRoute, PeerDeliver, ExplicitPeerReply, AfterPeerDeliver}` | The port of the parts that share in the life of a session; every method is empty by default and the registry asks the parts in the order of their registration. |
| `slot::Slot` | A cell filled once with a value of any type (`with`, `get_or_init`); a wrong type is a fault said at once. |
| `wire`, `flags`, `kept`, `peer_turn`, `pending_state`, `grants`, `echo`, `stamps` | The pure helpers and the plain data (readers of a request field, checks of a name and a text, the dirty and create-prompt marks, the kept entry and settings, the deferred peer replies, the held and pending requests plus `starts_later`, the single-use grants, the echo of the record, the times of the records). |
| `hooks::with_parts`, `program::with_programs`, `Sub::drain`, `Grants::len` | Only with the feature `testing`: the overrides one thread of a test gives, for the host's tests that need its own modules. |

## Invariants

- **I1** The parts are asked in the order they were registered; the first refusal ends a question (`check_removal`, `refuse_input`); a removal is done when any part wanted it; the late keys of a status line come last.
- **I2** The program of a session is the one that holds its link, Codex looked at first; a kind that is not `claude` is Codex's; a kind with no registered program is a fault of the start-up and says so.
- **I3** A part or a program that is not registered answers nothing and changes nothing (the registries start empty).
- **I4** The registry of sessions is written last when a session is deleted and when the host stops; a lock that stays held is given up after the wait, and a poisoned lock is used through its inner value.
- **I5** The kernel names no module of the host (a graph guard of xtask says so, and that only the host names this component); the slots hold values of types the kernel does not know.
- **I6** What a session records is the words it was given, capped (`MAX_APPROVALS`, the queue of a connection, the lines of the echo), never what the host decided to show.

## Errors

The operations answer with the v1 words of the host (`unknown_session`, `session_busy`, `bad_request`, `too_large`, ...); a fault of the start-up (a kind with no program) is a panic that names the missing call.

## Dependencies

`lico-driver` (`Opaque`, the link types), `lico-procs` (the spawner and the process groups), `lico-text`, `lico-util`, `lico-offered`, `lico-agy-store` (the cursor a purge forgets), `lico-bots` (the line of a Bot on a status), `lico-sayings` (what is not a title), `serde_json`. Nothing of the host.

## Versioning

A change of the signature or the answer of an operation, of a trait method of `Program` or `Part`, of a word of an error or a state, of a cap or of the order the parts are asked is a new version. Adding a name is a patch (0.0.2, M28-P10-S1: `wire::valid_session_id`, the shape of a session id, which lived in the host's registry and was named by four modules for it; 0.0.3, M28-P10-S9: `Session::waits_for_person` on `approvals` and `pending_state::starts_later`, moved from `pending::waits` and `screentools::is_tool` to cut `transfer -> pending` and `pending -> screentools`; 0.0.4, M29-P03: `sandbox.*` ops added to `core::OPS`; 0.0.5, M28-P11: `Part` hooks and argument structs for folder delete/rename, `perform` dispatch, `tool_works`, `pending_notice`, `route_person_input`, and transfer peer hooks; 0.0.8, M29-P18: `session.place`, which moves a session in the list and so its tab, added to `core::OPS`; 0.0.9, M29-P20: `core::open_tab`, which makes a dismissed tab a tab again and puts its session last in the list, as a new tab is, and which `session.resume` goes through; 0.0.10, M30-P02: the module `log` with a log kept in memory, `Session::{lines_in_memory, keeps_lines_in_memory, unshown}` and `stamps::Book::forget_file`, for a conversation whose lines no file of this computer may hold; 0.0.11, M30-P06: `session::Looked` and `Session::looked`, for the look at such a conversation that holds nothing; 0.0.12, M30-P08: three events of `Part`, each empty by default, and their `hooks`: `recovered` (a session was found again after a restart of the host), `looked_at` (the tab of a session is looked at; the caller holds the session) and `complete_create` (the first part that takes a `session.create` as its own completes it, and the caller checks what it gives as it checks a request). With them an adapter that only the executable names gives a part of its own, and the registry and the doors of the host name no adapter: M30-P02 had them call the adapter `local` by name, which made a cycle of nine modules). The host pins `0.0.5`. The registries are the only global state; the seam for tests is the feature `testing`.

## Pattern

Dependency inversion with two ports the component owns (`Program`, `Part`) and a type-erased cell (`Slot`) for what each module of the host keeps in the shared state; the component is a registry and a state holder, the host is the one that fills them.

## Tests

Unit tests (77: the operations of `core` with sessions that hold their lock (the stop also asks the parts to keep the registry, seen from a child process), the log of a session in files and in memory (`log_tests`, 4) and the echo of an input, the cards of the approvals and `waits_for_person`, `starts_later`, the two registries with fake programs and parts, the slot, the wire helpers, the flags, the stamps) and `tests/contract.rs` (10: the public names and each invariant through the public API only). The tests that need a module of the host (`hooks_tests`, `program_calls_tests`, `slot_tests`) stay in the host.
