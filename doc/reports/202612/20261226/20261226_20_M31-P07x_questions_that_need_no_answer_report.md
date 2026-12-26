# M31-P07x Report: Questions that need no answer

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #86, main at 80fd141b
- Version: 1.0.1
- Plan: [M31-P07x plan](../../../plans/202612/20261226/20261226_19_M31-P07x_questions_that_need_no_answer_plan.md) (1.0.0)
- Branch: `phase/M31-P07x-questions-that-need-no-answer`
- Verdict: pending (the owner's try)

## What a person sees

- The only questions of agents are the decisions of the Dashboard. A new session, a picture of the screen and the clipboard need no dialog. `More > Settings > Requests of sessions: ask me` brings the dialogs back.
- An agent works on a hidden screen of its own. When it needs the person's real screen, a decision card says why; a yes counts for 15 minutes.
- A compaction asked for during a turn is said in the strip (`compacts after this turn`), is not asked for again, and is carried out also when a new version of Lico came in between.
- Where Claude Code compacts by itself, the strip says at how many tokens, and nothing is asked. Else the limit is 300k.
- A click on a notice of the desktop brings the window to that session.
- An empty conversation can be archived.

## The review

Four agents read the change, each from one side, and four others tried to refute what was found: 22 findings, all held, 21 different ones. All are fixed, each with a test where a test can show it.

- **What waits for a program (5).** An input of a local session was never taken off the list and would have been sent a second time. Codex takes no words into the turn that compacts, and ends a turn that runs for it: each now waits for the other in the host. A second `/compact` in one turn was forgotten. A Bot that came back by itself lost what waited. A compaction of an idle Codex session was not shown.
- **The yes to the real screen (5).** A second call with another reason showed the first reason. A note written to the answer started the 15 minutes again. A yes after a new version of Lico gave nothing and told nobody. A board that was set aside could give the number to another card. The limits of `create` were forgotten at a restart.
- **The window (6).** A click on `asks you a question` closed the question. The window that a notice starts opened another conversation, and did not follow the next host. Two clicks started two windows, and one click turned every window. A conversation that was opened again was asked about before its program had said its own point.
- **The programs (5).** An empty conversation of Claude Code was not archived (only agy was). The point was not asked for again after the person changed the setting. The window of one model, and sessions on another computer, did not get the setting. One new test could fail by chance.

## Not proven

- The click on a notice was tried with a stand-in for `notify-send`; the desktop of the owner is `notify-send 0.8.3` on X11.
- Codex and agy with their real programs: what waits is sent again as for Claude, tried with the simulators. That Codex takes no words into a turn that compacts is in the words of the installed 0.180.0, and was not run.
- That the window of one model goes before the general one is what the help of Claude Code 2.1.358 says; it was not measured.
- Several windows that all show their first screen all open a clicked session.

## Test

- The first whole run had 1110 tests in 216 files: 1105 passed, 5 failed (three on the list of the test files, two old ones that expected a question). The rules on what a module may name failed too, in 5 of 10 tests of `lico-xtask`. All were mended; no rule was made weaker.
- The second run took the files whose inputs had changed: 494 tests in 68 files, all passed, in 79 seconds; the other 154 files kept the receipt of the first run. Every receipt matches its inputs.
