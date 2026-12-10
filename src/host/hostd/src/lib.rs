//! `lico-host`: the modules of the program except the window (`lico-gui`). The executable `lico` (`src/host/lico`) names the modules it runs; the window names the ones in `spec/host-gui.md`.

mod account_issue;
mod accounts;
mod admin;
mod agy;
mod agy_store;
mod bot_cli;
mod board_cli;
mod find_cli; // `lico find WORDS`: the command line of the word search `find.words` (M25-P28e)
mod bot_corpus; // the manifest and the segments of a Bot's index, and how a search is narrowed by them (M25-P28c-4): names bot_find and fmindex only
pub mod bot_find;
mod bot_index; // the build of that index on a thread of its own, and the search that uses it (M25-P28c-4): names bot_corpus, bot_find and fmindex
mod hist_corpus; // the conversations of this machine as FM-indexes in units of a fixed size of said text (M25-P28c-4b): the manifest, the units, the narrowing; names bot_find, bot_corpus (its way to write a file) and fmindex only
mod hist_pieces; // the pieces of a long record in the index of the conversations: how a record cut by its own bytes is named in the manifest, which pieces may hold the words (M25-P28e); names hist_corpus's Doc and Kind only
mod bot_memory;
mod board; // the decision board of a project: its database, its verbs, the word search and the project record (M27-P01); a leaf, so the tools may use it
pub mod board_ops; // the operations of the board on the socket (M27-P01, moved out of `board` by M27-P02 so that `board` names nothing of the host)
mod decision_cli; // `lico decision list|get|answer`: the command line of the decision operations (M27-P02)
mod decision_tell; // the rules of the telling of an answered card to the asker session (M27-P02): pure, names only the board
mod bots;
mod broker;
pub mod call_room;
mod calls;
pub mod capture;
mod choices_cli;
mod claude;
pub mod cli;
pub mod clipboard;
mod continue_cli;
mod settings_cli;
pub mod base64;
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
mod knob; // cadences a test host may shorten (M25-P28c-5-T): a leaf, names no other module
pub mod driver;
#[cfg(test)]
mod driver_hubs_tests;
#[cfg(test)]
mod ops_hubs_tests;
mod fsview;
pub mod handoff;
mod held;
mod continuation;
pub mod conv_archive;
mod history;
mod helper;
pub mod host;
mod http;
pub mod ident;
mod inbox_read;
pub mod ipc;
mod keyring;
mod injected;
pub mod leads;
mod llm;
mod guard;
mod lifecycle;
pub mod local;
mod lines;
mod login;
mod login_cli;
mod marks;
mod mcp;
pub mod mcp_stdio;
pub mod memory;
pub mod mention;
pub mod native;
mod new_session;
mod notify;
mod offered;
mod offered_probe;
mod chats;
mod pages;
#[cfg(test)]
mod pages_tests;
mod pasted;
mod payload;
pub mod pending;
mod screentools;
pub mod stamps;
mod procs;
pub mod provider_record;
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
#[cfg(any(test, feature = "testing"))]
pub mod testgate;
mod tokens;
mod tools;
mod tools_decision; // the logic of the tool `decision`: a leaf that names only the board (M27-P02)
mod tools_sessions;
pub mod transfer;
mod vdisplay;
pub mod worktree;
pub mod xjob;
