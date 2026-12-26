# M31-P07w Report: A folder that does not answer

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #85, main at b957880e
- Version: 1.0.1
- Plan: [M31-P07w plan](../../../plans/202612/20261226/20261226_17_M31-P07w_a_folder_that_does_not_answer_plan.md) (1.0.0)
- Branch: `phase/M31-P07w-a-folder-that-does-not-answer`
- Verdict: pending (the owner's try)

## What a person sees

- A network folder that is not connected is refused alone, with a sentence. Everything else goes on, also when Lico starts while the folder is silent. When the folder answers again it is used again, with no restart.
- If the host does not answer for 6 seconds, the window says so with the seconds.
- What Claude answers in the middle of its work appears.
- An archived chat says the day it was last spoken in and keeps it.

## Before and after, with a real mount that stops

| | Before | After |
|---|---|---|
| Restart while the folder is silent | nothing answers | the state in 0.1 s |
| A terminal in another folder | waits for ever | opens at once |
| The silent folder itself | waits for ever | refused after at most 3 s, then at once |

## Not proven

The mount of the test is a file system of its own (FUSE), not `sshfs` or NFS; the kernel waits for all of them the same way. A mount that falls silent in the 0.2 seconds after its answer can still hold the one request that looks at it, and no other.

## Test

The gate of the two phases together: 953 tests in 197 files passed, 32 were skipped by their receipts; every receipt matches. The first run had four failures: tests that still expected an echo of `/compact` and the memory as the last column of a row. They were corrected to the new behaviour, and nothing in them was made weaker.
