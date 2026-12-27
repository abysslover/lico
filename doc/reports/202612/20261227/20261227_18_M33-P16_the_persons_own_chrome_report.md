# M33-P16 Report: The Person's Own Chrome

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #116, main at 63e04575
- Version: 1.0.1
- Plan: [M33-P16 plan](../../../plans/202612/20261227/20261227_17_M33-P16_the_persons_own_chrome_plan.md) (1.0.0)
- Branch: `phase/M33-P16-the-persons-own-chrome`
- Release: `lico 0.10.91`

## What there is now

- **A switch, `Claude may use my Chrome`,** under More, Settings. With it a session of Claude on this computer is started with `--chrome` and has the tools of the extension "Claude" in the Chrome the person has open. It is off in a new installation. A conversation that is open gets the tools when it is closed and opened again.
- **Every agent is told what "browser" means.** The words the host gives a session at its start and the skill `lico` name the two browsers, which one is for what, and what to do when the tools are missing. They say to stop before a sign-in, a payment and a final post.
- **"Open in your own browser"** stands at the right end of the bar of a browser tab. After a sign-in page it opens the page that asked for it. When Google refuses a sign-in, the row under the page says so.

## Limits

- Only Claude has these tools. Codex, agy and a local model ask a session of Claude.
- A session on another computer does not get them.
- The browser tab still signs nobody in at Google. It is not made to look like another browser.

## Checks

- The whole suite: 1146 tests in 216 files, all passed in 131.8 s; 77 solid records, every receipt matches.
- The first whole run failed in two tests of the selection: `claude.rs` read the settings file itself, and so a change of the settings selected 66 test files where 61 are allowed. The switch is now read in `mcp.rs`, which reads the settings anyway and tells the session about the tools. The limit was not raised. A change of the settings module alone no longer selects `test_claude_adapter.py`; a unit test of `mcp.rs`, which it does select, checks the switch.
- With the installed Claude Code 2.1.358: a start with `--chrome` connects to the open Chrome and has 20 tools of the extension. No page was opened and no account was used for this check.
- The button and the sentence of a refused sign-in were looked at in the running window.
