//! The terminals of a Lico host (M23-P02; a component since M28-P06d): a terminal with no window yet. The component opens a shell on a pty, keeps the emulator (`lico-vt`) that reads
//! what the shell writes, and answers seven operations (`terminal.open`, `.list`, `.close`, `.input`, `.resize`, `.watch`, `.text`) on a table of at most eight terminals. It knows nothing
//! of sessions, sockets or the host's lists of operations: the host asks it through `Terminals::run`, gives it the check of a folder (`Host::folder`) and plugs it into the driver port
//! itself. The only file that calls the system is `pty.rs`.

mod agent;
mod encode;
mod ops;
#[cfg_attr(windows, path = "pty_windows.rs")]
mod pty;
mod tab;
mod typed;
#[cfg(test)]
#[path = "../../../tests/components/terminal/unit/tests.rs"]
mod tests;

pub use ops::{child_env, choose_shell, valid, valid_tab_id, Host, SshOpen, Terminals, DEFAULT_SIZE, MAX_INPUT, MAX_TERMINALS, NAMES};
