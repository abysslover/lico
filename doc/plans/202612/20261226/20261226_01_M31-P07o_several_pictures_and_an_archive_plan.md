# M31-P07o Plan: Several Pictures, and an Archive

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07o-several-pictures-and-an-archive`
- Approved: the owner's words of 2026-12-25: a second picture that is pasted takes the place of the first, and he is used to pasting several; and a menu on the right button in Chats that archives a conversation, so that a click on it by mistake does not make it `now`
- Updated: 2026-12-26

## Why

The window kept one picture for each session. The host's operation took four names, but its Claude part refused more than one.

A click on a card of Chats starts the program of that conversation. The card then says `now` and stands first, also when the click was a mistake.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Up to four pictures wait beside each other; Escape takes the last away; one message sends them in their order | `picture_tests.rs`, `tests/test_picture_paste.py` |
| S02 | `session.archive` puts a conversation away or takes it out; the file `archived.json` keeps it | `components/chats/src/chats/archived.rs`, `tests/test_chat_card_state.py` |
| S03 | An archived conversation opens to be read: no program, no input, no newer time | the same window test |
| S04 | The menu of a card offers it, and says when it ends a program that runs | `chatmenu_tests.rs`, the same window test |
| S05 | `lico-core 0.0.19`, `lico-calls 0.0.9`, `lico-chats 0.0.12`, `lico 0.10.52` | the gate of what changed |

## Not done

Archived conversations stay where their time puts them in the list; there is no page of their own. The word `archived` in the filter of Chats shows them all. A conversation kept on another computer cannot be archived.

## Personal data & security

`archived.json` holds the program and the number of a conversation, nothing of what was said; only the owner can read it. The provider's own records are not touched.

## Manual inspection

Paste two pictures, type a line and press Enter: the answer speaks of both. Press the right button on an old card in Chats, choose `Archive`, and click the card: what was said is there, and the card keeps its time.
