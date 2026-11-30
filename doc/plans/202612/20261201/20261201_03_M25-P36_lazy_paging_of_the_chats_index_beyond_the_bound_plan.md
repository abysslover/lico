# M25-P36 Plan: Beyond The Bound, The Chats Index Reads A Page Ahead Of The Scroll And Not The Whole Home Up Front

- Status: draft, kept as a draft by the owner's answer B to the card OD-181 (2026-12-01): nothing is built until a home reaches about 50,000 records (2026-12-01; written from the owner's words in the chat after P35: "to go over 100,000, read lazily: do not read everything first, read a page when it comes near"; nothing is built; the branch prefix `phase/M25-P36-` is NOT approved: the question is a card OD-181 on the dashboard, see "Questions")
- Version: 1.0.0 (this document's own version)
- Branch: `phase/M25-P36-lazy-chats-index` from `96a51e9` (the tip of M25-P35; local, nothing is pushed without the owner's word); not created yet
- Approved: not yet
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- Follows: [M25-P35](20261201_02_M25-P35_old_codex_conversations_open_and_no_practical_index_bound_plan.md) (the bound is 100,000 records of a home, measured; the owner: beyond that, lazily)

## Why (what P35 measured, and what the owner proposed)

P35 raised the bound of the index from 2,500 to 100,000 records of a home and measured it through a private host on a synthetic home of plain records:

| Records | First listing | Later listing | Host memory |
|---|---|---|---|
| 50,000 | 0.98 s | 0.24 to 0.27 s | 85.5 MiB |
| 100,000 | 1.90 s | 0.53 to 0.55 s | 161 MiB |

Where the cost stands today (`chats/index.rs`, `chats/mod.rs`): (1) **every listing walks and `stat`s every record of the home** (linear: 0.54 s at 100,000, so about 5 s at a million); (2) **the first listing reads the head of every record** (1.6 ms for a compressed one, so about 160 s for 100,000 compressed ones, in the background: an estimate); (3) **the index holds every head** (about 1.6 KiB a record, 161 MiB at 100,000); (4) `collect` builds the items of all homes and pages them afterwards (`offset`/`limit` of `session.chats`), and the sub-agent rule (`kin.rs`) and the scopes (a folder, a text) look at the whole set. This machine has 2,437 Codex records: none of this matters here. The owner's proposal for a home beyond the bound: **do not read everything first; read a page when the scroll comes near.**

## What the owner will be able to do

A home of a million records lists its newest page at once and each next page as the scroll comes near, with no long first listing and a memory that follows the pages that were looked at, not the size of the home. A home within the bound (every home on this machine) behaves exactly as now.

## Design (the lead's defaults; the owner may change any)

- **D1 Hybrid, the threshold is the bound of P35.** A home with at most 100,000 records is read as today (exact totals, folder scopes, text search, the sub-agent rule on the whole set). Above it the home is in **lazy mode**. The owner's words were about going beyond 100,000, and the eager way is measured and good to there; nothing in it is changed.
- **D2 Two layers in lazy mode.** A **name layer**: path, size and time of every record, no head (to be measured; expected a few hundred bytes a record), refreshed in steps: a directory whose time did not change is not listed again (a Codex record that went cold is compressed and then does not change; a conversation that goes on writes a plain file again, which changes its directory), the newest days are always looked at again. A **head layer**: the head of a record is read only when its page is asked or is the next one (a read-ahead of a few pages by a thread of its own, one at a time, niced), kept in a bounded cache (for example 20,000 heads, the least recently used let go).
- **D3 The order stays newest first** by the time in the name layer, so a page is the same page as in the eager mode.
- **D4 Totals.** In lazy mode `total` is the number of cards known so far and the reply says that it is not final (`has_more`, which exists, and one new optional field, `exact: false`, which an old window ignores). The window pages by page number from `total` (`gui/sidebar_chats.rs`): it must accept a total that grows (the next page is asked when the last known page is reached). A protocol field is new: the control parity tests and the guide change with it.
- **D5 Scopes and text in lazy mode.** A folder scope and a text search read heads newest first until the page is full, or a time slice (for example 2 s) ends, or the name layer is passed; the reply says `has_more` when it stopped early. No scan of a home beyond the slice.
- **D6 The sub-agent rule in lazy mode (`kin.rs`).** A record that says it is a sub-agent is no card whatever the rest; a "Deleted" card for sub-agents whose parent is gone is made only when the parent cannot be among the records not read, which in lazy mode is never said: no such card is made (as for a home with `truncated` today). So a page never shows a record that is no card, and the count of sub-agents of a conversation covers the heads read so far (stated in the guide).
- **D7 Nothing else changes.** The files of the programs (nothing is written, moved or deleted), the head bounds (512 KiB for Codex, 64 KiB for Claude), the decoder bounds of P20 and P34, the follower, `lico records chats` (it reads a home whole by design, and says so).

## Steps (when approved)

**P36a - the name layer** (`chats/index.rs`): the stat-only walk, the directory times, the threshold, the eager path unchanged below it; Rust tests on a fake home with the bound set low (`--chats-scan-max` becomes the threshold of the test).
**P36b - the head layer and the pages** (`chats/index.rs`, `chats/mod.rs`): heads on demand with the cache, the read-ahead thread, `exact`, the folder/text slice; Python test through the real host with a home above a low threshold: the first page is listed without opening every head (counted by the files the host opened), the next page appears when asked, the order equals the eager order, a record that changes meanwhile moves to the front.
**P36c - the window** (`gui/sidebar_chats.rs`): a total that grows, no "page x of y" claim while `exact` is false; the window test.
**P36d - measure and document**: a synthetic home of 1,000,000 plain records (private scratch): the time of the first page, of the next, of a later listing, the memory of the host; the changelog, the manual, the parity tests, the product `0.9.20`, the report; mutation checks on the new lines; the changed-files suite.

## Acceptance (planned)

| Acceptance | Checked by |
|---|---|
| A home within the bound is listed exactly as before (items, totals, scopes, sub-agent rule) | the existing tests of the index and of the lists, unchanged, run in the suite |
| A home above the threshold lists its first page without opening the heads of the whole home | the Python test counting the files opened by the host |
| The pages above the threshold are the pages of the eager order | the same test against an eager host over the same home |
| The window asks the next page when the last known one is reached and does not claim a final total while it is not exact | the window test |
| A million records: the first page in under a second and the host memory follows the pages looked at | the synthetic home of step P36d (the figures go to the report) |

## Personal data and security

Read-only on the records, nothing new is stored on disk (the layers are memory only), the same sanitising of what a head says. The read-ahead is bounded (one thread, one page at a time, a cache bound) and niced, so it cannot starve the host.

## Manual inspection

The owner's own: on a machine whose home is above the threshold (a test host started with a low `--chats-scan-max`, or a real home that grew), `Chats` shows the newest page at once and the next ones as they are reached (G3).

## Questions (dashboard, not here)

OD-181 (2026-12-01): build this now, keep it a draft until a home nears the bound, or lazy for every size. **Answered B by the owner at 08:29 on 2026-12-01: keep it a draft, build it when a home reaches about 50,000 records.**

## Not in this phase

- Changing the 100,000 of the eager mode, the head bounds, or anything of the files of the programs.
- A database or any file index on disk (memory only, as P35).
- The conversation archive (`lico archive`) and its pace.

## Report

(not started)
