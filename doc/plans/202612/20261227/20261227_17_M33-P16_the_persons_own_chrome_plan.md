# M33-P16 Plan: The Person's Own Chrome

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P16-the-persons-own-chrome`
- Approved: the owner's words of 2026-12-27: work on outside sites is done through Claude in Chrome, in the Chrome the owner has open; a session that hears "browser" must not answer that it has no such tool, so the tools, the skill and the documents say it; and the sign-in at Google that is refused in the browser tab is a problem to be solved too
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The setting `claude_chrome`, off by default; a local session of Claude is started with `--chrome` when it is on | `components/host-fs/src/host_settings/theme_tests.rs`, `tests/test_claude_adapter.py` |
| S02 | The line `Claude may use my Chrome` under More, Settings, and `lico settings --claude-chrome` | `src/host/gui/src/gui/menu_tests.rs`, `tests/test_menu_tree.py` |
| S03 | The button "Open in your own browser" and the sentence about a refused sign-in | `src/host/gui/src/gui/browser_outside.rs` |
| S04 | The words for the agents: the instructions of the tools, the skill `lico`, the manual | tests of `src/host/hostd/src/mcp.rs` |

## Personal data & security

Lico reads nothing of the person's Chrome: no profile, no cookie, no password. The way goes through the extension the person installed and its own permissions. The switch is off in a new installation. The browser tab of Lico stays separate and is not disguised as another browser.
