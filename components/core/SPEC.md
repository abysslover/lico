# lico-core 0.0.66: the specification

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
| `trait Part` and `hooks::{register, entry, entry_late, account_entry, account_reply, check_removal, before_purge, remove_checked, program_ended, removed, stopping, refuse_input, input_text, input_sent, tool, offers_tool, status_prepare, status_host, waits, running_logins, save_registry, folder_removed, session_renamed, recovered, looked_at, complete_create, perform, tool_works, pending_notice, route_person_input, before_peer_deliver, format_explicit_peer_reply, after_peer_deliver, PerformRequest, PersonInput, PersonRoute, PeerDeliver, ExplicitPeerReply, AfterPeerDeliver}` | The port of the parts that share in the life of a session; every method is empty by default and the registry asks the parts in the order of their registration. |
| `slot::Slot` | A cell filled once with a value of any type (`with`, `get_or_init`); a wrong type is a fault said at once. |
| `contexts` | The contexts of a session, told apart by their order (0.0.53): plain data, the line that begins one, their form in the registry and in the status. |
| `wire`, `flags`, `kept`, `peer_turn`, `pending_state`, `grants`, `echo`, `stamps` | The pure helpers and the plain data (readers of a request field, checks of a name and a text, the dirty and create-prompt marks, the kept entry and settings, the deferred peer replies, the held and pending requests plus `starts_later`, the single-use grants, the echo of the record, the times of the records). |
| `hooks::with_parts`, `program::with_programs`, `Sub::drain`, `Grants::len` | Only with the feature `testing`: the overrides one thread of a test gives, for the host's tests that need its own modules. |

## Invariants

- **I1** The parts are asked in the order they were registered; the first refusal ends a question (`check_removal`, `before_purge`, `refuse_input`); a removal is done when any part wanted it; the late keys of a status line come last.
- **I2** The program of a session is the one that holds its link, Codex looked at first; a kind that is not `claude` is Codex's; a kind with no registered program is a fault of the start-up and says so.
- **I3** A part or a program that is not registered answers nothing and changes nothing (the registries start empty).
- **I4** The registry of sessions is written last when a session is deleted and when the host stops; a lock that stays held is given up after the wait, and a poisoned lock is used through its inner value.
- **I5** The kernel names no module of the host (a graph guard of xtask says so, and that only the host names this component); the slots hold values of types the kernel does not know.
- **I6** What a session records is the words it was given, capped (`MAX_APPROVALS`, the queue of a connection, the lines of the echo), never what the host decided to show.
- **I7** A deletion asks the parts twice (0.0.13). `check_removal` is asked with the session locked, as for a close, and must not wait for anything. When it agreed, `before_purge` is asked with NO lock held: a part may ask another computer there, and the status of the host and every other session go on meanwhile. A refusal of either leaves the session exactly as it was (not marked as deleted, the same generation). After the question the generation of the session is checked again under its lock: a session that was brought back while the parts were asked answers `stale_generation` and stays. What the parts said (`Ok(Some((key, value)))`) is in the answer of `session.purge`, beside `session`.

## Errors

The operations answer with the v1 words of the host (`unknown_session`, `session_busy`, `bad_request`, `too_large`, ...); a fault of the start-up (a kind with no program) is a panic that names the missing call.

## Dependencies

`lico-driver` (`Opaque`, the link types), `lico-procs` (the spawner and the process groups), `lico-text`, `lico-util`, `lico-offered`, `lico-agy-store` (the cursor a purge forgets), `lico-sayings` (what is not a title), `serde_json`. Nothing of the host.

## Versioning

A change of the signature or the answer of an operation, of a trait method of `Program` or `Part`, of a word of an error or a state, of a cap or of the order the parts are asked is a new version. 0.0.22 (M31-P07u): `Program::make_way` (default: nothing), and `PeerTurn::merge_steered_turn` takes the next input and not the last. 0.0.21 (M31-P07r): the operation `session.interrupt`, `Program::interrupt` (default: `option_unavailable`), and `Session::background`, in the status as `background` when it is not 0. 0.0.20 (M31-P07q): `echo` records all that a person typed (at most `PERSON_LINES`, 4,000, lines), and still the first twelve lines or 2 KiB of what another session or the host sent. 0.0.19 (M31-P07o): `Program::send_input` takes `pictures: Vec<Picture>` where it took one or none, and `OPS` has `session.archive`. Adding a name is a patch (0.0.2, M28-P10-S1: `wire::valid_session_id`, the shape of a session id, which lived in the host's registry and was named by four modules for it; 0.0.3, M28-P10-S9: `Session::waits_for_person` on `approvals` and `pending_state::starts_later`, moved from `pending::waits` and `screentools::is_tool` to cut `transfer -> pending` and `pending -> screentools`; 0.0.4, M29-P03: `sandbox.*` ops added to `core::OPS`; 0.0.5, M28-P11: `Part` hooks and argument structs for folder delete/rename, `perform` dispatch, `tool_works`, `pending_notice`, `route_person_input`, and transfer peer hooks; 0.0.8, M29-P18: `session.place`, which moves a session in the list and so its tab, added to `core::OPS`; 0.0.9, M29-P20: `core::open_tab`, which makes a dismissed tab a tab again and puts its session last in the list, as a new tab is, and which `session.resume` goes through; 0.0.10, M30-P02: the module `log` with a log kept in memory, `Session::{lines_in_memory, keeps_lines_in_memory, unshown}` and `stamps::Book::forget_file`, for a conversation whose lines no file of this computer may hold; 0.0.11, M30-P06: `session::Looked` and `Session::looked`, for the look at such a conversation that holds nothing; 0.0.12, M30-P08: three events of `Part`, each empty by default, and their `hooks`: `recovered` (a session was found again after a restart of the host), `looked_at` (the tab of a session is looked at; the caller holds the session) and `complete_create` (the first part that takes a `session.create` as its own completes it, and the caller checks what it gives as it checks a request). With them an adapter that only the executable names gives a part of its own, and the registry and the doors of the host name no adapter: M30-P02 had them call the adapter `local` by name, which made a cycle of nine modules; 0.0.13, M30-P10: the event `before_purge` of `Part`, empty by default, and its `hook`: asked before a deletion with no lock held (I7), so that an adapter can ask the computer that keeps a conversation whether another Lico has it open, and say in the answer what stays there; 0.0.14, M30-P14: no name and no answer changed: four tests in `echo`, `stamps`, `wire` and `log` that no input could make true or false were taken away, and the rules of `wire`, `hooks`, `pending_state`, `peer_turn`, `stamps` and `log` (what a restart finds of a log, what goes into memory, what a reader opens) are held by the tests of this component, so that a change inside those files asks no test of the host; 0.0.15, M30-P15: no name and no answer changed: the operations of `core.rs` (the start of an agent, the status of a session, the stop of the host, a deletion, a return, the views, a page of lines and the lines sent after a place) are held by the tests of this component, on a state built by hand and with a stand-in for the agent, and the test "a view of no connection expires ten minutes after it was made" is the private function `view_stays`; 0.0.16, M30-P16: no name and no answer changed: the rules of `session.rs` (the queue of a connection, what counts as a conversation, a turn that opens and closes, what a restart restores, a record that failed, who said a line and what names the conversation, how far a text was forwarded, the states of an input, the bound of the questions that wait) are held by the tests of this component, and the three tests that read the one mark of the process for a changed list judge themselves in a process of their own; 0.0.17, M30-P17: no name and no answer changed: the five seconds a replay waits for a reader that takes nothing are a value of the queue (`Sub::new` gives them; a queue with another wait is made inside the component only), so the test of that rule states the five seconds and no longer waits them; 0.0.18, M30-P20: no name and no answer changed: the times of a stop of the host (1.5 s for the registry, 0.3 s before the work, 2.4 s for the work) are a private value that `host_stop` gives to the rules of a stop, so the tests of those rules name short times and one test states that the host is gone before the three seconds a window waits for it; the tests that a fault could hold for ever (the end of the providers, a replay of a record that is gone) run that call on a thread of its own and wait for it a few seconds, and a child process that asked for a stop and was refused ends at once). The host pins `0.0.5`. The registries are the only global state; the seam for tests is the feature `testing`.

## Pattern

Dependency inversion with two ports the component owns (`Program`, `Part`) and a type-erased cell (`Slot`) for what each module of the host keeps in the shared state; the component is a registry and a state holder, the host is the one that fills them.

## Tests

Unit tests (215: the numbers of the contexts (`contexts_tests`), the operations of `core` with sessions that hold their lock (the stop also asks the parts to keep the registry, seen from a child process), the log of a session in files and in memory (`log_tests`, 4) and the echo of an input, the cards of the approvals and `waits_for_person`, `starts_later`, the two registries with fake programs and parts, the slot, the wire helpers, the flags, the stamps) and `tests/contract.rs` (11: the public names and each invariant through the public API only). The tests that need a module of the host (`hooks_tests`, `program_calls_tests`, `slot_tests`) stay in the host.

## Changes

0.0.67: `PeerTurn::rests` captures `last_words` into `said` for person-facing resting turns (`active.is_none()`), enabling Dashboard reminder detection on resting `/swarm` and background turns (M33-P102).

0.0.66: added `folder.write` to `core::OPS` (M33-P101).

0.0.65: `Session::set_busy(true)` clears `resting` only when transitioning from `!busy`, preserving `resting == true` when already `busy` (M33-P99).

0.0.64: added `quota.refresh` and `quota.reset` to `core::OPS` (M33-P97).

0.0.63: added `preview.open` to `core::OPS` (M33-P96).

0.0.61: added `account.keys.verify` to `core::OPS` (M33-P79).

0.0.60: added `fleet.pause`, `fleet.renew`, `fleet.continue_stopped`, `fleet.status`, and `fleet.cancel` to `core::OPS`, and `"fleet"` to `pending_state::known_tool` (M33-P75).

0.0.59: added `transfer.broadcast` to `core::OPS` and `"broadcast"` to `pending_state::known_tool` (M33-P74).

0.0.58: retired `lico-bots` dependency, the 8 `bot.*` operations in `core::OPS`, and `bot` status annotations (M33-P67).

0.0.57: `core::OPS` includes `reports.read` (M33-P66).

0.0.56: `core::OPS` includes `session.focus` (M33-P64).

0.0.55: `core::OPS` includes `session.move` and `project.migrate` (M33-P63).

0.0.54: `hooks::shortened` and `Part::shortened`: a conversation was made short in the program that runs, or could not be; `hooks::turn_rests`: a turn only waits for work of its own; `PeerTurn::goes_past`: an answer to a question of the program goes before the inputs that wait; `PeerTurn::all_wait` is gone: nobody used it any more; `contexts::Begins::Shortened`: a new context that goes on in the same conversation made shorter in the program (M36-P08).

0.0.53: the contexts of a session have a number (M33-P59): the module `contexts` (`Context`, `Begins`, `line`, `begun_by`, `of`, `written`, `read`, `status`), and of a session `begins_context`, the one step in which a new context begins, `contexts`, `answered_by`, `model_answered`, `counts_on_from`, `is_uncounted` and `counted_from`. The registry keeps them (`contexts`, the newest 200), and the status of a session names the one that goes on and at most four before it. A build of before leaves the key alone; a registry without it is read. A session without a conversation whose newest context began with a change of the account is not led back to the one before.

0.0.52: a program can be emptied while it runs: `Program::{stays, empties, adds, has}`, what it was given just before that (`Given`), `Session::emptying` for one that has not answered yet, `hooks::emptied` for the host that hears it late, and `PeerTurn::comes_behind`, so that an answer that is owed stays owed over it. Whoever starts a program asks `hooks::to_open` for the conversation it opens, so that a session whose new conversation had no turn yet begins it again; `hooks::turn_began` says that a turn has begun, from where on the new conversation is the one the session holds. `hooks::opening` gives the words that stand before its first input, and `hooks::opening_went` says whether the program took that input. `Session::stopping`: the person ended the turn that runs. `Session::gone_over`: what went over to the program is kept until it was taken up, and `flags::mark_soon` has the registry written at once. `Session::set_state` ends the emptying with the program, whoever ended it: no session without a program waits for that word (M36-P02).

0.0.51: what a session holds outlives a change of its program: `Session::stands`, `gives_all`, `takes_all`, `keep_all`, `needs_no_compact`, `record_opening`, `cut`, `told` and `keeps_waiting`; `Session::wait` says whether there was room; `Session::change`, the part of `hand_over` that says how far a change has come; `PeerTurn::goes_over`, `goes_on_in`, `not_sent` and `all_wait`. An end of the program while `going_on` ends no session and lets go of no exchange. `gives_all` gives `session::changing::Holds`: with what waits and what is owed also the requests that wait for the person, which get numbers after those of the session that takes them (`takes_all`), and what the person allowed. `opened`: the program said that it is there. `closes` and `ends_closed`: the person closed the session in the middle of the change. `renewing`: a change was asked for and is not over; a start is refused as `busy`. `made_for_it`: the session is made for another one that goes on in it; `core::keep_aside` keeps it out of the list, `find` finds it by its number, `aside_no_more` ends that (`kept::Settings::for_another` asks for it). `leads_back` puts a session whose change did not come to its end into its earlier conversation, also in `recovered`, and `kept_conversation` is what the registry writes. `Session::change` says the conversation too. `Session::hand_over_change`: all but what was of the program, for a build of the host that does not wait for the change. `kept::Entry::keeps_waiting`; `hooks::sends_again` (M36-P01).

0.0.49: built for Windows: the memory of a program and the number of the build are read there too; the operations `provider.install*` (M34).

0.0.48: `PeerTurn::rests`: a turn that only waits for its own work answers whoever asked, and stays open (M33-P47).

0.0.46: `program::Program::carry_goal` sets the goal of the conversation before in the one that runs; a goal is handed to another build of the host with its whole objective (`Goal::handed`) (M33-P40). `hooks::ends_between_steps` asks whether a turn is to end between two of its steps, and `PeerTurn::only_this_turn` says that nothing else is open between this session and others (M33-P41).

0.0.45: `peer_turn::Turn::own` and `PeerTurn::last_waits`: an input that the program has behind the running turn keeps its place when later words join that turn. A session whose program ends keeps the replies that were held back (`Session::set_state`): they are in the record and wait for the next program (M33-P43).

0.0.44: `wire::derive_auto_title` makes no title of a text that Lico itself wrote (`[from lico | `) (M33-P39).

0.0.43: `kept::{Earlier, MOST_EARLIER}`, `Entry::earlier`, `Session::{earlier, holds, went_on, went_on_from_all}`: a session remembers the conversations it went on from, the newest 200 (M33-P34).

0.0.42: The operation `account.keys.entries` is a name a request may have (M33-P29).

0.0.41: The operations `account.keys` and `account.keys.set` are names a request may have (M33-P28).

0.0.40: The operation `address.open` is one of the names a request may have (M33-P27).

0.0.39: `program::Program::begin_anew` empties the conversation of the program that runs; `Then` is called at that moment and `Emptied` says how it ended. `Tasks::running` names what runs in the background (M33-P24).

0.0.38: The operation `numbers.read` is one of the names a request may have (M33-P21).

0.0.37: Up to 1024 inputs and 2 MiB that a program has not taken are kept for it (32 and 256 KiB before). `program::takes_picture` says yes for a Codex session too (M33-P19).

0.0.36: Every text of the person has the mark `[person]` before it in the record; before, only one that stood right after a text of another session or of the host (M33-P18).

0.0.35: `Session::going_on`, `begins_anew`, `went_on_from` and `to_open`: a conversation that goes on by itself in an empty context; `PeerTurn::owes_nothing` (M33-P17).

0.0.34: The note `[person]` stands before the words of the person when they would follow the words of another session or of the host at once (M33-P15).

0.0.33: `echo::records_sent` and `SENT_PREFIX`: the records of a text the session sent to another one (M33-P14).

0.0.32: `PeerTurn::hang_up` (it was `cancel_call`) and `person_since_hang_up`: whether the person wrote to the session after they hung up; `mark_burst_settled` is gone (M33-P08).

0.0.31: `Session::choice` and `choosing` (a model or an effort chosen while a turn runs), `choose_for_turns` and `settle_choice` (it becomes the setting of the session: for Codex at the end of the turn, for a program that is gone at once), `chosen_next` in the status and in the hand-over to the next build (M33-P05).

0.0.30: `session::tasks`: what a session runs beside its turns, one by one, with the last five that ended; `background_tasks` in the status; the list goes over to another build of the host (M31-P16).

0.0.29: a turn keeps the end of what it said, and gives it once when it is over and answered no session (`PeerTurn::take_said`, `told_of_dashboard`, both of which go over to another build of the host); `Part::turn_over` and `hooks::turn_over` (M31-P15).

0.0.28: The goal of a conversation is among the words of what a program offers that go over to another build of the host (M31-P13).

0.0.27: `Session::hand_over` and `take_over` (what a session holds in memory alone, in words), `Program::hand_over` and `take_over` (default: the program does not go over and is started again) with `program::{write_out, hand_over_link, taken_pipes, Out}` for them, the operation `host.renew` in the list, and `renews` in the status when an adapter serves it. The key of an input that was taken is the same in every build (M31-P12).

0.0.26: `Session::resting`, and `waiting` in the status of a session that only waits for work of its own; such a session is not stalled (M31-P10).

0.0.25: Every input that waits for its turn is a `Turn` of `PeerTurn` with the question it carries (`Ask`), so an answer goes to the session whose question that turn took, and to no other; what the person writes into such a turn does not take the answer away. `at_rest`, `taken`, `work_goes_on`, `answers_a_session`, `call_id_with` (was `active_call_id`); `finish` and `drop_active` name every call that is over (`settled`) and `Reply::also` the other sessions one turn answered. The kept settings hold `ultracode` (M31-P07y).

0.0.24: `Session::waiting`, `compacting` and `compaction`: an input is kept until the program takes it; `kept::Entry::waiting`. `session_resume` lets go of it and `session_resume_keeping` leaves it to the caller. `kept::Entry::made_by` and `hops`: the limits of `create` hold over a restart (M31-P07x).

0.0.23: the operation `session.renew` (M31-P07v).
