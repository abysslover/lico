# lico-screen 0.0.10: the specification

**Purpose.** Encapsulate screen capture (`capture`), X11 clipboard read/write (`clipboard`), what is dragged onto a window (`clipboard::drag`), a picture made small enough for the programs (`fit`), pasted picture attachment slots (`pasted`), per-session virtual `Xvfb` displays (`vdisplay`), and helper-process `xjob` dispatch (`xjob`).

## Modules and Public API

| Module | Key Exports |
|---|---|
| `capture` | `AGENT_MAX_SIDE`, `BAND_BYTES`, `AGENT_LIMIT`, `fits`, `Kind`, `Request`, `Options`, `CapError`, `Agent`, `Answer`, `parse_args`, `run`, `agent_path_of`, `screen_png`, `command`, `layout`, `out`, `shrink` |
| `clipboard` | `Selection`, `Want`, `ReadLimits`, `Clip`, `Read`, `ClipError`, `Atoms`, `Pick`, `Collector`, `pick`, `read_selection`, `read_picture`, `image_file`, `ImageAtoms`, `TempClipImage`, `StreamedWriter`, `pick_image_target`, `read_image_to_file`, `job`, `write`, `x_support` (under `testing`) |
| `clipboard::drag` | `FILES_MAX`, `Image`, `Shows`, `Dropped`, `Signal`, `listen`, `files` |
| `fit` | `fit`, `Image`, `SOURCE_MAX`, `THUMB_MAX_SIDE`, `thumb_to_file`, `view`, `view_with_thumb`, `View` (streaming bounded-memory decode via `lico-frame` + `.thumbs/` sidecar support) |
| `pasted` | `MAX_SLOTS`, `MAX_AGE_SECS`, `NAME_LEN`, `Picture`, `base64`, `pasted_dir`, `valid_name`, `prepare`, `slot`, `with_cleanup`, `with_cleanup_many`, `take`, `echo`, `echo_many` |
| `vdisplay` | `GEOMETRY`, `DEFAULT_IDLE_SECS`, `ProcMemory`, `split_proc_status`, `memory_json`, `ensure_for_session`, `ensure_checked`, `info`, `status_checked`, `stop`, `stop_checked`, `sweep_idle`, `stop_all`, `cli_with` |
| `xjob` | `Job`, `JOBS`, `lookup`, `lookup_with`, `run`, `run_with` |

## Invariants

- **Bounded memory capture.** `capture::run` and `capture::screen_png` stream X11 `GetImage` replies in `BAND_BYTES` bands through `Shrinker` and `lico_png::PngEncoder`, committing files atomically via `capture::out::Pending`.
- **Single-deadline clipboard reads.** `clipboard::read_selection` enforces one total deadline across connect, `TARGETS`, and `INCR` chunks while validating PNG headers via `lico_host_fs::png_head`.
- **A picture over the limits is made smaller, not refused.** `fit::fit` passes a picture of at most 3 MiB and 8000 pixels a side on byte for byte. A larger PNG or baseline JPEG (at most 32 MiB and 25 million pixels) is decoded with `lico-frame`, turned as its Exif orientation says, laid on white where it is see-through, shrunk to 1568, 1280, 1024 or 768 pixels on the long side (the first whose PNG fits) and marked `smaller`. What cannot be decoded here (a progressive JPEG, a WebP, a GIF) and is over the limits is `too_large`. It costs memory and time (a 24 million pixel JPEG: 119 MiB for 2 s), so it is never called on a window's own thread; the memory goes back at the end.
- **A pasted picture is read once and made small enough.** `clipboard::read_picture` asks the owner of `CLIPBOARD` for `image/png` under the deadline and the limit of the caller (the window gives `fit::SOURCE_MAX`) and hands the bytes to `fit::fit`; an owner that lists no targets is asked all the same. The errors are those of the reader and of `fit`.
- **Streaming verbatim clipboard paste (`0.0.10`).** `clipboard::read_image_to_file` negotiates `image/png`, `image/jpeg`, or `image/webp` and streams property slices or `INCR` chunks directly into a `0600`, `O_NOFOLLOW` temp file on disk, checking only magic bytes with zero forced downscaling (`fit()`) and no pixel/size cap; temp files are unlinked automatically on any error.
- **A transfer that is refused is taken to its end.** When the chunks of an `INCR` transfer pass the limit, the reader keeps nothing more of it, but still deletes each further chunk without copying it until the empty one or the deadline: an owner that waits for that (`xclip`) answers the next request instead of staying silent.
- **A drop is read once, after the person lets go.** `clipboard::drag::listen` gives the toplevel an `XdndProxy` window of its own thread and connection, answers every message of a drag with the window the message names (GTK names the toplevel, Chrome the proxy; each ignores another answer), and asks for one form only: local files, then `image/png`, then `application/octet-stream` that is a picture by its header, then text. One deadline and the limits of the clipboard hold for it. While the caller says it takes nothing, or no form can be used, the source is refused. Nothing is run or opened but a single local file that may be the picture, without following a link. X11 only. GTK 4 forgets the proxy at its second movement over a window and goes on with the toplevel itself; its files are the caller's to take (from winit) and to hand to `files`.
- **The kind of a pasted picture is read, not assumed.** `pasted::take` sets `Picture.mime` from `picture_head`, whatever the name of the slot says.
- **A private display leaves no socket.** A server that does not end in the time it is given is killed, and its socket is taken away, unless another server has the display by then.
- **No host session coupling.** `pasted`, `vdisplay`, and `xjob` accept path/callback parameters rather than host `Shared` or `Session` locks.
- **Test-only X support.** `clipboard::x_support` is gated behind `#[cfg(any(test, feature = "testing"))]` and never included in production builds.

## Dependencies

`lico-host-fs`, `lico-png`, `lico-util`, `serde_json` (`=1.0.154`, `std`), `x11rb` (`=0.13.2`, `xtest`).

## Tests

Unit and Xvfb integration tests across `capture`, `clipboard`, `pasted`, `vdisplay`, and `xjob`, plus `tests/contract.rs` exercising public APIs and `testing` feature exports.
