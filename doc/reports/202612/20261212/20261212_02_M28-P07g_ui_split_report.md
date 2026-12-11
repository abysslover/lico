# M28-P07g Report: The Window's `ui.rs` Is Split Under 800 Lines

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_35_M28-P07_hub_ports_plan.md](../../../plans/202612/20261211/20261211_35_M28-P07_hub_ports_plan.md) (0.9.0, sub-phase P07g)
- Branch: `phase/M28-P07-hub-ports` (P07f is `1a02c27`)
- Program version: 0.9.69
- Approved: OD-222 A (2026-12-11)

## What was done

| Step | Result |
|---|---|
| Split | `src/host/gui/src/gui/ui.rs` (1,107 lines) is now `ui.rs` (644: `UiState`, the list items, the other methods of `App`), `ui_compose.rs` (343: `App::compose`, the one function that composes a frame and plans the scroll step) and `ui_pixels.rs` (140: `keep_rows`, `line_extent`, `rect`, `blit`, `blit_with`, `blend`). They are child modules of `ui` (`#[path]`), so no path of the rest of the window changed; `rect`, `blit` and `blit_with` are re-exported by `ui` for their callers. |
| Proof of the move | Every moved line was compared with the line it came from; the only text that changed is `super::` to `super::super::` where the module depth changed, and the visibility of `Mode`, `Lines`, `rect`, `blit` and `blit_with` (`pub(in crate::gui)`) that the new files need. |
| Size ratchet | The entry of `ui.rs` is removed from `tests/size_allowlist.toml`; `[files]` is empty, so no file of the repository is over 800 lines by exception. |
| Tests | 8 new (below). |
| Rest | 0.9.69 in the three packages, `Cargo.lock`, README and the two tests that pin the version, CHANGELOG, the milestone, the plan (0.9.0). |

No behaviour changed.

## Where each test went, and what is new

All 926 window tests stay where they were (`ui_tests.rs` is the child `tests` of `ui`). New, 934 in all:

- `ui_pixels_tests.rs` (6 unit tests): a transparent glyph pixel leaves the pixel as it was and a full one replaces it; a partly covered pixel is mixed per channel and ends opaque; a rectangle is cut at every edge and never written beyond the frame (the buffer in the test is longer than the frame); the scroll step moves the kept rows, clears the rows asked and the list column of the moved block; a step of no distance still clears that column; the rows a line reaches are the rows its blit draws on.
- `scroll_oracle.rs` (2 tests): a full frame makes the shades only text makes and leaves no pixel unwritten (the oracle compares two windows, so two windows that drew nothing would have agreed); every frame with a page in the main area is a full repaint (the second frame has the cause `First`).

## Mutants (the tests were tried against the code)

7 changes tried (script in the scratch folder of the day, `00002_m28_p07g_mutants`). **1 was killed at once** (the move of the kept rows, by the scroll oracle); **6 survived the first run**: the list column not cleared, a transparent pixel mixed, a subpixel glyph counted by `line_extent`, a page not forcing a full repaint, every other line skipped, a rectangle not cut at the bottom. These are gaps from before the move (the code was the same); the oracle compares two windows with each other. After the new tests **five are killed** (each run again; the skipped-lines one was first not killed by a test that counted differing pixels, because the pixels left unwritten differ too, and was sharpened to count the text's own shades). **One survives and is said: the subpixel arm of `line_extent`**. The window's glyph cache renders masks and colour only, so no test of this window can reach it; the arm stays as a guard (the blit has the same arm, "cosmic-text draws nothing for it either").

## Measured (one run each, same session, said as it is)

| | Before (the commit before, built again) | After |
|---|---|---|
| Cold window test build (peak of the `rustc` of `lico_gui`) | 1,020 MiB | 1,039 MiB (spread between runs about 30 MiB) |
| Build after a window edit (window tests) | 690 MiB, 3.94 s | 690 MiB, 3.39 s |
| Window tests | 926 | 934 |
| Release program | 15,895,280 bytes | 16,009,744 bytes (**+114,464, +0.72%**; `.text` 12,269,552 to 12,386,720, +117,168) |

A first cold-build figure of the session was thrown away: the largest process seen during that run was a foreign Python job, not `rustc`; the figures above are the `rustc` of `lico_gui` only, taken from the same samples.

## Not done, and said

- **The release program grew by 114 KB after a move that changes no code.** The profile has no LTO and 16 code units that are cut by module, so a new module changes the units and with them what is inlined; the program is stripped, so no symbol names the cause. It was not isolated (a build of each with one code unit would show it and costs two full builds). It goes to the build-size item of P08 with the other phases' figures (P06h +48 KB, P07d +0.58%, P07f +0.39%).
- The subpixel arm of `line_extent` is not tested (above).
- The system tests were not run (`cargo xtask system` runs no entry, a P08 item).
