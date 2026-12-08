//! `lico`: the whole product in one executable. The session host, the command line, the credential
//! command and the primary client are roles of this one program, chosen by the first argument
//! (`lico host`, `lico gui`, `lico cred`, `lico licenses`, anything else is the command line) or by
//! the name the program is run under (`lico-host`, `lico-cred`, `lico-candidate-a2`).

mod account_issue;
mod accounts;
mod admin;
mod agy;
mod agy_store;
mod bot_cli;
mod board_cli;
mod find_cli; // `lico find WORDS`: the command line of the word search `find.words` (M25-P28e)
mod bot_corpus; // the manifest and the segments of a Bot's index, and how a search is narrowed by them (M25-P28c-4): names bot_find and fmindex only
mod bot_find;
mod bot_index; // the build of that index on a thread of its own, and the search that uses it (M25-P28c-4): names bot_corpus, bot_find and fmindex
mod hist_corpus; // the conversations of this machine as FM-indexes in units of a fixed size of said text (M25-P28c-4b): the manifest, the units, the narrowing; names bot_find, bot_corpus (its way to write a file) and fmindex only
mod hist_pieces; // the pieces of a long record in the index of the conversations: how a record cut by its own bytes is named in the manifest, which pieces may hold the words (M25-P28e); names hist_corpus's Doc and Kind only
mod bot_memory;
mod board; // the decision board of a project: its database, its verbs, the word search and the project record (M27-P01); a leaf, so the tools may use it
mod board_ops; // the operations of the board on the socket (M27-P01, moved out of `board` by M27-P02 so that `board` names nothing of the host)
mod decision_cli; // `lico decision list|get|answer`: the command line of the decision operations (M27-P02)
mod decision_tell; // the rules of the telling of an answered card to the asker session (M27-P02): pure, names only the board
mod bots;
mod broker;
mod call_room;
mod calls;
mod capture;
mod choices_cli;
mod claude;
mod cli;
mod clipboard;
mod continue_cli;
mod settings_cli;
mod base64;
mod browser;
mod browser_cli;
mod clipwrite;
mod codex;
mod computer;
mod pane;
mod core;
mod create;
mod credcmd;
mod creds;
mod dbus;
mod echo;
mod folders;
mod fmindex; // the FM-index of a Bot's corpus (M25-P28c-4): a leaf, names no other module
mod knob; // cadences a test host may shorten (M25-P28c-5-T): a leaf, names no other module
mod driver;
#[cfg(test)]
mod driver_hubs_tests;
#[cfg(test)]
mod ops_hubs_tests;
mod fsview;
mod gui;
mod handoff;
mod held;
mod continuation;
mod conv_archive;
mod history;
mod helper;
mod host;
mod http;
mod ident;
mod inbox_read;
mod ipc;
mod keyring;
mod injected;
mod leads;
mod llm;
mod guard;
mod lifecycle;
mod local;
mod lines;
mod login;
mod login_cli;
mod marks;
mod mcp;
mod mcp_stdio;
mod memory;
mod mention;
mod native;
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
mod pending;
mod screentools;
mod stamps;
mod procs;
mod provider_record;
mod records;
mod quota;
mod registry;
mod search;
mod session;
mod signin;
mod slash; // the listener of slash commands (M25-P28c-3): a leaf, names no other module
mod ssh;
mod ssh_remote;
mod terminal;
mod terminal_cli;
#[cfg(test)]
mod testgate;
mod tokens;
mod tools;
mod tools_decision; // the logic of the tool `decision`: a leaf that names only the board (M27-P02)
mod tools_sessions;
mod transfer;
mod vdisplay;
mod worktree;
mod xjob;

const LICENSE: &str = include_str!("../../../../LICENSE");
const NOTICES: &str = include_str!("../NOTICES.txt");

fn main() {
    memory::init_allocator();
    browser::register(); // the browser tab's operations (M17-P06): nothing runs until a tab is opened
    terminal::register(); // the terminal's operations (M23-P02): nothing runs until a terminal is opened
    board_ops::register(); // the operations of the decision board (M27-P01): nothing is opened until a board is asked for
    driver::register(std::sync::Arc::new(local::Local::new(std::sync::Arc::new(local::Keyring)))); // the session kind `local` (M16-P06)
    let args: Vec<String> = std::env::args().collect();
    let name = std::path::Path::new(&args[0]).file_name().and_then(|n| n.to_str()).unwrap_or("lico").to_string();
    let shifted = |first: &str| -> Vec<String> { std::iter::once(first.to_string()).chain(args.iter().skip(2).cloned()).collect() };
    match (name.as_str(), args.get(1).map(String::as_str)) {
        ("lico-host", _) => host::run(args),
        ("lico-cred", _) => credcmd::run(args),
        ("lico-candidate-a2", _) => gui::run(args),
        (_, Some("host")) if args.get(2).map(String::as_str) == Some("stop") => cli::run(args), // `lico host stop` asks a running host to end
        (_, Some("host")) => host::run(shifted("lico-host")),
        (_, Some("cred")) => credcmd::run(shifted("lico-cred")),
        (_, Some("local-key")) => std::process::exit(local::key_command(&args[2..])), // the key of a model server, in the keyring (M16-P06)
        (_, Some("gui")) => gui::run(shifted("lico-gui")),
        (_, Some("licenses")) => print!("{LICENSE}\n{NOTICES}"),
        (_, Some("archive")) => std::process::exit(conv_archive::run(&args[2..])), // the copy of every agent's conversations (M25-P29)
        (_, Some("records")) => std::process::exit(records::check::run(&args[2..])), // every past conversation read through the adapters, counts only (M25-P20)
        (_, Some("xjob")) => xjob::run(&args[2..]), // hidden: the job side of the helper process (no usage text names it)
        (_, Some("mcp-stdio")) => std::process::exit(mcp_stdio::run(&args[2..])), // hidden: the tool connection of a program that starts its MCP servers itself (M25-P40; no usage text names it)
        (_, Some("version" | "--version")) => println!("{}", ident::cli_line()),
        _ => cli::run(args),
    }
}
