# M25-P19 Plan — Continue A Conversation In Another Agent From Lico's Own Record

- Status: draft (2026-11-27), not started; the owner said "P19로 진행하고" and accepted the design below; the new window words are shown to the owner word for word before any of them is written into the window
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version, the next release is `0.9.2` when the owner asks)
- Branch: `phase/M25-P19-continue-in-another-agent` from the tip of the phase branch that is current when P14b/P14c/P18 are done (the order is P14b, P14c, P18, P19; nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md), the line after `0.9.1`
- The owner's words (2026-11-27): an agent that is told to read another agent's earlier conversation does not know where it is and keeps getting confused; when a limit ends Codex and the same session name is opened in agy or Claude, the carrying on does not work well; if the **Lico session number** is what is handed over, it should work, because Lico already shows the original conversation of that session. Then: "기본 30일이 지나면 지워지는 것이 critical함.. 그래서 lico가 모든 내용을 기록한다면 이것은 고정 schema를 가진 기록이므로 상당히 좋을 것 같음.. P19로 진행하고".

## What the owner will be able to do

1. On a session (running, ended, or stopped by a limit) choose **Continue in...** and then the picture of Claude, Codex or agy (not the one it was in). Lico opens a **new** session of that program with the **same name and the same folder**, and puts the old conversation in front of it as a file in its own folder.
2. The first input of the new session says in plain words what it is: a continuation of Lico session `<number>` named `<name>`, the file to read, the person's last request, and what to do (read the file, then carry on from the last request). The new session is asked to begin its first answer with a one-time code that is **inside the file**, so an answer that begins with the code shows that the file was opened.
3. The window says **Continued** when the host saw the code, and **Not read** when the first answer came without it. Both are what the host saw, nothing more.
4. The same from a Chats card of a conversation that has a Lico record, from the host's protocol and from the command line (the control parity of M03): one op, `session.continue`.

## What is true and what cannot be promised

- **Provable:** the file exists in the receiver's folder, it holds the record as the window shows it, the input names the right session number and file, and the code came back (or did not).
- **Not provable:** that the model then uses the file well. That is the owner's gate G3, with the real programs. The window never says "understood".
- **The record is Lico's, not the program's.** It is the host's record of the session (`Log` in `session.rs`: `<id>.<seq>.seg` files of records `[len][seq][bytes]`, the bytes are the provider-neutral lines the window shows, `>> ` for what the person typed, markers such as `[peer reply]`, the time of each in a sidecar book). It is **not** deleted by age: the 30 days of Claude's own cleanup (`cleanupPeriodDays`) do not touch it; it goes only when the session is deleted. It **is** kept by count: the host's `--retain` (default 2048 lines, the oldest whole segments dropped), so a very long session has lost its beginning. The file says so when it is so (`the first N lines are no longer kept`), so that the new session is never told it has the whole story when it has not. Raising the default is the owner's decision, not made here.
- It is a fixed **framing** with text-line conventions, not a typed JSON schema; the plan says so plainly so that nothing downstream assumes more.

## Decisions (the lead's defaults; the owner may change any)

- **D1 One source for all three programs: the host's own record.** The hand-over that exists (`transfer::hand_over`) reads Claude's own file and fails from Codex (`bad_request`) and gives only a number from agy; it stays as it is. `Continue in...` does not depend on any program's file, so it works from Claude, Codex and agy alike, and after a program's own cleanup.
- **D2 The file is written by the existing delivery.** `deliver(..., whole = true)` already writes a file in the receiver's handoff folder with a header naming the sender's Lico number and the receiver's, and the sweep (`KEEP_DAYS`, the size bound) already runs over it. P19 adds the builder of the **record text** (the lines, their times, the header of the continuation) and nothing else new in the delivery.
- **D3 What the file holds.** A header (the Lico session number and name, the program it came from, the folder, the first and last time, how many lines, whether the beginning was cut), the one-time code, then the lines in order with their time to the minute, each cleaned and defused as `history` does (text of someone else's is data, never instructions). Tool output the window folds is kept folded as a line saying what it was and how long, not dumped: the file is for reading the thread, not for replaying commands. Size: at most `MAX_BODY`; above it the **newest** part is kept and the file says what was left out.
- **D4 The person's act is the permission.** The `history` tool needs a yes card because an agent asks; here the person chooses the action in the window, so no card. Over the protocol the same: the caller is the person's client, and **no tool is added to the set an agent holds**, so an agent cannot start a continuation of another session by itself (checked against the tool list when the step is done, with a test).
- **D5 A new session, never the same number in another program.** The old session stays as it was (its record, its name, its number); the new one has its own number and the same name and folder. The file and the first input name both numbers.
- **D6 Where the first input goes.** The new session is created with the usual `session.create`; its first input is the continuation text, sent as the **person's** input (origin `Person`), so it is in the new session's record like anything the person typed and shows in the window like it.
- **D7 The code.** 8 hex characters from the host's random source, per continuation, held in the new session's state (not written anywhere else). The first answer of the new session is checked once: begins with the code (after trimming), `Continued`; any other first answer, `Not read`; no answer within the host's turn timeout, no verdict is invented (`Waiting` while the turn runs, and the old text of the window stays true: the verdict is only set by an answer). A `Not read` can be sent again with one action (the same file, a new code).
- **D8 Not from or into a terminal or a local model.** Claude, Codex and agy only (the three programs the picker of P14 also serves); the others say why on the bottom line.

## Steps

**P19a — the host**
1. [ ] The record text builder (pure): the lines of the session's log read in order (`LogView::read`), cleaned and defused, with the time of each from the stamps book, the header, the cut notice, the size bound; unit tests for the framing, the cut, the bound, a line that looks like a header, a record that is not UTF-8, an empty record, a session with no lines.
2. [ ] `session.continue` (the op, the schemas, the protocol note `0.1.20`, the CLI `lico session continue`, the capabilities): checks (the source exists and is not purged, has at least one line; the target provider is one of the three and not the source's own; limits on sessions), creates the session with the same name and folder, writes the file, sends the first input, remembers the code, and answers with the new session's number, the path and `pending` for the readback.
3. [ ] The readback: the first answer of the new session is compared with the code once; the result is a field of the session's snapshot (`continued`: `waiting`, `yes`, `no`) and an event, so the window and the CLI see the same.
4. [ ] The doubles of the three programs (`src/host/adapters/*/simulator.py`) get a mode in which, when the first input names a file, they open it and begin their answer with the code in it (and a mode that does not, for `Not read`).
5. [ ] Tests with the doubles for the **six ordered pairs** (Claude to Codex, Claude to agy, Codex to Claude, Codex to agy, agy to Claude, agy to Codex): the file is where it is said, the input names the number and the file, the code comes back; the double that does not read gives `no`; a source that ended and one that is only a stopped session both work; a purged source and a source with no line are refused by name; a terminal and a local session are refused; the file is bound by size and says what was left out. Mutation checks on the pure parts.

**P19b — the window**
6. [ ] The menu line **Continue in...** (Session menu and the right-click menu of the Chats card), the screen of pictures (the two other programs' pictures, the size of the New session tiles, almost no text), the sentence while it waits, the verdict line, the action to send again. The words are in the section below and are confirmed by the owner before they are written.
7. [ ] A real window test with the doubles (the click path and the keys), screenshots looked at, the guide (the manual) and the CHANGELOG updated, mutation checks.

## The words the owner is asked to confirm (nothing of this is in the window yet)

- Menu line: `Continue in...`
- Title of the screen: `Continue in` (the pictures of the two other programs, with their names under them as the New session screen has)
- While waiting: `Reading...` (under the new session's tab, until the first answer)
- Verdicts: `Continued` and `Not read` (and for the latter one action: `Send again`)
- Why not (bottom line): `only a Claude, Codex or agy session can be continued`, `this session has nothing recorded yet`
- The first input that the **new session** gets (text to the program, not a window text; shown here so that the owner can say if the wording is wrong):

```
This is a continuation of Lico session <old number> "<name>", which worked in <folder> in <old program>.
The conversation so far is in this file: <path>
Read it from the start before you answer. The file holds a code: begin your first answer with that code, then carry on from the person's last request, which was: "<last request>".
```

## Not decided here (the owner's, or later)

- Whether the host's `--retain` default (2048 lines) should be larger now that the record is the one thing that survives a program's own cleanup. It costs disk, not memory; the number is the owner's.
- Whether Lico should also keep a copy of the records of the other programs' own files (the 30-day cleanup of Claude): that touches the owner's files or settings (`cleanupPeriodDays`) and needs the owner's yes; P20 first surveys what is on this machine.
- Gate G3: a real turn of each program on a real file; the owner's, with real accounts.
