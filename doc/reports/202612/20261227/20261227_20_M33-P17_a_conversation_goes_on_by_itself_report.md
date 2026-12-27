# M33-P17 Report: A Conversation Goes On by Itself

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #117, main at e65a62c5
- Version: 1.0.1
- Plan: [M33-P17 plan](../../../plans/202612/20261227/20261227_19_M33-P17_a_conversation_goes_on_by_itself_plan.md) (1.0.0)
- Branch: `phase/M33-P17-a-conversation-goes-on-by-itself`
- Release: `lico 0.10.92`

## What there is now

- **No compaction near the limit.** When an answer has ended, the session rests and the conversation holds 237k tokens (Claude, which compacts at 267k), 207k (Codex, window of 258k) or 300k (agy), the program is changed for a new one with an empty context. The session is the same: tab, name, folder, account, model, record.
- **The next message carries the end of the conversation,** about 20,000 tokens, and the path of the whole record. No turn is spent before it. The chat shows only the light green line.
- **What is written during the change waits** and goes to the new program. A window that has not heard of the change yet may still send.
- **It waits** for background work, an approval, a session that waits for the answer, and a goal of Codex.
- **A switch,** on by default, under More, Settings, and `lico settings --go-on off`.
- **`Esc stop`** is gone from the line of the keys.
- **The Dashboard icon** stands in the middle of the width of the window, in the size of the others, or right after the icons on the left where the window is narrow. Each group of icons has a ground of its own colour, in both looks.

## Limits

- One single answer that grows past the point of the program is still compacted by the program.
- Work that runs in the background for hours keeps the conversation where it is; the program may then compact.
- What is older than the last 20,000 tokens is known to the new context only through the record file.

## How long it takes

Measured with the installed Claude Code and Codex, a stand-in model on this computer, empty settings and no way out to the network: the change took 3 ms (Claude) and 63 ms (Codex) in the host, and the next message reached the model 0.11 s and 0.02 s after it was sent. With the person's own settings, plugins and servers a start takes longer. agy was tried with its double only.

## Checks

- The whole suite: 1149 tests in 216 files, all passed in 94.3 s; 77 solid records, every receipt matches.
- The first whole run had two failed tests and failed guards of the structure, and took 230 s. The new setting was read in `parts.rs`, which made a cycle with `ipc`: it is read in `ipc.rs` now. The test of the colour of a full Codex conversation switches the going on off, for that conversation now goes on by itself. `PeerTurn::owes_nothing` had no unit test and has one. No limit was raised.
- The Dashboard icon was looked at in windows of 1200 and 1920 pixels, dark and light: at 1920 it stands from 941 to 979, at 1200 right after the icons on the left.
