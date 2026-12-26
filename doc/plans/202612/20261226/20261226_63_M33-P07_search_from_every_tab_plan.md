# M33-P07 Plan: Words Are Searched From Every Browser Tab

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P07-search-everywhere`
- Approved: the owner's words of 2026-12-26: "초기 브라우저 띄울 때 그냥 창에 키워드 치면 기본 구글에서 검색되도록 해줘."
- Updated: 2026-12-26

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Words typed in a new tab for this machine, or in the bar of an open one, are searched in an ordinary tab | `browser_bar_tests.rs`, `tests/test_browser_tab.py` |
| S02 | Every empty bar says the same: `Search or type an address` | `tests/test_browser_tab.py` |

## Personal data & security

The words go to the search site (Google, or the owner's `browser_search`), as they did from an ordinary tab. A tab for this machine still reaches no other site: the search opens beside it.
