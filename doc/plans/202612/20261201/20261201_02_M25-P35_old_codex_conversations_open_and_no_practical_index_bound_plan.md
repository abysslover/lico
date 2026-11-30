# M25-P35 Plan: The Old Codex Conversations Open Even When Codex Will Not Resume Them, And The Index Has No Practical Bound

- Status: built and tested, local, not pushed (2026-12-01; open: the owner's hands-on check G3 with the real account; the owner's words of 2026-12-01 in the chat: "the bound of the index: if there is no big problem for the performance, make it almost unlimited; and I am opening things like the Codex conversation of a month ago (01a15caa) and they seem not to open"; the branch prefix `phase/M25-P35-` is taken from those words, as P33's was from "proceed" and P34's from the answer to OD-178)
- Version: 1.1.0 (this document's own version; the product is `0.9.19` since the last step, the owner's rule of 2026-11-28: every phase raises the patch by one)
- Branch: `phase/M25-P35-old-codex-conversations-open` from `f64a389` (the tip of M25-P34; local, nothing is pushed without the owner's word)
- Approved: the owner's chat words of 2026-12-01 (above)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P34](20261201_01_M25-P34_cards_for_the_compressed_codex_conversations_plan.md) (the compressed conversations are cards now; the owner clicked some and none opened)

## Why (what was found, 2026-12-01)

The four conversations `01a15caa-...` of 2026-10-21 are cards since P34 (compressed Codex records, made by the Codex of a review tool, `originator` `tri_cohort_visual_review`, `model_provider` `cohort-openai-https`). A click on one made nothing open. Measured, read-only, with the real programs and no sign-in (nothing leaves the machine):

1. The installed Codex (0.172.0) **does find and read the compressed record**, and answers `thread/resume` with an error at once: `modelProviderNotConfigured`, "This chat uses model provider cohort-openai-https, which is no longer configured. Restore this provider's configuration to continue." The real `~/.codex/config.toml` has no such provider. **330 of the 2,437 Codex records of this machine** name it (the rest name `openai`).
2. The host **ignores a failed `thread/resume`**: `codex.rs` answers only a thread that came back, so the session is never ready, the creation waits its 10 s (`READY_WAIT`) and answers `busy` ("the host could not start the session just now; try again in a moment"); the window shows nothing and no session is made. Through a private host with the real `codex`: `session.create` -> `busy` after exactly 10.0 s. It is the same for a plain record that Codex refuses; P34 only made the cards visible.
3. The title of these cards is the fallback ("codex 01a15caa-1..."): the first question carries images, one line of 3 to 6 MiB, past the 512 KiB the head reads (the bound stays: reading further for every card is not approved).

The cap of the index (`MAX_SCAN_FILES` 2,500, `LIST_MAX` 20,000) would leave the oldest conversations out of the list as soon as this machine passes 2,500 Codex records (2,437 now). The owner: almost no bound if the performance allows.

## What the owner will be able to do

1. See **every** conversation of a home in Chats, however many (the bound becomes 100,000 records for each home, the walk the same), and see the list stay as quick as before.
2. Click a card that Codex will not resume and get a **tab that shows what was said** (the end of the conversation, read-only) with Codex's own words as a line of the record, e.g. `[Codex would not continue this conversation: This chat uses model provider ... which is no longer configured. ...]`, instead of ten seconds of nothing. The tab is a disconnected one, as after a lost program: sending a message in it asks Codex again and says the same line again, quickly. **`Continue in...`** on the card hands the conversation over to another program (or to a new Codex session with the provider that is configured) as before.

## Design (the lead's defaults; the owner may change any)

- **D1 The bound is a number the host can be given.** `MAX_SCAN_FILES` is 100,000 and `LIST_MAX` is 100,000. `lico host --chats-scan-max N` (default 100,000, at most that) lets a test or a small machine keep fewer; the tests of the old bound (`tests/test_chat_index.py`, `tests/test_chats_subagents.py`) start their host with `--chats-scan-max 2500` and pin exactly what they pinned (not weakened), and one new test pins that the default keeps a home of 2,600 records whole. Cost: one index entry is about half a KiB (100,000 entries about 50 MiB, reached only by a home that big); the first listing reads each head once (1.6 ms for a compressed record, measured: 2,437 records in 3.8 s) in the background thread of `prewarm`; a later listing only looks at the files; measured on a synthetic home of 100,000 records (step 2).
- **D2 A refusal of `thread/resume` is an answer, not a silence.** The reply with an `error` and no thread marks the link `refused` and puts the program's own words in the record. The wait of the creation sees it and does not wait out the 10 s. For a creation **from a card** (`start_with_resume`) the session is left **disconnected** with the transcript that was seeded before the program started, and the creation answers ok (the same state as a tab whose program was lost, or an agy card before its first input); a reconnect (`session.resume`, which the window asks for when the person sends a message in a disconnected tab) that is refused answers `busy` at once, with the same line in the record. A refused `thread/start` of a new session answers `busy` at once as it did after 10 s. No new error code (the protocol does not change).
- **D3 Nothing else changes.** The head bound of 512 KiB, the bounds of P20 and P34 (2 GiB, 8 MiB window, 256 MiB for the tab), the files of Codex (nothing is written, moved or deleted, nothing is decompressed to a file), the follower. The card of such a conversation still carries the fallback title when its first question is over the head bound (said in the report, not changed).

## Steps

**P35a - the bound of the index** (`chats/`, `host.rs`)
1. [x] (2026-12-01) `chats/mod.rs`: `MAX_SCAN_FILES` 100,000, `set_scan_max` / `scan_max()`; `chats/index.rs`: `LIST_MAX` 100,000, `newest` uses `scan_max()`; `chats/seed.rs`: the search budget uses it; `host.rs`: `--chats-scan-max N`.
2. [x] (2026-12-01) The tests of the old bound start their host with `--chats-scan-max 2500`; one new test: the default keeps 2,600 records whole (`left_out` false); one Rust test for the clamp of a bound that was asked for, and a compile-time check that the walk bound is at least the index bound.
3. [x] (2026-12-01) Measure on a synthetic home of 100,000 records (private scratch): the time of the first listing, of a later one, and the memory of the process (a private test host, `session.chats`; the figures are in the report).

**P35b - the refusal** (`codex.rs`, the simulator)
4. [x] (2026-12-01) `codex.rs`: `Link.refused`, the line of the record, the wait of the creation, disconnected + ok for a creation from a card, `busy` at once for a reconnect and a new session.
5. [x] (2026-12-01) The Codex double (`src/host/adapters/codex/simulator.py`) refuses `thread/resume` and `thread/start` with `--refuse-thread`; one Python test: the click on a card opens in about a second, the tab holds the end of what was said and the line with the words, no program is left, a message sent says the same again at once.
6. [x] (2026-12-01) The real check: a private host with the real `codex` and a copy of a real record of the refused kind: the creation answers in about a second, the record of the session has the seeded end and the words of Codex (counts and a line only).

**P35c - the check and the documents**
7. [x] (2026-12-01) Mutation checks on the new lines; the changed-files suite; `~/bin/lico` rebuilt.
8. [x] (2026-12-01) Documents (`CHANGELOG`, the manual, the survey note, the plan with its report), and the product `0.9.19` (`Cargo.lock`, the host's `Cargo.toml`, `README.md`, `tests/test_control_parity.py`, `tests/test_single_executable.py`).

## Acceptance

| Acceptance | Checked by |
|---|---|
| A home keeps every record up to 100,000; a host started with a smaller bound keeps the newest of that many and says `left_out` | the Rust test of `newest`, the Python tests of the old bound (host with `--chats-scan-max 2500`) and the new one (default keeps 2,600) |
| The first listing of 100,000 records and a later one take the time and memory the report gives | the synthetic home of step 3 |
| A click on a card whose `thread/resume` Codex refuses answers ok in about a second, the tab shows the seeded end of the conversation and Codex's words; no process is left | the Python test with the double, and the real check of step 6 |
| A message sent in that tab and a new session whose `thread/start` is refused answer `busy` at once, not after 10 s | the same tests |
| A resume that Codex accepts is unchanged | the existing tests of the resume paths (run in the suite) |

## Personal data and security

- Read-only on the owner's records (a private copy of one record, in `private/scratch`, is what the real check opens; no sign-in, no turn, nothing leaves the machine). Counts and the program's own refusal text only in the report; fixtures use `/work/proj`.
- The program's words go into the record through the same `sanitize` and length limit as every other line of the provider.

## Manual inspection

The owner's own: the card `01a15caa` opens a tab with the end of the conversation and one line of Codex's words; `Continue in...` on it works; Chats lists every conversation (G3, the real program and account).

## Not in this phase

- Making Codex resume a conversation whose provider is not configured (adding the provider to the owner's `config.toml` is the owner's: the name is `cohort-openai-https`).
- Reading past the head bound to find the title of a card whose first question carries images.
- The refusals of Claude's resume (the same wait may exist there; not measured).

## Report

**Done (2026-12-01, local, not pushed; product `0.9.19`).**

1. **Why the card did not open** (measured, read-only, the real Codex 0.172.0, no sign-in): Codex reads the compressed record and refuses `thread/resume` with `modelProviderNotConfigured` because 330 of the 2,437 records here were made with the provider `cohort-openai-https`, which `~/.codex/config.toml` lacks (the rest name `openai`). The host ignored the error and answered `busy` after the ten seconds of `READY_WAIT`. Now: the program's words go into the record, the wait ends at once, and a click on a card opens a disconnected tab with the seeded end of the conversation and those words; the reconnect, the rebind and a refused new session are `busy` at once. Real check through a private host: `session.create` ok in 0.2 s (before `busy` after 10.0 s), state `disconnected`, the end of the conversation and Codex's words in the tab.
2. **The bound of the index**: 100,000 records for each home (was 2,500; the walk 20,000), `lico host --chats-scan-max N` for fewer. Measured on a synthetic plain home through a private host:

| Records | First listing | Later listing | Host memory |
|---|---|---|---|
| 50,000 | 0.98 s | 0.24 to 0.27 s | 85.5 MiB |
| 100,000 | 1.90 s | 0.53 to 0.55 s | 161 MiB |

   A compressed record costs about 1.6 ms in the first listing (the 2,437 of this machine: 3.8 s), in the background at the start of the host; for 100,000 compressed ones that is an estimate of about 160 s, not a measurement. No performance problem was found, so the bound stays at 100,000.
3. **Tests**: 1 Rust, 2 Python new (3 under the 100 of a turn); 104 + 1 Rust unit tests of `chats` and the Python files `test_codex_refused_thread.py`, `test_chat_index.py`, `test_chats_subagents.py`, `test_chats_compressed_codex.py` (9 passed on a fresh release build). Mutation checks: 17 changes, 15 caught by tests (the unwrapped `start` survived at first and is caught since the rebind check was added), 1 refused by the compiler (the walk bound made smaller), 1 with no observable effect (the seed's search budget; put back to the plain constant). Clippy: no new warning on the touched lines (the errors and warnings it reports are in other files and were there before).
4. **Not done**: the head bound of 512 KiB (a card whose first question carries images keeps the fallback title `codex 01a15caa-1`); Claude's resume (same wait, not measured); the owner's hands-on check G3 with the real account; the provider restore in `~/.codex/config.toml` (the owner's) or `Continue in...`.
