# M31-P18 Report: Pages With 3D in Lico

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #98, main at ae009920
- Version: 1.0.1
- Plan: [M31-P18 plan](../../../plans/202612/20261226/20261226_43_M31-P18_pages_with_3d_in_lico_plan.md) (1.0.0)
- Branch: `phase/M31-P18-pages-with-3d-in-lico`

## What a person sees

- A page with 3D (WebGL) draws and moves in a browser tab of Lico, when an engine with WebGL is named in the owner-only `browser.json` with the word `gpu`. Everything else about the tab is the same.
- The row under the page says `your own engine`.
- A page that moves is shown at up to 30 frames in a second. The window let 10 through before, for every page.
- A click on a web address in a conversation, left or right, asks where to open it: `Open in Lico`, `Open in your own browser` or `Copy address` (the owner's message of the same day).
- The last line of the window names each program once, `Claude 5h:… Wk:… | Codex 5h:… Wk:… | Agy 5h:… Wk:…` (the owner's message of the same day). The host lists a program once for each account and once without an account of Lico's; the window now takes what was said last and leaves the names out.

## What was measured (Moli 1.1.36 built with WebGL, an NVIDIA card, a busy computer)

| | Pinned 1.1.25 | Moli 1.1.36 with WebGL |
|---|---|---|
| A 3D face in the window | empty | there after 5 to 21 s (up to 53 s on a very busy computer), 14 to 30 frames/s, about 670 MiB |
| A very long encyclopedia page, loaded | 17 to 20 s | 24 s |
| An ordinary encyclopedia page, loaded | 4.2 s | 2.6 to 3 s without `--realtime`, not measured with it |
| A search page, a code page, a news page, a documentation page | right | right, and the sizes of letters on a portal page are nearer to what they should be |

The smallest opening of the sandbox that draws: `/etc/vulkan/icd.d` to read, `/dev/nvidiactl` and `/dev/nvidia0`. `/sys`, `/dev/dri` and the other devices of the card stay closed.

The engine runs with `--realtime`. Without it very long pages load in 7 to 9 s, but the 3D face does not come in time: measured at the same time on a very busy computer (a load of 80 on 24 cores), it was there after 51 s with `--realtime` (two times of two) and not within 60 s without it (two times of two); the pages with 3D are what was asked for.

## An older fault found on the way

The row under the page said "the page is drawn at W x H" when the page was smaller than its area. That text could put the row on a second line, which made the area smaller, which took the text away again: the page was resized without end and a reload showed no new frame. The text now depends on the width of the area and the height of the window, which the row does not change.

## Limits

- Only a card of NVIDIA was measured. On a computer without it the engine shows every page but its 3D.
- A long page with something that moves in it keeps one processor core busy while it is in front. The pinned release drew such a page less often.
- In earlier trials under heavy load one of some 20 loads of the 3D face came up black; loading the page again (F5) drew it.
- The built engine is on the owner's computer only and is not published. Its updates are not installed by Lico.
