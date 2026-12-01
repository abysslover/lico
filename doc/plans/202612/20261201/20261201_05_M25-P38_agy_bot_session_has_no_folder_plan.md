# M25-P38 Plan: A Bot Session Made From The Robot Has No Folder, Also With The agy Picture, So That An agy Tab Can Carry The Pin Switch

- Status: done (2026-12-01, `lico 0.9.24`, local, not pushed); a small fix of the window after the owner's report, so the plan was written with the work (as M25-P24 was); the branch prefix `phase/M25-P38-` is taken from the owner's words below; the owner's hands-on check (G3) is open
- Version: 1.0.0 (this document's own version; the product rises by one patch at the end of this phase: 0.9.24; the librarian P28c and the moving of a Bot with its folder P28d follow with 0.9.25 and 0.9.26)
- Branch: `phase/M25-P38-agy-bot-session-has-no-folder` from `1487878` (the tip of M25-P37 and its status documents; local, nothing is pushed without the owner's word)
- Approved: the owner's report of 2026-12-01 (below)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P37](20261201_04_M25-P37_pin_is_a_switch_that_moves_a_session_into_the_work_directory_plan.md) (the pin switch, published as PR #17)

## The owner's words (2026-12-01, kept whole)

"일단 claude나 codex는 되는 것 같은데 agy의 경우에는 탭이 안 보여서 못 눌러 봤음. 가장 최근 lico 내 agy에서 "너는 지금 lico 어디에 있지?" 라고 했을 때 뭔가 많이 찾아 보긴 했지만, 결과가 나온 것 같긴 함."

(In English: Claude and Codex seem to work, but with agy I could not press it because the tab was not seen. The latest agy in Lico, asked "where are you in Lico now?", searched a lot but seems to have come to a result.)

## What was found

1. **The switch is on the tab of a session of the Bots place (no folder) and of a pinned Bot, and on no other** (`gui/bot_switch.rs`, `has_switch`). Every agy session of the owner's host was in a folder, so no agy tab had it.
2. **An agy session could not be made in the Bots place from the window.** The picture of agy (`agy_session_start`) starts its session in the folder the left lists (the rule of `M23-P04d`, the Home scope included) and did not look at whether the wizard was the one of a Bot session (the robot of the toolbar, Ctrl+Shift+N, "New Bot session", which says "it gets a scratch workspace of its own, not a folder"). The pictures of Claude and Codex of the same wizard honour it (`one_touch` takes no folder for a Bot session). So no way in the window led to an agy Bot, and the switch of P37b could never be seen on an agy tab.
3. **Probes, private (a private host and window with the doubles of the programs, and a private host with the real program; nothing of the owner's was touched).** With the doubles an agy session of the Bots place has the switch, a slide puts it in the folder on the left and a slide back in the Bots place. With the real agy (1.5.21) a session that has had no turn at all (nothing is billed) is moved by a pin into a folder and back by an unpin with the same conversation (the host brings the program back and it loads the conversation again). So the move works for agy; only the way in was missing.
4. **What the agy did when it was asked where it is in Lico.** It searched with shell commands (the working folder, the environment, the files of Lico's own state) and its answer was right (its Lico session, its folder, that it is not in the Bots place, its account). It has no tool connection to the host (only Claude and Codex have one: `tools::issue`, `tools::issue_codex`) and it is not told where it is (said plainly in P37: Codex and agy are not told they are a Bot). That is not changed here (see the last section).

## What the owner will be able to do

Press the robot (or Ctrl+Shift+N), choose the agy picture, and have an agy session of the Bots place at once with the pin switch on its tab; slide it to put it in the folder the left shows, slide it back.

## Changes

- `gui/newsession_wizard.rs`: the pure rule `agy_start_folder(bot_session, listed)` (none for a Bot session, else the folder the left lists), used by `agy_session_start`; `bot_session_wizard()` is the one place that reads the wizard's Bot flag (`one_touch` uses it too).
- `tests/test_agy_tile.py`: the window test of the report (the agy picture of New Bot session: no folder, the switch on the tab, a slide puts it in the folder on the left with the same conversation); `gui/newsession_touch_tests.rs`: the unit test of the rule.
- The guide, `CHANGELOG.md` and the version `0.9.24`.

## Steps

1. [x] the window test that reproduces the report (the simulator of `agy acp` as the program), red against the old code and green after;
2. [x] the change (`newsession_wizard.rs`) and its unit test;
3. [x] mutation checks of the rule and of the wizard flag;
4. [x] the guide, the CHANGELOG and the version, the changed-files suite, the commit, `~/bin/lico` rebuilt.

## Not changed, said to the owner

- The agy picture of the plain New session keeps starting in the folder on the left (the owner's rule of `M23-P04d`).
- The terminal picture of the Bot wizard (a terminal is not a session of a program that can be pinned).
- That agy has no tool connection to the host and is not told it is a Bot: it can find its place by searching, as it did. A note at its start, or a tool connection through the protocol of `agy acp`, would be a later phase if the owner asks; it needs a measure of what the program accepts (the recorded `initialize` reply of the real program lists `loadSession`, `promptCapabilities` and `sessionCapabilities` and no `mcpCapabilities`; Lico passes `mcpServers: []` at every `session/new`, `session/load` and `session/resume`).
- The switch is not offered on a session that is in a folder (the host could pin it in place; the window does not offer it, as `P37b` decided).

## Report (2026-12-01)

- **The rule**: `agy_start_folder(bot_session, listed)` (none for a Bot session, else the folder the left lists) in `gui/newsession_wizard.rs`, used by `agy_session_start`; `bot_session_wizard()` reads the wizard's Bot flag in one place and `one_touch` (Claude, Codex, Local LLM) uses it too.
- **Evidence of the run (not the code read by eye)**: the window of the product against a private host with the double of `agy acp`, a project folder on the left: the agy picture of New Bot session made a session with no folder (`scratch`), the double started in a workspace of the host's own and not in the project, the tab of the session carried the switch (off), a click on it pinned the session in the project (the double was started again there with the same conversation and without a `session/new`) and the tab became pinned. The screenshot of that run shows the tab `B sbe671b` with the grey slide switch between the title and the close cross, the header `agy | idle | mode auto` and `Bots lico://bots` at the bottom right, the project folder on the left. Earlier, the real `agy` 1.5.21 in a private run directory: a session with no turn (nothing billed) was pinned into a folder and unpinned with the same conversation (`[provider reconnected]`).
- **Tests**: 1 Rust (`gui::newsession_touch_tests::the_agy_picture_of_a_bot_session_has_no_folder_and_the_one_of_a_session_keeps_the_folder_on_the_left`: four assertions on the rule and on the wizard flag) and 1 Python window test (`tests/test_agy_tile.py`, now 4 tests, 7 s). **Mutants** (the rule and the flag, each rebuilt and run): N1 the old code (the agy picture ignores the Bot flag): caught by the new window test (1 failed, 3 passed); N2 the folder always dropped: caught by the window test of the plain New session (the folder on the left must be kept); N3 the rule inverted (the plain start loses the folder, the Bot start keeps it): caught by the window tests of the same file; N4 the wizard is never a Bot session: caught by the new window test; N5 the rule inverted, for the Rust test: caught (1 failed). 5 of 5 caught.
- **The suite** (changed files; the Cargo version bump selects the whole): the first run was cut at the hook's limit of 300 s by the interrupt (the four `FAIL` lines of that log are the workers that were running when it came; nothing had failed), the second run: 747 tests in 171 files, all passed, 258.2 s; peak 999.2 MiB. The owner's figure of 180 s is over, as it is for every whole-suite run since `0.9.20`; the hook limit of 300 s was not raised.
- **Not claimed**: a real turn of agy in a session of the Bots place (the move of a session with no turn was measured with the real program; a billed turn was not needed for this change); the owner's own hands-on check; a clean-clone acceptance run (due before a merge, as the suite says; it is the owner's word).
- **What the owner tries**: restart the window on the new `~/bin/lico` (`lico 0.9.24`), press the robot icon (or `Ctrl+Shift+N`), choose the **agy** picture: the tab has the slide switch right of its title; slide it (the session goes into the folder on the left and becomes the first tab), slide it back (the Bots place).
