# lico-gui-filelist 0.0.1: the specification

**Purpose.** Decide what a window that lists the files of a folder shows and does: the parts of its path, the picture of an entry, what opening one does, the order of the columns, the folders visited, the lines on the screen, the double click and the words for when a file was changed. Written in M32 for the files window of Lico.

It is a model only: it draws nothing, reads no folder and starts no program. The caller does that with what the model says.

## Public API

| Name | Meaning |
|---|---|
| `sort_of(kind, name) -> Sort` | The picture of an entry: folder, text, picture, film, sound, archive, web page, program, broken link, or any other file. `kind` is the host's word (`dir`, `file`, `link`). |
| `opening(kind, name, outside, far) -> Opening` | `Enter` a folder; show it `Here` (Markdown, and any text of another computer); `System`, the program the system has for it; or `Not` with the reason. `outside`: it is no text; `far`: it is on another computer. |
| `is_markdown(name)` | `.md` and `.markdown`. |
| `crumbs(cwd, home) -> Vec<Crumb>` | The parts of an absolute path, each with the folder it stands for. The home folder is one part, `Home`. |
| `fit(widths, gap, room) -> usize` | The first part that is shown when all do not fit; the last one always is. |
| `changed(at, now, offset) -> String` | `Today 14:05`, `Yesterday 23:10`, `2026-11-16`, or nothing. |
| `Column`, `Order { by, down }`, `Order::press`, `Order::compare`, `Facts` | The order of the list. |
| `Trail::{went, back, forward, can_back, can_forward}` | The folders visited, at most 100 each way. |
| `scrolled`, `following`, `thumb` | The first line on the screen after a movement, or so that the selected line is seen; where the thumb of the scroll bar stands. |
| `Press::{on, forget}`, `DOUBLE` | Whether a press is the second of a double click (500 ms). |

## Invariants

- **I1** Folders come before files in every order, and entries alike in a column go by their names, so an order is always the same.
- **I2** The first line shown is never past the last page, and a list that fits is never moved.
- **I3** A file is never said to be run: `System` hands it to the program the system has for its kind.

## Dependencies

`lico-util` (`time::civil`).

## Tests

`src/tests.rs` (each rule with its edges) and `tests/contract.rs` (the public names).

## Versioning

Another ending in `sort_of` is a patch; another meaning of an answer is a minor.
