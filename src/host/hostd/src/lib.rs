//! `lico-host`: the modules of the program except the window (`lico-gui`). The executable `lico` (`src/host/lico`) names the modules it runs; the window names the ones in `spec/host-gui.md`.

mod account_issue;
mod accounts;
mod admin;
mod agy;
mod board_cli;
mod find_cli; // `lico find WORDS`: the command line of the word search `find.words` (M25-P28e)
pub mod board_ops; // the operations of the board on the socket (M27-P01, moved out of `board` by M27-P02 so that `board` names nothing of the host)
mod decision_cli; // `lico decision list|get|answer`: the command line of the decision operations (M27-P02)
mod broker;
pub mod call_room;
mod calls;
pub mod capture;
mod choices_cli;
mod claude;
mod hooks;
mod parts;
mod program;
mod flags;
pub mod input;
pub mod readback;
pub mod grants;
pub mod pending_state;
pub mod peer_turn;
pub mod kept;
mod slot;
pub mod wire; // what the wire and the person's words are made of (M28-P07d): a leaf under `ipc` and `folders`
pub mod cli;
pub mod clipboard;
mod continue_cli;
mod settings_cli;
pub mod browser;
mod browser_cli;
mod clipwrite;
pub mod codex;
mod computer;
mod pane;
pub mod core;
mod create;
pub mod credcmd;
mod creds;
mod dbus;
mod echo;
pub mod folders;
#[cfg(test)]
mod driver_hubs_tests;
#[cfg(test)]
mod ops_hubs_tests;
mod fsview;
pub mod handoff;
mod held;
mod continuation;
pub mod archive_cli;
mod history;
mod helper;
pub mod host;
mod http;
mod http_api; // the listener of the control API over loopback (M28-P07d): the top, which the tools server no longer sits under
pub mod ident;
mod inbox_read;
pub mod ipc;
mod keyring;
mod llm;
mod guard;
mod lifecycle;
pub mod local;
mod login;
mod login_cli;
mod mcp;
pub mod mcp_stdio;
pub mod memory;
pub mod mention;
pub mod native;
mod new_session;
mod notify;
mod offered_probe;
mod chats;
#[cfg(test)]
mod lead_table_tests;
mod pasted;
pub mod pending;
mod screentools;
pub mod stamps;
mod claude_home;
pub mod records;
mod quota;
mod registry;
mod search;
mod session;
mod signin;
mod slash; // the listener of slash commands (M25-P28c-3): a leaf, names no other module
mod ssh;
mod ssh_remote;
pub mod terminal;
mod terminal_cli;
#[cfg(test)]
mod terminal_hubs_tests;
#[cfg(any(test, feature = "testing"))]
pub mod testgate;
mod tokens;
mod tools;
mod tools_sessions;
pub mod transfer;
mod vdisplay;
pub mod worktree;
pub mod xjob;

/// Registers the two programs a provider session runs (`claude`, `codex`) in the port the host owns (`program`); the executable calls it first, as for `browser::register`.
pub fn register_programs() {
    claude::register();
    codex::register();
}

/// Registers the parts that take a share in the life of a session (`parts`) in the registry the host owns (`hooks`); the executable calls it after `register_programs`.
pub fn register_parts() {
    parts::register();
}
