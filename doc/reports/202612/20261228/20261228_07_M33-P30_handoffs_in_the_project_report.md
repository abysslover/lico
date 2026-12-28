# M33-P30 And P31 Report: Handoffs In The Project, And A Button Back

- Status: done (2026-12-28)
- Published: 2026-12-28, pull request #130, main at d0d096ff
- Version: 1.0.1
- Branch: `phase/M33-P30-handoffs-in-the-project`
- Release: none (the program is newer than the published `lico 0.10.99` and keeps its number: 0.11.0 is kept for Windows)

## Asked for

- The owner on 2026-12-28, sent on by a session of another project: what is said in a project is to be written in the project, not in the home, which gets crowded and does not show what came from where. On card 27 the owner set the place, `.lico/doc/handoffs`, and that it is not in Git.
- The owner on the same day: what is mapped to Esc is to be a button that leads back; the Accounts screen still said `Esc back out`.

## Built: the files

- **The place.** `<project>/.lico/doc/handoffs/YYYYMM/YYYYMMDD/NNNNN_<from>_to_<to>/<kind>.md`, for long messages, records of conversations that go on elsewhere, and histories. The project is the repository of a worktree, else the folder of the session. What the person sends by hand is kept in the project it is sent into.
- **Out of Git** by a `.gitignore` inside `handoffs`; no file of the project is changed. Folders `0700`, files `0600`, links refused on the way.
- **Each file names** both sessions and both folders.
- **Reading.** The host notes in the receiver's own folder which files it was given (the newest 1,000). `read_handoff` reads these and the receiver's own folder, nothing else of a project.
- **No removal.** The rule of 30 days and 256 MiB holds for the old place only. The notice to the receiver says so.

## Built: the button

- `Back` in front of the title of every screen but the Dashboard and a shown file, which have their own. It does what Esc does there, one step at a time. The lines `Esc back out` are gone from the screens and from the line at the bottom.

## Limits

- The files that were in the old place before are not moved. This was not approved, and they go by the old rule.
- A conversation without a folder, in the home folder itself, or on another computer has no project here; its files go to the old place.
- When the project cannot be written to, the old place is used.
- A program that searches a project without regard to `.gitignore` finds these files.
- Esc is still named where it does something other than lead back (Stop, taking a picture out, giving up a new name) and in small lists that close by themselves.

## Checks

- A test with two sessions in two projects: two files in the project of the sender, none in the other and none in the folder of the host, nothing in `git status`, the receiver reads its file, another session and a file beside it are refused.
- A test presses the button in a real window; the screens were looked at in English and Korean.
- Unit tests in Rust: the place, the numbers, links, the list of what was given, the heads and the notice, the button in each screen.
- `project_file` is the 79th source file that is held by the tests of its own component: each of 31 small changes to it is noticed.
