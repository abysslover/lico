# lico-screen 0.0.4: the specification

**Purpose.** Encapsulate screen capture (`capture`), X11 clipboard read/write (`clipboard`), what is dragged onto a window (`clipboard::drag`), pasted picture attachment slots (`pasted`), per-session virtual `Xvfb` displays (`vdisplay`), and helper-process `xjob` dispatch (`xjob`).

## Modules and Public API

| Module | Key Exports |
|---|---|
| `capture` | `AGENT_MAX_SIDE`, `BAND_BYTES`, `AGENT_LIMIT`, `fits`, `Kind`, `Request`, `Options`, `CapError`, `Agent`, `Answer`, `parse_args`, `run`, `agent_path_of`, `screen_png`, `command`, `layout`, `out`, `shrink` |
| `clipboard` | `Selection`, `Want`, `ReadLimits`, `Clip`, `Read`, `ClipError`, `Atoms`, `Pick`, `Collector`, `pick`, `read_selection`, `job`, `write`, `x_support` (under `testing`) |
| `clipboard::drag` | `FILES_MAX`, `Image`, `Dropped`, `Signal`, `listen`, `files` |
| `pasted` | `MAX_SLOTS`, `MAX_AGE_SECS`, `NAME_LEN`, `Picture`, `base64`, `pasted_dir`, `valid_name`, `prepare`, `slot`, `with_cleanup`, `with_cleanup_many`, `take`, `echo`, `echo_many` |
| `vdisplay` | `GEOMETRY`, `DEFAULT_IDLE_SECS`, `ProcMemory`, `split_proc_status`, `memory_json`, `ensure_for_session`, `ensure_checked`, `info`, `status_checked`, `stop`, `stop_checked`, `sweep_idle`, `stop_all`, `cli_with` |
| `xjob` | `Job`, `JOBS`, `lookup`, `lookup_with`, `run`, `run_with` |

## Invariants

- **Bounded memory capture.** `capture::run` and `capture::screen_png` stream X11 `GetImage` replies in `BAND_BYTES` bands through `Shrinker` and `lico_png::PngEncoder`, committing files atomically via `capture::out::Pending`.
- **Single-deadline clipboard reads.** `clipboard::read_selection` enforces one total deadline across connect, `TARGETS`, and `INCR` chunks while validating PNG headers via `lico_host_fs::png_head`.
- **A drop is read once, after the person lets go.** `clipboard::drag::listen` gives the toplevel an `XdndProxy` window of its own thread and connection, answers every message of a drag with the window the message names (GTK names the toplevel, Chrome the proxy; each ignores another answer), and asks for one form only: local files, then `image/png`, then `application/octet-stream` that is a picture by its header, then text. One deadline and the limits of the clipboard hold for it. While the caller says it takes nothing, or no form can be used, the source is refused. Nothing is run or opened but a single local file that may be the picture, without following a link. X11 only. GTK 4 forgets the proxy at its second movement over a window and goes on with the toplevel itself; its files are the caller's to take (from winit) and to hand to `files`.
- **The kind of a pasted picture is read, not assumed.** `pasted::take` sets `Picture.mime` from `picture_head`, whatever the name of the slot says.
- **No host session coupling.** `pasted`, `vdisplay`, and `xjob` accept path/callback parameters rather than host `Shared` or `Session` locks.
- **Test-only X support.** `clipboard::x_support` is gated behind `#[cfg(any(test, feature = "testing"))]` and never included in production builds.

## Dependencies

`lico-host-fs`, `lico-png`, `lico-util`, `serde_json` (`=1.0.154`, `std`), `x11rb` (`=0.13.2`, `xtest`).

## Tests

Unit and Xvfb integration tests across `capture`, `clipboard`, `pasted`, `vdisplay`, and `xjob`, plus `tests/contract.rs` exercising public APIs and `testing` feature exports.
