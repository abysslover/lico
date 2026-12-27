# M33-P24 Report: Background Work Lives On

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #124, main at ba3096e4
- Version: 1.0.1
- Plan: [M33-P24 plan](../../../plans/202612/20261227/20261227_33_M33-P24_background_work_lives_on_plan.md) (1.1.0)
- Branch: `phase/M33-P24-background-work-lives-on`
- Release: `lico 0.10.99`

## What there is now

A conversation of Claude or Codex near its limit goes on in an empty context also while commands, sub-agents or watches run in the background. They go on, and their end comes to the new conversation, which knows what they are. Nothing is compacted and nothing is asked.

## How

The program is not changed. In Claude, Lico empties the conversation inside it (`/clear`, about 20 ms) and puts the end of the earlier one in without a turn. In Codex it begins a new thread in the same program (about 10 ms); the end of the earlier conversation goes with the next message or with the news that a command has ended. Without background work a new program is started, as before: that gives the memory back and takes up a new version.

## Limits

- A session of agy still waits for the end of its background work.
- One answer that grows past the point of the program is still compacted by the program.
- "Exit and Continue", chosen by hand, still ends the background work and says so.

## Also in this version

The owner's answers to three cards of 2026-12-27: all thirteen READMEs now say where the ready-made program is (a release can be older than the source), what a decision card on the Dashboard is, and that Lico finds model servers on this computer and over SSH. The steps of the download were followed with the public `v0.10.94`: the sums match and the program starts. The translations were not read by native speakers.

## Checks

- Real programs through a private host, with a stand-in model and no account: Claude Code 2.1.358 (0.12 s to the new context) and Codex 0.180.0 (0.04 s). In both a command went on, and its end began a turn of the new conversation, which had the hand-over once.
- Whole suite with the release build: 1152 tests in 216 files, 1151 passed. The one that failed (`tests/test_bot_slash.py`) waited for the double to repeat a typed `/clear`; since this phase the double answers it as the real program does, with a new conversation and no words. The test waits for that now and passes; the suite was not run a second time as a whole.
- Two tests of other parts hung on the speed of the computer and stopped the commit under load (`test_llm_dialog_follow_up`: a button was pressed where the frame before had it; `test_tool_send`: the record was read before the double had said the whole reply back, 4 of 120 times). Both wait for the right thing now; the product was right in both.
- Found by the new test and repaired: a task that ended right after the emptying had its turn recorded before the line `[new context]`.
