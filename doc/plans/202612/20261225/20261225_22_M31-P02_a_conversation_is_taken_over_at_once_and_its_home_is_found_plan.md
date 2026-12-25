# M31-P02 Plan: A Conversation Is Taken Over At Once And Its Home Is Found

- Status: done
- Version: 1.0.1
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P02-take-over-at-once`
- Approved: the owner's words of 2026-12-25 (the limits found are repaired as the next milestone, and nothing running is stopped before that)
- Updated: 2026-12-25

## Why

Two limits of the take-over, measured on 2026-12-25 with `lico 0.10.24`:

1. A conversation that was written in the last 180 seconds is refused (`chat_running_elsewhere`), whoever wrote it. The write alone was taken as the sign of a writer, because the provider programs hold no transcript file open. So a session ended in another program a moment ago cannot be continued in Lico for three minutes.
2. `session create --resume ID --cwd DIR` with no account goes to the default Lico account, where a conversation of the person's own home is not found (`No conversation found`). It needed `--account native-claude`.

A third limit showed while this was read: while a Claude process of another program runs in the folder, every conversation of the folder written after that process started stays refused, because nothing said which conversation the process holds.

## What was measured first

Claude Code 2.1.358 keeps a record of each of its processes in its home, `sessions/<pid>.json`. Measured in a private home with a made-up key and an address of this machine that nothing answers (no model was asked, nothing left the computer):

| Question | Answer |
|---|---|
| Does the record name the conversation the process holds now? | yes: the number changed at each of two `/clear` and at `/resume ID`, in the same process |
| Does a headless run write one? | yes (`entrypoint` `sdk-cli`) |
| What happens at the end? | removed at `/exit` and at a termination signal; it stays when the program is killed |
| How is the process told? | `pid`, `procStart` (the start time of its stat line), `pidDomain` (the machine and its pid namespace) |
| Does the program's own process follow its shell into another folder? | no: its folder stays the one it was started in |

So a record says something only together with the process list: its process runs here (same number, same start), has ended (a record left behind), or is counted elsewhere (another machine or namespace that shares the home).

One more fact decides the reach of this phase. The Claude sessions of Orca use a profile home of their own that shares the `projects` folder with the person's home by a link and keeps its `sessions` folder apart. Their records are therefore not in the home that keeps the conversation, and only the environment of a process says which home it uses. Reading that is a new kind of reading and is the owner's to decide (card OD-243); this phase reads the records of the conversation's own home only.

## What changes

**The write alone no longer refuses** when no program can be the writer. A chat is live by one of:

| Reason | When |
|---|---|
| `process_has_session` | a same-user `claude` or `codex` process that this host did not start names the conversation on its command line (as before), or Claude Code's own record of a process that runs here names it (new) |
| `process_in_folder` | such a process runs in the chat's folder and its own record does not name another conversation (new). For a chat written in the last 180 seconds any such process counts (new: `claude -c` started after the last write may hold it); for an older chat only a process that started no later than the chat's last write (as before) |
| `recent_write` | the chat was written in the last 180 seconds **and** a writer cannot be ruled out: the process list or the records of its home could not be read whole, its folder is not known, a process of its provider has a folder or a command line that cannot be read, a record counted on another machine or in another namespace names it, its transcript is not kept on a disk of this machine, or it is of a program whose processes are not looked at (agy and the others keep the rule they had) |

A chat whose writer has ended is free at once. What cannot be read still never frees a chat.

**The home is found.** A creation that names a conversation of Claude or Codex with a folder and no account looks the conversation up among the homes of this machine. Exactly one home keeps it: the session runs there (the person's own home by its reserved id). None or several: the rule of a new session, as before.

What does not change: a chat open in a tab of Lico is Lico's own; a chat of another computer is not looked at; a process of another user is not looked at; nothing is sent to a running process of another program, and none is adopted (SES-07).

## Steps

| Step | What | Checked by |
|---|---|---|
| S1 | `components/chats/src/chats/held.rs` (new): the records of a Claude home read against the processes; whether a transcript is kept on a disk of this machine (the mount table) | the unit tests of the file: a record counted here, elsewhere, half written; the key file beside a record never opened; the deepest mount decides |
| S2 | `components/chats/src/chats/live.rs`: the three reasons as above; a process that has ended and waits to be collected, or that ended while it was read, is not a process whose folder cannot be read | the unit tests of `judge`, each line of the table above; the end-to-end file `tests/test_running_elsewhere.py` |
| S3 | `chats::homes_of` and its use at `session.create` (`new_session.rs`) | the end-to-end test: a conversation of the own home opens there with no account named, one of the default account and one no home keeps go to the default account |
| S4 | The end-to-end tests are brought to the new contract and are red against the program published before (`lico 0.10.25`) | the red run kept in the scratch folder |
| S5 | Version `0.10.26`, `lico-chats 0.0.4`, CHANGELOG, the manual, the protocol note, the component's specification, report | the gate, the publication checks |

## Acceptance

| # | Criterion | Checked by |
|---|---|---|
| 1 | A chat written seconds ago, with no program that can be its writer, is listed free and resumes | `tests/test_running_elsewhere.py` (first and third test) |
| 2 | While a `claude` process runs in its folder it is refused, by id and as the latest, and it resumes within seconds of that process ending | the third test |
| 3 | A record of a running process names its chat (`process_has_session`) and frees the other chats of the folder from that process | the second test |
| 4 | A record counted on another machine keeps the write refusing; a record left behind by an ended process holds nothing | the first test |
| 5 | A conversation of the own home opens there with no account named | the fifth test |
| 6 | The four tests of the new contract fail against `lico 0.10.25` | the red run |
| 7 | No file over 800 lines, suite budget unchanged, receipts match | the gate |

## Personal data and security

- What is read that was not read before: the files `sessions/<pid>.json` of a Claude home whose conversations Lico already lists (at most 512 files of 64 KiB, links never followed), the mount table of the host's own process, the machine's id and the host's own pid namespace (to tell where a pid counts; kept in memory, written nowhere). The key file beside each record is never opened: the reader takes files ending in `.json` only, and a test holds a key file beside the records it reads.
- What is not read: the environment of any other process, any file of a home that Lico does not already list, anything of another user's processes.
- Nothing is sent to a process of another program, and no record of the provider is written, changed or removed by Lico.
- The cautious side stays the default: every reading that fails keeps the refusal of a chat written in the last 180 seconds.
- The measure of the program's own records ran in a private home with a made-up key; no home, sign-in or conversation of the owner was used, and no running session of his was touched.

## Manual inspection

What: in the installed program, a throwaway Claude conversation made in a terminal, ended, and opened in Lico at once with no account named (`lico session create --kind claude --resume ID --cwd DIR`). Looks right when: it opens within seconds of the end and the earlier words are there. It needs the owner to start Lico again (the live host is never restarted by an agent), so it is owed until then, as the measure of M31-P01 is.

## Progress

- [x] S1
- [x] S2
- [x] S3
- [x] S4
- [x] S5

The inspection in the installed program is owed until the owner starts Lico again. The owner answered card OD-243 with A on 2026-12-25, after this phase was built: the reading of the two names is the next phase (M31-P02a), not this one.
