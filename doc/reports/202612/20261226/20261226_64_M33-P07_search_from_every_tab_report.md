# M33-P07 Report: Words Are Searched From Every Browser Tab

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #107, main at 4089dfa2
- Version: 1.0.1
- Plan: [M33-P07 plan](../../../plans/202612/20261226/20261226_63_M33-P07_search_from_every_tab_plan.md) (1.0.0)
- Branch: `phase/M33-P07-search-everywhere`
- Release: `lico 0.10.82`

## What there is now

- An ordinary new tab searched words with Google already. `New local browser tab` (a tab for this machine) refused them: `that is not an address`. Now words typed there are searched too, in an ordinary tab.
- Words typed in the bar of an open tab for this machine open the search beside it; that tab stays where it is.
- Addresses go where they went before.

## Limits

- One word with a dot (`node.js`) is still taken for an address; with another word beside it, it is searched.
- The command line (`lico browser open`) takes addresses only.
