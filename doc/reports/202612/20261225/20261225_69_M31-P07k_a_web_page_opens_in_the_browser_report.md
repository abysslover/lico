# M31-P07k Report: A web page opens in the browser

- Status: done (2026-12-25)
- Version: 1.0.0
- Plan: [M31-P07k plan](../../../plans/202612/20261225/20261225_68_M31-P07k_a_web_page_opens_in_the_browser_plan.md) (1.0.0)
- Branch: `phase/M31-P07k-a-web-page-opens-in-the-browser`
- Verdict: pending (the owner's try)

## What a person sees

A click on the name of an HTML file in a conversation opens the browser; a film, a sound, a PDF or an office file opens in the system's program for it. The conversation stays.

## The change

- `src/host/gui/src/gui/filelink.rs`: `file_link_click` hands them to the system's program (`opens_outside`); a program is never handed over.

## Test

`tests/test_file_link_window.py`: the page is handed over by a click, and the name with a line number opens the viewer.

One unit test of the kinds in `filelink_tests.rs`.

The gate of M31-P07j and the web page: 926 tests in 195 files, 925 passed, 207.1 s, peak 1,333.1 MiB. The one failure, `test_llm_dialog_follow_up.py`, waits for a scan of the network ports and passed three times of three alone; this change does not touch it. The other kinds came after it and ran in the gate of M31-P07l.

## Left

- Which program opens is the system's setting for the kind of file.
