# M31-P13 Report: The Goal of Codex, and a Conversation That a Terminal Has

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #93, main at 7d46372c
- Version: 1.0.1
- Plan: [M31-P13 plan](../../../plans/202612/20261226/20261226_33_M31-P13_codex_goal_and_terminal_plan.md) (1.0.0)
- Branch: `phase/M31-P13-codex-goal-and-terminal`
- Verdict: pending (the owner's try after the next start of Lico)

## What a person sees

- `/goal TEXT` in a Codex session gives Codex a goal, and it works on by itself. The line under the conversation ends in `on its goal`.
- When the goal stands still the line says why, for example `The goal stopped at the usage limit`, and `Continue the goal` sets it to work again. `/goal resume` does the same.
- `Stop` pauses the goal, so no new turn begins by itself after it.
- `/persistent` or `/persistence` lets Codex work on for long on the same model; `/persistent off` goes back. It is there for the models that have it.
- A conversation that is open in a terminal says in the box what to do: close it there, and about a minute later it goes on in Lico.
- In a terminal tab the wheel moves the conversation of Codex, three lines a step, and leaves the box alone.
- A conversation you come back to stands there at once, at its end.
- Your sessions find a Codex, Claude or agy that you started in a terminal tab, write to it and read its screen.
- `[index.html](file:///...)` in an answer is the underlined word `index.html`; a click opens it.

## What was wrong

- The words `/goal` and `/persistence` went to the model as text. They are commands of the terminal program of Codex alone; its `app-server` has requests for them, and Lico sends these now.
- A goal stopped at the usage limit stays stopped until the person sets it active again. No program looks by itself whether usage is back, so a goal could say `usageLimited` with usage left.
- An idle window was not drawn again when only the holder of the conversation changed. It is now.
- Codex in a terminal asks for the wheel itself. Lico sent arrow keys, and Codex took them as a walk through the earlier inputs. With `--no-alt-screen` the lines that Codex pushed off the top were thrown away; they are the history of the terminal now.
- At each visit a long conversation was asked for again page by page and drawn after each page.
- An agent in a terminal was in no list a session could read, and the Enter after a text was taken by Codex as a new line of a paste.
- Links to files worked since 0.10.64, but the whole address stood in the text and nothing said that it can be opened.

## Measured with the real program (Codex 0.180.0, a stand-in model)

- A goal works on by itself, makes no call after it stopped at the limit, and goes on after one `/goal resume`.
- After `Stop` there was no further call.
- After closing and opening the session, the first turns of the goal had the permissions of the session.
- `/persistence` on and off changes the effort, and the model stays.
- In a terminal tab of a real window: the wheel went back through 14 turns and returned to the same screen, with and without `--no-alt-screen`.
- Text for an agent, five tries each: text and Enter together were never sent; a paste and then Enter was sent every time, by Codex and by Claude Code 2.1.358.
- Coming back to a long conversation: about 0.2 seconds and one drawing, before 0.9 to 1.3 seconds in steps.

## Limits

- A goal does not begin again by itself when the usage limit is reset: the person presses the button.
- Codex keeps a conversation for one minute after its terminal was closed; Lico cannot shorten this.
- Not tried with a goal: Codex on another machine, and the real model of the provider.

- The answer of an agent in a terminal does not come back as a message: the sender reads its screen.
- An agent in a terminal that shows a question would take a text as the answer to it. The instructions say to look first; Lico does not find this out by itself.

## Test

- 1097 tests of 208 files passed on the program that is published, with 15 test files at a time (118.5 s). The gate before it, with 5 at a time, passed too. Earlier gates of the phase failed 3 and 2 tests: one real defect (a command that names a conversation was taken for its holder), one wording that another test uses as a mark, and one form of test code that is not allowed. All are repaired.
- The unit tests of the window (829), of the host (454) and of the kernel (175) passed.
