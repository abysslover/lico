# lico-screen-tools 0.0.4: the specification

**Purpose.** Provide host-side screen tools (`screentools`: `capture`, `clipboard_read`, `clipboard_write`; `computer`: X11/XTEST `virtual` and time-bounded `real` control), the isolated helper job runner (`helper`), real-screen grants (`computer::real`), virtual display session checks (`vdisplay`), the clipboard write relay (`clipwrite`), pasted picture adapters (`pasted`), `xjob` dispatch (`xjob`), and test-only resource gates (`testgate`), decoupled from `lico-host` via `ScreenToolsHost`.

## Modules and Public API

| Module / Type | Key Exports |
|---|---|
| `ScreenToolsHost`, `ApprovalRequest`, `Asked`, `Answer`, `Block` | Port trait and DTOs separating screen tools from `lico-host` session approvals, notices, clipboard relay, and display memory telemetry. |
| `pasted` | `base64`, `prepare`, `valid_name`, `slot`, `with_cleanup`, `with_cleanup_many`, `take`, `echo`, `echo_many` |
| `testgate` (`cfg(any(test, feature = "testing"))`) | `Gate`, `Pass`, `X_SERVERS`, `FONT_SYSTEMS` |
| `helper` | `STDERR_KEPT`, `JobLimits`, `JobError`, `run_job` |
| `vdisplay` | `ensure_for_session`, `stop`, `stop_all`, `sweep_idle`, `ProcMemory`, `ensure`, `info`, `status_op`, `stop_op`, `cli` |
| `computer` | `job_command`, `perform`, `computer`, `real::{DEFAULT_SECS, window_duration, grant_at, seconds_left_at, revoke, stop_all, status_json_with, stop_op}`, `xact::{ClickKind, ScrollDir, Act, JobArgs, ActError, scale_point, parse_args, keysym_of, parse_combo, execute}` |
| `screentools` | `TEXT_MAX`, `capture`, `clipboard_read`, `clipboard_write`, `perform`, `work::{JOB_SECS, TEXT_NOTE, failed, capture, read}` |
| `clipwrite` | `TIMEOUT_DEFAULT_MS`, `TIMEOUT_CEILING_MS`, `Relay`, `of`, `mark_gui`, `has_window`, `write`, `done` |
| `xjob` | `Job`, `lookup`, `run` |

## Invariants

- **I1 (Isolated X11 boundary).** All X11 connections (`capture`, `clipboard_read`, `computer`) run inside short-lived `xjob` child processes (`helper::run_job`) in their own process group, reaped on every exit or drop path.
- **I2 (Single-use grants and real-screen safety).** `capture` and `clipboard_read` consume a single-use grant before spawning work; `computer` with `target = "real"` is off by default, bounded to 15 minutes (`DEFAULT_SECS`), and revocable immediately via `stop_op` or `revoke`.
- **I3 (Clipboard relay ownership).** `clipwrite::done` accepts confirmations only from the exact GUI connection that received `clip.write` and clears timed-out requests immediately.
- **I4 (Zero host dependency).** `lico-screen-tools` depends only on `lico-core`, `lico-host-fs`, `lico-host-guard`, `lico-screen`, `lico-text`, `lico-util`, `serde_json`, and `x11rb`, with zero dependency on `lico-host`.

## Dependencies

`lico-core`, `lico-host-fs`, `lico-host-guard`, `lico-screen`, `lico-text`, `lico-util`, `serde_json`, `x11rb`. `external = ["Xvfb", "sh", "sleep"]`.

## Versioning

`0.0.2` (`Cargo.toml` and `RECEIPT.json`).

## Tests

Unit tests across `testgate`, `helper`, `computer::{mod,real,xact}`, `screentools`, `clipwrite`, and `xjob`, plus public contract tests (`tests/contract.rs`).

## Changes

0.0.4: `ScreenToolsHost::unasked`: capture and clipboard need no question by default; `computer` takes `why`, the reason that the person reads before the real screen is given (M31-P07x).
