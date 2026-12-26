# M31-P07t Plan: A Session Renames Itself at Once

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07t-a-session-renames-itself-at-once`
- Approved: the owner's words of 2026-12-26: asked for a new name of the conversation, a session should know at once what to do, by a skill of Lico or another way, without confusion and long output
- Updated: 2026-12-26

## Why

An agy session has a limited key to the tools of Lico: `sessions`, `send`, `history`, `read_handoff`. The tool `rename` was not among them, and neither the text the program gets at its start nor the skill `lico` said how a session is renamed. So the agent searched for a command and tried several.

Measured on 2026-12-26 with the real `agy` 1.6.4 and a stand-in model on this machine (a home of its own, no account, no way out): the program shows its model no tool of a server that the host gives it, only the general tool `call_mcp_tool`, and it does not pass on the text of the server's `initialize`. The option `_meta.antigravity.eagerMcpServers` of the opening call puts the tools (`mcp_lico_rename` and the others) among the model's own, in `session/new`, `session/resume` and `session/load`.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `rename` is reached by the limited key. It names the caller itself and no other session | `src/host/hostd/src/mcp.rs`, `tests/test_agy_bot_tool.py` |
| S02 | The opening call asks for the tools to be shown at once; the description of the tool, which is what the model reads, says "Rename this conversation". The text of the server's start names it too, for a program that passes that text on | `components/agy/src/tests/servers.rs`, `components/agy/tests/contract.rs`, `src/host/hostd/src/mcp.rs` |
| S03 | The skill `lico` begins with a table: what the person asks, the tool, the command | `components/cli/src/skill_cli.rs` |
| S04 | `lico-agy 0.0.7`, `lico-cli 0.0.12`, `lico 0.10.57` | the gate of what changed |

## Not done

- A shell of an agy session is still not told where the socket of the host is (`LICO_SOCKET`): the owner's decision of M31-P01. The tool needs no socket.
- No turn of a real model was used to try it.

## Personal data & security

The key can do one thing more: change the name of its own session. It still cannot make sessions, answer a permission, or read the screen or the clipboard.

## Manual inspection

Restart Lico, open an agy session and write: "Change the name of this conversation to Test". The name changes in the list and in the tab, with one tool call.
