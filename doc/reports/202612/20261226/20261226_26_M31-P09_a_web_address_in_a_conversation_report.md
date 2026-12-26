# M31-P09 Report: A web address in a conversation opens in Lico

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #89, main at c792a9a3
- Version: 1.0.1
- Plan: [M31-P09 plan](../../../plans/202612/20261226/20261226_25_M31-P09_a_web_address_in_a_conversation_plan.md) (1.0.0)
- Branch: `phase/M31-P09-web-addresses`
- Verdict: pending (the owner's try)

## What a person sees

- `http://localhost:8888/...`, `https://...` and `localhost:3000` are underlined under the pointer, and a click opens them in a browser tab of Lico. In `[title](address)`, also with a space between the two, the title is part of the link.
- The sessions can read and use that tab with the tool `pane`.
- An address that Lico's browser does not load (a computer of the local network, an unusual port) opens in the person's own browser.
- A right click on an address: `Open in Lico`, `Open in your own browser`, `Copy address`. On a file: `Copy path`, `Show in folder`.
- More ways to write a file's name are known: `a.rs#L42`, `a.rs:10-20`, `file:///...`, `[title](path)`, `%20`, and a name with a space between quotes.

## The cause

The reader of names skipped every text with `://`. It had nothing to do with the mix of a title and an address.

## Not done

- A `.html` file still opens outside: Lico's browser does not load files, so that a page cannot read them.
- In a session on another computer, `localhost` is that computer's and is no link.
- The window was tried with a stand-in for the browser's engine.

## Test

- The parts that this change touches: 155 tests in 36 files, all passed, in 37 seconds. The other parts kept the receipts of their last run, and every receipt matches its inputs. The 809 unit tests of the window passed.
- One window test failed when the machine was busy: a second click came before the page had told its address, and a second tab opened. The window now remembers which tab an address was opened in. The test then passed in 8 runs side by side.
