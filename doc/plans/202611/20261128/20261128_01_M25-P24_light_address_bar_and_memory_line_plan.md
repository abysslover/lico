# M25-P24 Plan: The Address Bar Is Readable In The Light Theme, And The Memory Line Is Never Cut Inside Its Last Figure

- Status: done (2026-11-28), local, not pushed; the owner's reports are small fixes of the window, so the plan was written with the work
- Version: 1.0.0 (this document's own version; the product is `0.9.1`, this phase changes no product version, the next release is `0.9.2` when the owner asks)
- Branch: `phase/M25-P24-light-bar-and-memory-line` from `8ab4386` (the tip of M25-P23; local, nothing is pushed without the owner's word)
- Milestone: [M25](../../../milestones/202611/20261126/20261126_01_M25_agy_as_a_lico_session_milestone.md)
- The owner's words (2026-11-28): "기타 브라우저를 light theme에서 열어보니 URL 입력하는 부분이 안보임." (I opened the browser in the light theme and the part where the URL is typed cannot be seen.) And: "왼쪽 아래 mem sessions 430M host 4M window 1 여기 다음 숫자를 본적이 없는데.. 정확히 뭐가 나와야 하지?" (At the bottom left the line reads `mem sessions 430M host 4M window 1`; I have never seen the number after that, what should be there exactly?) And a question, answered and not changed: the line `Bot...o://bots` above the bottom bar `lico://bots`, is it the same content? (It is: the status strip shows the place of a Bot session as `Bots  lico://bots`, cut in the middle when the strip is short; the bottom bar shows the whole text.)

## What was found

1. **The address field.** The light look of the window is a mapping of the colour of what is painted (`gui/theme.rs`: the fills, the ink of a glyph), applied where a colour reaches the pixels. The text of the address field is drawn into a scratch picture of the field's size that is copied into the window as it is, and the picture started as a raw dark colour (`FIELD_BG`), not as the colour of the look: under the light look the ink was mapped to dark and the ground stayed dark, so the address was dark on dark. The bar's other parts (fills) were mapped and were light. Reproduced by a window test (the median of the field's grey was 20 in the light look, with the text drawn); the dark look was fine.
2. **The memory line.** The line was built to be at most 39 columns (`mem sessions 430M  host 4M  window 150M`) and drawn at the list's width, cut at its right edge. A list narrower than 39 columns of its font (the owner's was, they saw the line end after `window 1`) cut the **last** figure, the one of the window itself. What the figure is: the memory that the Lico window program holds of its own (`RssAnon` plus `RssShmem`, the host's definition), for example `150M`.

## Changes

- `gui/browser_bar.rs`: the scratch picture of the field starts as `theme::tone(FIELD_BG)`.
- `gui/memrow.rs`: the pure `shorter` (the host figure goes first, then the word `mem ` or the machine's `free 15% `) and `fit` (the longest form that is at most the list's width by the measured width of the text); `draw_total` draws `fit`. The window's figure is the last thing on the line and never the part that goes. No word of the window changed; only which of its forms is drawn.

## Steps

1. [x] the window test that reproduces the report (`tests/test_browser_light_theme.py`: a page's address, the focused field with its selection and caret, and the empty field, in the light look; the dark look unchanged), red before the change (field grey 20 under the light look), green after; pictures looked at;
2. [x] the field's ground (`browser_bar.rs`);
3. [x] the memory line (`memrow.rs`: `shorter`, `fit`, `draw_total`; a unit test with the owner's line at four widths and the line of a machine that runs low);
4. [x] mutation checks (8 mutants of `shorter` and `fit`), the guide and the CHANGELOG, the changed-files suite, the commit.

## Not changed, said to the owner

- The status strip and the bottom bar both say the place of a Bot session (`Bots  lico://bots` cut, and `lico://bots`): the same text twice; to show it once is a design choice for the owner.
- Other parts of the browser tab painted by the same copy-into-the-buffer way (the page image is never mapped by design) were looked at: no other scratch picture with a raw colour in the browser files.
