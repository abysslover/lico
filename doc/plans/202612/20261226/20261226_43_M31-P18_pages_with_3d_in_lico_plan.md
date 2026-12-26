# M31-P18 Plan: Pages With 3D in Lico

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P18-pages-with-3d-in-lico`
- Approved: the owner's answer A to decision card 4 of 2026-12-26
- Updated: 2026-12-26

## Why

A page that draws with the graphics card (WebGL) stayed empty in the browser of Lico: the pinned release of the engine is built without it. The owner chose an engine built on his computer with WebGL, for every page.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The owner's setting file names such an engine with the word `gpu`; only then the fence opens the graphics card, and only to that engine | `engine.rs`, `profile.rs` |
| S02 | The smallest opening that draws, measured one path at a time | the report |
| S03 | A page that moves is shown at up to 30 frames in a second; the window let 10 through | `parted.rs`, measured in the window |
| S04 | The engine is set up on the owner's computer, and everyday pages are compared with the pinned release | the report |

## Not approved by the card

The built engine is not published. The profile, sign-ins and cookies of the owner's Chrome are not read. The sandbox of the engine stays on.

## Personal data & security

A page's drawing commands reach the driver of the graphics card, as in any browser with WebGL. The network goes through the guard as before; no file, port, environment or limit is added. Without the word `gpu` in the owner-only file nothing changes for anybody.
