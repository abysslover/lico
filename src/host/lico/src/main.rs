//! `lico`: the whole product in one executable. The session host, the command line, the credential
//! command and the primary client are roles of this one program, chosen by the first argument
//! (`lico host`, `lico gui`, `lico cred`, `lico licenses`, anything else is the command line; with no
//! argument the window for a person at a terminal and the common commands for an agent) or by the name the program is run under (`lico-host`, `lico-cred`, `lico-candidate-a2`).


const LICENSE: &str = include_str!("../../../../LICENSE");
const NOTICES: &str = include_str!("../../hostd/NOTICES.txt");

use std::io::IsTerminal;

use lico_cli::bare;
use lico_gui as gui;
use lico_host::{account_keys, address_open, archive_cli, board_ops, browser, cli, credcmd, host, ident, local, mcp_stdio, memory, provider_install, records, sandbox_ops, terminal, xjob};

/// The window apart from this terminal, which gets one line and is free again (`lico`, `lico gui`).
fn open_window(args: &[String]) {
    println!("{}", bare::window_line_here());
    if let Err(why) = gui::open_apart(args) {
        eprintln!("lico: {why}");
        std::process::exit(3);
    }
}

/// The names of the folders the program asks for, where Windows keeps such things.
#[cfg(windows)]
fn windows_names() {
    lico_os::cleanup_old_exe();
    let of = |name: &str| std::env::var_os(name).map(std::path::PathBuf::from);
    if let (None, Some(home)) = (of("HOME"), of("USERPROFILE")) { std::env::set_var("HOME", home); }
    if let Some(local) = of("LOCALAPPDATA") {
        let root = local.join("lico");
        let _ = std::fs::create_dir_all(&root);
        lico_os::restrict_private(&root);
        for (name, place) in [("XDG_RUNTIME_DIR", "run"), ("XDG_STATE_HOME", "state"), ("XDG_CONFIG_HOME", "config")] {
            if of(name).is_none() { let dir = root.join(place); let _ = std::fs::create_dir_all(&dir); lico_os::restrict_private(&dir); std::env::set_var(name, dir); }
        }
    }
}

fn main() {
    #[cfg(windows)]
    windows_names();
    memory::init_allocator();
    lico_host::register_programs(); // the two programs a provider session runs, in the port the host owns (M28-P07a)
    lico_host::register_parts(); // what takes a share in the life of a session without the kernel naming it, in the registry the host owns (M28-P07b)
    browser::register(); // the browser tab's operations (M17-P06): nothing runs until a tab is opened
    terminal::register(); // the terminal's operations (M23-P02): nothing runs until a terminal is opened
    address_open::register(); // a web address in the person's own browser (M33-P27)
    account_keys::register(); // the entries of the keyring an account may read (M33-P28)
    board_ops::register(); // the operations of the decision board (M27-P01): nothing is opened until a board is asked for
    sandbox_ops::register(); // generic sandbox runner operations (M29-P03): read from owner-only sandboxes.json
    provider_install::register(); // on-demand user-space provider CLI installer (M34-P09)
    local::register(); // the session kind `local` (M16-P06): the host's own keys, in the keyring
    let args: Vec<String> = std::env::args().collect();
    let name = std::path::Path::new(&args[0]).file_name().and_then(|n| n.to_str()).unwrap_or("lico").to_string();
    let shifted = |first: &str| -> Vec<String> { std::iter::once(first.to_string()).chain(args.iter().skip(2).cloned()).collect() };
    match (name.as_str(), args.get(1).map(String::as_str)) {
        ("lico-host" | "lico-cred" | "lico-candidate-a2", None) => {} // these names say the role; the arms below take them
        (_, None) => {
            if bare::here() == bare::Bare::Guide {
                return println!("{}", bare::GUIDE);
            }
            return open_window(&[]);
        }
        _ => {}
    }
    if !matches!(name.as_str(), "lico-host" | "lico-cred" | "lico-candidate-a2") {
        if let Some((rest, apart)) = bare::window_asked(&args[1..], std::io::stdout().is_terminal()) {
            return if apart { open_window(&rest) } else { gui::run(std::iter::once("lico-gui".to_string()).chain(rest).collect()) };
        }
    }
    match (name.as_str(), args.get(1).map(String::as_str)) {
        ("lico-host", _) => host::run(args),
        ("lico-cred", _) => credcmd::run(args),
        ("lico-candidate-a2", _) => gui::run(args),
        (_, Some("host")) if args.get(2).map(String::as_str) == Some("stop") => cli::run(args), // `lico host stop` asks a running host to end
        (_, Some("host")) => host::run(shifted("lico-host")),
        (_, Some("cred")) => credcmd::run(shifted("lico-cred")),
        (_, Some("local-key")) => std::process::exit(local::key_command(&args[2..])), // the key of a model server, in the keyring (M16-P06)
        (_, Some("licenses")) => print!("{LICENSE}\n{NOTICES}"),
        (_, Some("archive")) => std::process::exit(archive_cli::run(&args[2..])), // the copy of every agent's conversations (M25-P29)
        (_, Some("records")) => std::process::exit(records::check::run(&args[2..])), // every past conversation read through the adapters, counts only (M25-P20)
        (_, Some("xjob")) => xjob::run(&args[2..]), // hidden: the job side of the helper process (no usage text names it)
        (_, Some("mcp-stdio")) => std::process::exit(mcp_stdio::run(&args[2..])), // hidden: the tool connection of a program that starts its MCP servers itself (M25-P40; no usage text names it)
        (_, Some("version" | "--version")) => println!("{}", ident::cli_line()),
        _ => cli::run(args),
    }
}
