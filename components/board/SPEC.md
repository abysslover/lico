# lico-board 0.0.17 - specification

Written for: `lico-board 0.0.2` (M28-P03; 0.0.2, M31-P07n: `ask` and `replace` are refused unless they have options, each option has both `pro` and `con` filled in, and `recommend` begins with the id of one; so since 0.0.9). The code is the three modules that lived in the host library as `board`, `tools_decision` and `decision_tell`, moved verbatim with their 112 unit tests (84, 13 and 15).

## Purpose

Keep the shared decision board of a project: its owner-only sqlite file, the cards that agents ask and the answers that a person gives (append-only), the revisions of a card, the tabs and their counts, the words search of a board, the project map (a folder gets an id and keeps it when it moves), the tool `decision` of the agents and the rules of telling an answer to the asker. It owns no socket, no session and no operation of the host; the host operations (`decision.*`, `board.*`, `project.*`) and the telling loop call it. Nothing of it lets an agent make a person's answer: `Board::answer` is for host code that has checked who answers.

## API

The modules are `pub`; what a caller outside the component may name is below (SEEN IN CODE: the names the host used on the day of the move; `tests/contract.rs` names the ones the host uses). Anything else in a module is the component's own.

| Module | Names | Meaning |
|---|---|---|
| root | `Error` (and `Error::code`), `Boards` (`new`, `path`, `with`, `rev`, `wait_change`, `forget`, `purge`, `aside`, `state`, `shrink_memory`), `boards_for`, `release_all`, `shrink_all_memory`, `now_ms`; with the feature `testing`: `testing::Scratch`, `testing::scratch`, `testing::TestBoard`, `testing::test_board` | the boards a host has open (one connection for each project, one writer at a time, `PRAGMA cache_size = -512`), the revision a window waits on, the one set of boards for each state folder, non-blocking SQLite memory shrink |
| `store` | `Board` and its verbs `open`, `changes`, `check`, `counts`, `card_get`, `card_list`, `card_put`, `card_withdraw`, `event_add`, `note_get`, `note_put`; `Card`, `NewCard`, `Note`, `Counts`; the limits `MAX_TITLE`, `MAX_BODY`, `MAX_OPTIONS`, `MAX_EVENT_BODY`, `MAX_NOTE`, `MAX_CARDS` | one open board and its cards, events and notes, every write carrying the version it read |
| `cards` | `Ask`, `ask`, `replace`, `withdraw_own`, `hand_over`, `cards_of`, `option_ids`, `OTHER`; `MAX_ASK_OPTIONS`, `MAX_OPTION_TEXT`, `MAX_NOTE_TEXT`, `MAX_OPEN_PER_ASKER` | what an agent asks, with retry protection by request key |
| `answer` | `Answer`, `Delivery`; `answer`, `answer_get`, `delivery_get`, `deliveries_live`, `deliveries_of`, `delivery_told`, `delivery_change_told`, `delivery_wait`, `ack`, `waiting_not_shown` | the person's answer and the delivery of it to the asker |
| `revise` | `change`, `amend`, `answers_of`; `MAX_AMEND_NOTE` | a changed answer and an amended card |
| `search` | `Hit`, `query_of`, `search`; `MAX_WORDS`, `MAX_LIMIT` | the words search of one board |
| `tabs` | `Tab`, `Row`, `TabCounts`, `Cursor`, `tab_of`, `tab_counts`, `tab_page`; `MAX_PAGE`, `ANSWER_SHOWN` | the lists of the Dashboard, a page at a time |
| `project` | `Project`, `valid_id`, `root_of`, `load`, `get`, `for_folder`, `move_to`, `remove`; `ID_LEN`, `MAX_FORMER`, `MAX_PROJECTS` | the project map of the state folder |
| `view` | `card_json`, `answer_json`, `answers_view`, `delivery_json` | the one picture of a card as JSON, for the socket and the tool |
| `asked_in_text` | `asks`, `start_words`, `reminder` | a question for the person that was left in the text: the words an agent is told, and whether an answer ends with one (pure) |
| `db`, `schema` | `db::{open, check, set_aside, schema_version}`, `schema::MIGRATIONS` | the file: modes, check on open, migrations, a damaged file set aside |
| `tools_decision` | `run`, `LIST_LIMIT` | the tool `decision` (ask, list, get, ack, withdraw, replace) on one board |
| `decision_tell` | `Stand`, `Step`, `Compaction`, `plan`, `told_text`, `change_text`, `waiting_text`, `compaction`; `NOTE_CUT`, `CHANGE_NOTE_CUT`, `MAX_WAITING`, `COMPACT_PATIENCE_MS`, `COMPACT_START_MS` | when and in which words the host tells an asker that the person answered (pure: the host reads the session and acts) |

## Invariants

All of them are what the 114 unit tests pin today and none changes with the move.

1. **The file is private**: 0600 in a folder 0700; a wider mode is narrowed on open; the journal mode and the check on open are fixed; a file that is not a database or fails its check is set aside by the person's say-so and never replaced silently by an empty one; a database made by a newer program is refused (`board_newer`).
2. **Answers and events are append-only**, by triggers of the database: no statement, from any caller, changes or deletes them; a card is never deleted.
3. **Every write carries the version it read**; an older version is refused as `stale` with the current one told.
4. **An agent cannot make a person's answer**: the tool `decision` has no action that answers; the asker of a card is the caller, whatever the arguments say; an agent can only withdraw or replace its own card.
5. **The limits are fixed** (`MAX_*`): sizes of a title, body, options and note, the number of cards, the open cards of one asker, the words of a search.
6. **A revision number never repeats** after a restart (the first one is made from the time) and a use that changed nothing does not raise it.
7. **A killed writer leaves a database that opens with nothing half written**; a card and its event are one write.
8. **The project is the folder the host finds**, never an argument; a folder that is moved keeps its id.

## Errors

`Error` with the protocol codes of `Error::code`: `stale`, `not_found`, `board_damaged`, `board_newer`, `board_failed`, and the code of each `Refused` rule (`not_open`, `append_only`, `too_long`, `board_full`, `bad_project`, ...). The tool `decision` returns `Result<String, String>` (a JSON text for the agent or a code). Nothing new crosses the boundary and no function panics on input from outside.

## Dependencies

`rusqlite` 0.32.1 (bundled sqlite; the same pin as the host had) and `serde_json` 1.0.154. No other component and no module of the host: the three modules name each other and nothing else, which the move proved (the compiler found no other edge).

## Versioning

Adding a name is a patch. Changing the schema version, a file the component writes, a limit, or what a verb returns for an input it already accepted is a minor and needs the owner's word. The host pins the version in its manifest and takes a new one on purpose. The feature `testing` carries `testing::Scratch`, `testing::scratch`, `testing::TestBoard`, and `testing::test_board` (RAII temp folders removed on drop) and is never in the production build.

## Contract tests

`tests/contract.rs` has five tests: the names the host uses with their shapes, the owner-only file and the path of a card from ask to answer to told, the refusals of a wrong or second answer, the stale write, and the shared boards with their revision. The behaviour behind the names is pinned by the 114 unit tests that live with their module (`store` 14, `cards` 10, `answer` 10, `revise` 8, `search` 7, `tabs` 8, `project` 9, `rev` 8, `db` 12, `tools_decision` 13, `decision_tell` 15).

## Changes

0.0.18: `asked_in_text`: expanded Korean work-offer verb roots/endings (`착수해`, `고도화`, `개선하`, `연동하`, `마무리하`, `드릴게요`/`할게요`) and updated `start_words`/`reminder` to explicitly cover `/swarm` and milestone-summary endings (M33-P102).

0.0.17: `PRAGMA cache_size = -512` (512 KiB per open board) and non-blocking `Boards::shrink_memory` / `shrink_all_memory` (`try_lock` + `PRAGMA shrink_memory`) (M33-P77).

0.0.16: `testing::Scratch`, `testing::TestBoard`, and `testing::test_board`: RAII `Drop` cleanup guards with recursive writability restore for decision board test directories (M33-P76).

0.0.15: Migration V5 (`answers_at_by` index on `answers(at, by)`) and `stats` module (`DecisionCounts`, `ByFilter`, `DecidedRow`, `Board::{auto_count_since, decision_totals, answers_since, decided_in_range}`) for Dashboard Decision Analytics (M33-P66).

0.0.14: `project::{find_for_dir, check_move_target}`: read-only project lookup (never creates) and pre-flight move collision check for `project.migrate` (M33-P63).

0.0.12: built for Windows: the paths and the random numbers come from `lico-os` (M34).

0.0.11: `asked_in_text`: the start words and the reminder name the question tools of the programs (`ask_question`, `AskUserQuestion`), and an answer that ends with a question and numbered choices (`- [1] ...`) asks the person (M33-P46).

0.0.9: A card whose form is not filled in never reaches the person: `ask` and `replace` without options, or with an option that lacks its `pro` or its `con` (a dash or blanks count as empty), are refused with every empty field named (M33-P36).

0.0.8: The refusal of a card that is not open says what to do instead (M33-P22).

0.0.7: `asked_in_text`: an offer to begin the work itself, and an end that waits for a yes or a direction, ask the person; the words at the start say that an offer is a question too (M33-P20).

0.0.6: `cards::hand_over`: what a session asked and is not finished belongs to the session that goes on with its work (M33-P09).

0.0.5: `asked_in_text`: what an agent is told of the Dashboard when it starts, whether the end of an answer asks the person to decide, and the reminder (M31-P15).

0.0.4: a row of a tab carries the words of the answer that stands (`Row::answer`, at most `ANSWER_SHOWN` characters) (M31-P11).
0.0.3: a project whose folder does not answer is refused with `folder_not_answering` and nobody waits (M31-P07w).
