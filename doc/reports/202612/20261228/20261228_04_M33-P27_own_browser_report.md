# M33-P27 Report: A Page In The Person's Own Browser, And The Skills A Session Does Not Load

- Status: done (2026-12-28)
- Published: 2026-12-28, pull request #127, main at 60da24f8
- Version: 1.0.1
- Branch: `phase/M33-P27-own-browser`
- Release: none (the program is newer than the published `lico 0.10.99` and keeps its number: 0.11.0 is kept for Windows)

## Asked for

Another session of the owner uploaded a video on 2026-12-28 and was stopped twice by the surroundings Lico gives a session. The owner had both passed on, so that the next session does not stumble there.

1. The tool could not open its sign-in page: `could not locate runnable browser`.
2. Skills that lie on this computer were not seen by the session, and nothing said that they are there.

## Causes

1. A session is given no display of the person, on purpose: a program with the display can read the keys and the screen. That stays so. What was missing is a way to hand over one address.
2. Each program loads the skills of its own folders only. `lico skill list` named those of Lico and of the project, and was silent about the rest.

## Built

- The operation `address.open` of the host (`src/host/hostd/src/address_open.rs`), on the local socket only, never on the HTTP door. It takes `http` and `https` addresses of at most 8 KiB, with no blank and no second line, and gives them to `xdg-open` (or `LICO_OPEN_CMD`). At most ten in a minute. Nothing is read back. The log keeps the site and never the rest, because a sign-in carries secrets there.
- `lico browser own URL`; `BROWSER="lico browser own %s"` before a command makes its sign-in page come up in the person's browser. The tool `pane` does the same with `open` and `kind` `own`.
- The skill `lico` says how a command-line tool that signs in is started, and not to look for a `DISPLAY`.
- `lico skill list` ends with the skills on this computer that the asking session does not load: the places and the names, without descriptions. `lico skill show NAME` prints one.
- The descriptions of the tool `pane` were shortened by as much as the new word needs: the list of tools of a session stays within its limit of 5,840 bytes.

## Limits

- The page was opened with a stand-in of the browser that wrote down what it was given, not yet in the owner's Chrome.
- A tool that ignores `BROWSER` has to print its address; then the session opens it with `pane`.
- A session bound to an account may not find the host by the command; the tool `pane` works there.

## Checks

- The real program in a home of its own, with a stand-in of the browser: an address by hand, one through `BROWSER` from Python's `webbrowser`, both unchanged to the last sign; a `file://` address refused; two lines in the log, with the site only; the list of skills with one that is not loaded.
- The unit tests of the host for the operation, the tool and the command line (59), of the command line (49) and of the core (185): all passed.
- The whole suite: 1,099 tests in 209 files, all passed, nothing skipped by a receipt. It took 223 s, over its limit of 180 s (117 s for M33-P26). Two renderings of another project held about 16 of the 24 cores, and the tests of parts that did not change were slower by about the same factor, so the load is the likely cause; it was not measured again on a quiet computer.
