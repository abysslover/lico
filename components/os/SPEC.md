# lico-os 0.0.2 - specification

Written for M34 (Lico on Windows): a zero-dependency platform boundary crate so every other component compiles cleanly on both Linux and Windows without duplicating `#[cfg]` boilerplate.

## Purpose

Re-exports `std::os::{fd, linux, unix}` on Unix, and on Windows provides native Win32 implementations for `AF_UNIX` sockets (`SIO_AF_UNIX_GETPEERPID` + `EqualSid`), ConPTY terminals, process/memory inspection (`GlobalMemoryStatusEx`, `K32GetProcessMemoryInfo`, `CreateToolhelp32Snapshot`, `QueryFullProcessImageNameW`, `GetDriveTypeW`), clipboard text/image (`user32`/`kernel32`), NTFS owner-only DACL restriction (`SetNamedSecurityInfoW` / `GetNamedSecurityInfoW`), browser URL launch (`ShellExecuteW`), isolated child process environments (`Bare::env_bare`, `Bare::env_home`), and Windows running-executable replacement (`replace_exe`, `cleanup_old_exe`).

## API

| Name | Meaning |
|---|---|
| `fd`, `linux`, `unix` | Re-exported `std::os::*` on Unix; Win32-backed equivalents on Windows |
| `rooted(path) -> bool` | True for root-anchored paths (`/` on Unix; `C:\`, `C:/`, UNC `\\` on Windows) |
| `real_path(path) -> io::Result<PathBuf>` | `fs::canonicalize` stripping Windows `\\?\` verbatim prefix |
| `restrict_private(path)` | No-op on Unix (modes already `0o600`/`0o700`); protected owner-only NTFS DACL on Windows |
| `path_is_mine(path) -> bool` | Owner check via `/proc/self` UID on Unix and NTFS owner SID on Windows |
| `replace_exe(target, new_exe) -> io::Result<()>` | Atomic rename on Unix; rename-running-exe-to-`.old` swap on Windows |
| `cleanup_old_exe()` | Best-effort removal of `<current_exe>.old` on Windows startup |
| `resolve_program(program) -> PathBuf` | Resolves executables across `PATH` and user tool dirs (`~/.local/bin`, `~/bin`, `%LOCALAPPDATA%\agy\bin`, `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin`, `%APPDATA%\npm`); returns `program` unchanged if missing |
| `find_program(program) -> Option<PathBuf>` | Same resolution as `resolve_program`, returning `None` when not installed (`find_program_with` and `default_program_dirs` for deterministic probing) |
| `Bare::env_bare(&mut Command)` | Clears environment; retains Windows system location keys on Windows |
| `Bare::env_home(&mut Command, home)` | Sets `HOME` and on Windows isolates `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `HOMEDRIVE`, `HOMEPATH`; names the Rust toolchains of the person in `RUSTUP_HOME`, where there are some |
| `sys`, `conpty`, `clipboard`, `sec` (`#[cfg(windows)]`) | Native Win32 process/memory/drive/URL, ConPTY, clipboard, and NTFS security modules |

## Invariants

- **I1** Zero external crate dependencies (`depends = []`, `external = []`).
- **I2** On Unix, `fd`, `linux`, `unix` are direct re-exports of `std::os` with zero runtime overhead.
- **I3** Wine compatibility shims are gated to debug builds (`#[cfg(debug_assertions)]`) and never active in release binaries.
- **I4** `Bare::env_home` never leaves host profile variables pointing at the person's profile inside an isolated account session. `RUSTUP_HOME` names programs only; `CARGO_HOME`, which holds sign-ins, is never named.

## Dependencies

The standard library only (`depends = []`, `external = []`).
