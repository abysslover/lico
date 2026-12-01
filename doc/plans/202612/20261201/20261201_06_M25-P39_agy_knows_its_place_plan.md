# M25-P39 Plan: An agy Session Is Told Where It Is (The Bots Place Or A Pinned Bot), So That It Answers "I Am In The Bots Place, Shall I Pin It?" As Claude Does

- Status: done (2026-12-01; local, not pushed; approved by the owner's answer A to the dashboard card OD-184, which is an actionable directive: nothing waited for a second approval; the branch prefix `phase/M25-P39-` is taken from that answer)
- Version: 1.1.0 (this document's own version; the product rises by one patch at the end of this phase: 0.9.25; the tool `bot` for agy is the next phase, P40, 0.9.26; the librarian P28c and the moving of a Bot with its folder P28d follow it)
- Branch: `phase/M25-P39-agy-knows-its-place` from `e408fe7` (the tip of M25-P38; local, nothing is pushed or merged without the owner's word)
- Approved: OD-184, answer A (2026-12-01 21:08)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P38](20261201_05_M25-P38_agy_bot_session_has_no_folder_plan.md) (the agy picture of New Bot session makes a session of the Bots place; it said that agy "is not told it is a Bot" and left a note or a tool connection to a later phase, after a measure of what the program accepts)

## The owner's words (2026-12-01, kept whole)

The chat, after the pin switch of P37 was tried: "일단 claude나 codex는 되는 것 같은데 agy의 경우에는 탭이 안 보여서 못 눌러 봤음. 가장 최근 lico 내 agy에서 "너는 지금 lico 어디에 있지?" 라고 했을 때 뭔가 많이 찾아 보긴 했지만, 결과가 나온 것 같긴 함."

The dashboard card OD-184, answered A at 21:08: "Measure with two tiny real agy turns in new throwaway conversations, then build in its own phase whatever the program accepts (the tool bot, a start note, or both), so that an agy session of the Bots place answers "I am in the Bots place, shall I pin it?" as Claude does."

## What was measured (the real agy 1.5.21, the owner's signed-in account, two billed turns in throwaway conversations, 2026-12-01 21:19)

The tool is `python -m lico_measure place-measure` (`src/lico_measure/place_measure.py`; it refuses to run without `--accept-billing`, runs in a private directory, keeps the account's sign-in out of its output, never approves anything but its own one tool, and never sends a third prompt). The conversation of the measure is `c9c2ca05-e0ef-43b8-82fb-17c0d766f689` (the owner may delete it from the program's list); the report files are `private/scratch/202612/20261201/00036_p39_place_measure/place_result.json` and `place_transcript.txt`.

| Question | What the real program did |
|---|---|
| Does a block of embedded context in `session/prompt` reach the model? | **Yes.** The program says `promptCapabilities.embeddedContext: true` in its `initialize` reply; a `resource` block in front of the words was read and answered from (the nonce of the note came back word for word). |
| Does the model keep it? | **Yes.** In the second turn (after a move: the first process ended, a new process in another folder, `session/load` of the same conversation) a second note that says it replaces the first was treated as the latest one, and the first was still known. |
| Does a stdio MCP server given in `session/new` `mcpServers` work? | **Yes**, and with **no permission request**: the program started the server, asked `server/discover` first (answered "method not found" is enough), then `initialize`, `notifications/initialized`, `tools/list`, `notifications/roots/list_changed`, `tools/call`; the tool is named `mcp_<server>_<tool>`, its call is reported with the kind `other`. This is the way of P40. |
| Is there a start note the host may set? | The `initialize` reply advertises `_meta.antigravity.systemPrompt.append: true`; the shape of the parameter is **not known** and a third billed turn would be needed to find it. Not used. |

**A trap found on the way (not in the plan before the measure).** The program stores the words of a prompt that has several blocks in its own database `conversations/<id>.db`, table `steps`, a step of type 14: field `[19,2]` holds the **whole text** (`Content of lico://note/place:` and a line break, the text of the block, then the words) and field `[19,3,1]` only the **first part**. The reader of the host (`agy_store/proto.rs`, M25-P26) read `[19,3,1]`, so with a note in front it would have shown the note as what the person said and **lost the question**. The reader now reads the whole text first and cuts the one line of the note out of it (the note is one line by design).

## Decisions

- **D1 The note is a block of embedded context in front of the words of the first prompt after each start of the program, once.** The program keeps it in its conversation, so it is not repeated; a move (a pin or an unpin) and a restart are new starts, so the new place is told, and the note says that it **replaces any earlier Lico note**.
- **D2 The note is made when the person first speaks to that start, not when the program starts.** A Bot made by `bot.pin` of a folder has its session made (and its program started) before the Bot is written; the note of the moment of the first words says the truth. (Claude's note is in the arguments of its start and so says what was true at the start; that is not changed here.)
- **D3 The note names no tool.** agy has no tool connection yet (P40), so the words are: you are in the Bots place; if the person asks where you are, say so and offer to be pinned; the person pins you with the slide switch on your tab; you have no way to pin yourself. The pinned note says the folder, the address, that the person lets go with the same switch. P40 changes the words when the tool exists.
- **D4 Only a program that says it takes embedded context is sent one** (`promptCapabilities.embeddedContext`, as the protocol requires), and **a prompt the program refused (never took up) gives the note back**, so that the next prompt carries it.
- **D5 The reader of the program's store cuts the note out of what the person said** (`agy_store/proto.rs`): only a note at the very start (`Content of lico://note/place:`), and only its one line; anything else the person wrote, or another block of embedded context, is shown as it is.
- **D6 Nothing changes for Claude, Codex, or a session in a folder that is no Bot's** (it is told nothing, as before).

## What the owner will be able to do

Open an agy session of the Bots place (the robot, the agy picture), ask "너는 지금 lico 어디에 있지?", and get the answer "in the Bots place" and the offer to be pinned; slide the switch on its tab and ask again, and get "the pinned Bot of the folder ...". A session of agy in a folder that is no Bot's is told nothing.

## Changes

- `bots.rs`: `note_for_agy` (the words above, one line, a folder name made one line), `note_for` unchanged for Claude.
- `agy/conn.rs`: `set_note`, the block before the words once, `can_embed` from `initialize`, the note given back after a refused prompt. `agy/mod.rs`: `give_note` at the first input of a start.
- `agy_store/`: `NOTE_URI` and `NOTE_HEADER`, the reader of the whole text and the cut of the note (`proto.rs`).
- `lico_measure/place_measure.py` and its subcommand `place-measure`: the measure, kept so that it can be run again when the program changes.
- Tests: Rust `agy::tests::note` (3), `agy_store::tests` (2), `bots::tests` (2); Python `tests/test_agy_place_note.py` (4), `tests/test_place_measure.py` (32, the measure tool against a faithful double of the program); `tests/agy_store_db.py` writes a prompt of several blocks as the program does.
- The guide, `CHANGELOG.md` and the version `0.9.25`.

## Steps

1. [x] the measure tool, its tests (32; 11 mutants of the tool, 11 caught) and a free dry run with a double;
2. [x] the real measure, two billed turns, by the owner's word (OD-184 A);
3. [x] the note for the first prompt, `can_embed`, the note given back, `give_note` at the first input;
4. [x] the reader of the store: the whole text first, the note cut (the trap above);
5. [x] the host tests with the doubles (the Bots place, pin and unpin, a pinned Bot made by `bot.pin`, a session in a folder, the history without the note);
6. [x] mutation checks of the rules (16 of 16 caught), the guide (1.66.0), the CHANGELOG, the version (0.9.25), the changed-files suite (864 passed), the commit, `~/bin/lico` rebuilt.

## Not changed, said to the owner

- **The tool `bot` for agy** (so that agy can pin itself after a yes, as Claude does) is **P40**: a stdio server of the same executable that relays to the host's tool port, given in `mcpServers` at `session/new`, `session/load` and `session/resume`, with the key of the session in the environment of the server. It was measured to work (above); it is a phase of its own because it changes how every agy session is started.
- **The words of the real note have not been tried with the real program.** The measure used made-up notes to tell the channel; the real wording is the owner's hands-on check (G3), or one more tiny real turn if the owner says so.
- The start note `_meta.antigravity.systemPrompt.append` (shape unknown, a billed turn to find out) is not used.
- A first prompt that the program accepts and then fails keeps its note in the conversation (no second note); a prompt the program never took up gives it back.
- Claude's note is made when its program starts (the arguments of the start), so a Bot made by `bot.pin` of a folder (the command line) is not told at its very first start; the next start tells it. Agy is told at the first words, so it does not have this gap. **Codex is given the tool `bot` but no note at all** (P37); a note for Codex, if it is wanted, needs its own measure of what its protocol accepts and is not part of this phase.

## Report (2026-12-01)

- **Result**: done, local, not pushed; the product is `lico 0.9.25`, the guide 1.66.0. The words and the rules are in the sections above; this section says what was run and what was not.
- **The real program** (two billed turns of the owner's, the plan's table above): the block of embedded context is read and kept, a later note that says it replaces the first is the latest, a stdio MCP server in `mcpServers` is started and called with no permission request, the start note of the program has a shape nobody knows. The files of the measure are in the private scratch directory named above; the throwaway conversation `c9c2ca05-e0ef-43b8-82fb-17c0d766f689` may be deleted by the owner.
- **Tests added**: 7 in Rust (`agy::tests::note` 3: once with the first prompt and in front of the words, the inputs that waited for the conversation to open and a stored conversation, a refused prompt gives the note back and a taken one does not; `agy_store::tests` 2: the whole text and not the first block, the one line of the note cut and nothing else; `bots::tests` 2: the words for agy in one line naming no tool, and Claude's note unchanged), 4 host tests with the doubles through the real host (`tests/test_agy_place_note.py`: the Bots place, a pin and an unpin, a pinned Bot made by `bot.pin` and a session in a folder that is no Bot's, the history without the note), and 32 for the measure tool (`tests/test_place_measure.py`, against a faithful double of the program). Each pins a relationship: what the program is sent and when, what the person reads afterwards.
- **Mutants**: 16 of 16 of the rules of this phase were caught, each by the test that names it (the gate on `embeddedContext`; the note given at every prompt, rebuilt at every input or never given back; the block after the words; the folder always known or never known; a pinned Bot told nothing; the tool named in the note; a line break in a folder name; Claude's note losing its tool; the reader keeping the note, reading the first part only, keeping the line of the note; the address of the note changed). 11 of 11 of the measure tool. The driver rebuilds the release binary after restoring the sources.
- **The whole suite** (the Cargo version changed, so it selects everything and ignores receipts): **864 tests in 186 files on 4 workers, 864 passed, 268.0 s, peak 975.9 MiB** (log in the private scratch directory). **That is over the owner's 180 s figure** and near the commit hook's 300 s limit: the first run was cut by that limit (four workers interrupted, the exit 137; no test failed) and the same command run again by hand passed; nothing was raised or bypassed. Clippy shows nothing new from this phase; its six errors are in `gui/editor/app.rs` and `llm/net.rs`, which this phase does not touch.
- **Not claimed**: the words of the real note were not tried with the real program (the owner's own try, G3, or one more tiny real turn on the owner's word); the clean-clone acceptance run is due (the Cargo files changed) and waits for the owner's word; nothing is pushed or merged; agy still cannot pin itself (P40).
- **Lessons**: the measure found what a plan made from the protocol alone would have missed (the store keeps the whole text in one field and the first block in another, so the first version of the reader would have shown the note as what the person said and lost the question); the note is made at the first words and not at the start, because a Bot made by `bot.pin` of a folder is written after its program started; a request id of the double may not contain a question mark; the key of a protobuf field is a varint, not a byte.
