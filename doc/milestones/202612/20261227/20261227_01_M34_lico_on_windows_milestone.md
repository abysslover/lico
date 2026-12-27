# M34 - Lico On Windows

- Status: proposal
- Version: 1.0.0
- Project: Lico
- Updated: 2026-12-27
- Follows: M33
- Asked for: the owner's words of 2026-12-27: a coming milestone reaches Windows, built and tested on a laptop of the owner
- Next gate: G1 (the owner's yes to the phases)

## Goal

The same `lico` opens its window on Windows 11 and runs the installed programs of the person there, with the same sessions, calls and records as on Linux.

## Done when

1. One `lico.exe` is built from the same tree, and the Linux build is the same as before.
2. The window opens, takes Korean input, and shows a conversation of Claude Code.
3. The host goes on when the window is closed, and a session is there again after a restart of the host.
4. Secrets are kept in the credential store of Windows, and Lico refuses where it is missing.
5. The unit tests of the components run on Windows; what is not tested there is written down.

## Phases

| Phase | What | Status |
|---|---|---|
| M34-P01 | What of the tree knows only Linux: sockets, process groups, terminals, screen, keyring; a list with the replacement of each | proposed |
| M34-P02 | The components without a screen build and pass their tests on Windows | proposed |
| M34-P03 | The host and the command line | proposed |
| M34-P04 | The window, the clipboard and Korean input | proposed |
| M34-P05 | Terminal and browser tabs | proposed |

## Out of scope

- macOS, a signed installer, updates by themselves.

## Personal data & security

The laptop holds data of the owner that is not of this work: only a folder of its own is written there, and no login of the owner is used in a test.
