# M33-P19 Report: The Front of the Repository

- Status: done (2026-12-27); the owner's decision card 8 allows the commit, the push and the tag `v0.10.94`; the release stays a draft
- Release: `lico 0.10.94`
- Version: 1.0.0
- Plan: [M33-P19 plan](../../../plans/202612/20261227/20261227_23_M33-P19_the_front_of_the_repository_plan.md) (1.0.0)
- Branch: `phase/M33-P19-front-of-the-repository`

## What there is now

- **README in 13 languages,** each with a line that leads to the others, and the section "Support Lico" with the sponsor file.
- **A film of 20 seconds** (`doc/assets/lico-demo.mp4`, 1280x720; `doc/assets/lico-demo.gif`, 960x540): the memory in use, three agents in one window, one agent called by its name, the Call tab, the search, and the window closed and opened again.
- **The build command was wrong:** `cargo build` in `src/host/hostd` does not make the program `lico`. It is `cargo build --release --locked -p lico` at the root.
- **The numbers were old:** measured now, at rest.
- **A tag `v*`** builds the executable for Linux x86_64 and puts it with its checksum on a draft release.

- **What the person writes is always taken** (the owner's words of 2026-12-27, after a session of Agy took nothing more). Its answer had run for more than two hours, 15 messages stood behind it, and the line held 16. It holds 1024 now; the words of the person still go before the messages of others, into the turn that runs. The same line of a local model was as short and is as long now.
- **What stands in the input box is there again after a restart** (the owner's words of the same day): the text of each tab and the place of its cursor, also a syllable that is still being composed. It is written within about a second and when the window ends.
- **Pictures go to agy and Codex sessions too** (the owner's report: "그림 붙여넣기가 안되는 세션이 생김", an agy session). The window took them for Claude and local models only. Agy 1.6.4 says in its first answer that it takes them, and the message of Codex has a place for them; both get the picture before the words.

## Measured at rest (RSS, `lico 0.10.92`, release build)

| Sessions | Window | Host |
|---|---|---|
| 0 | 26.0 MiB | 11.0 MiB |
| 10 | 26.1 MiB | 11.2 MiB |
| 100 | 26.1 MiB | 11.7 MiB |

These are synthetic sessions that say nothing. With three simulated agents the host holds 13.6 MiB. The programs of the agents themselves are not counted; a host in use for days holds more.

## Limits

- A picture in the input box is not kept over a restart, the text is.
- That agy and Codex are given the picture is checked with their stand-ins and with what the real programs say they take; no real turn with a picture was made.
- A session of Codex that is just being opened (about a second) still gives the text back to the input box instead of keeping it.
- The workflow has not run yet: it runs with the first tag.
- The sponsor link leads to a sponsor page only once GitHub Sponsors is turned on for the account.
- The twelve translations were not read by native speakers.

## Checks

- The whole suite with the release build: 1150 tests in 216 files passed, 137.7 s, peak 2.5 GiB of all workers together.
- Two runs before it ended before the first test, both for a fault of this phase:
  - The release build warned of a method that only tests called (`Conn::join` beside `Conn::join_with` in `lico-agy`); one method with `pictures` is left.
  - A unit test of the host did not compile, because a steer of Codex carries its pictures now; the test carries one too and holds it over the hand-over to another build.
- The suite of the first commit failed in one test: `test_a_shell_that_ignores_the_hangup_still_does_not_outlive_its_host` said that the shell lived on. It had ended (the test stopped waiting after less than 0.35 s of its 5 s): between `Z` and gone, Linux shows a process as `X` for a moment, and the test took that for alive. Seven test files count `X` as ended now. The moment itself was not caught again in 120 repeats.
- The suite of the second commit failed in one test of `lico-terminal`: it typed as soon as the word `hello` was on the screen, and the system hands out a word and its line break one after the other, so the echo came between them. The test waits for the cursor on the next line now. 1500 repeats then showed a second gap of the same kind (the end of the program told before its last line break, 3 of 1500); after both corrections 0 of 12000.
- 77 of 77 records of the design rules hold, every component receipt matches.
- Pictures for agy and Codex were checked with stand-in programs. The real programs were only asked whether they take pictures (they say yes); no real turn with a picture was made.
