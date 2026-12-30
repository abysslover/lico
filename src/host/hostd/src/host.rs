//! The Lico session host (synthetic phase): owns agent processes, their output and
//! the durable log independently of any GUI, and serves protocol v1 on an
//! owner-only Unix socket, plus an optional loopback HTTP listener.

use crate::{accounts, chats, core, http_api, ipc, registry, renew, session, signin};
use lico_procs::DOORS;
use serde_json::json;
use std::collections::HashMap;
use std::io::Write;
use lico_os::fd::{AsRawFd, IntoRawFd};
use lico_os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::core::{Config, Shared};

#[repr(C)]
struct Rlimit {
    cur: u64,
    max: u64,
}

extern "C" {
    fn umask(mask: u32) -> u32;
    fn getrlimit(resource: i32, limit: *mut Rlimit) -> i32;
    fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    fn getuid() -> u32;
    fn flock(fd: i32, operation: i32) -> i32;
}

/// Raise the descriptor limit to its hard maximum: every session and connection holds a few.
fn raise_descriptor_limit() {
    let mut limit = Rlimit { cur: 0, max: 0 };
    unsafe {
        if getrlimit(7, &mut limit) == 0 && limit.cur < limit.max {
            limit.cur = limit.max;
            setrlimit(7, &limit);
        }
    }
}

fn refuse(message: &str) -> ! {
    eprintln!("lico-host: {message}");
    std::process::exit(2);
}

pub fn run(args: Vec<String>) {
    if !renew::answered(&args) {
        lico_procs::run_as_spawner(move || serve(args)) // the main thread starts every program: they go on when it becomes another build (M31-P12)
    }
}

fn serve(args: Vec<String>) {
    let arg = |name: &str, default: &str| args.windows(2).rfind(|w| w[0] == name).map_or(default.to_string(), |w| w[1].clone());
    let socket = arg("--socket", "");
    if socket.is_empty() {
        eprintln!("usage: lico-host --socket PATH [--log-dir DIR] [--agent PATH] [--sessions N] [--producing N] [--rate R] [--history N] [--retain N] [--window N] [--queue-bytes N] [--payload N] [--max-connections N] [--max-sessions N] [--codex PATH] [--codex-arg ARG]... [--agy PATH] [--agy-arg ARG]... [--text | --realistic-text] [--no-renew] [--http-port P|auto --http-token-file FILE]");
        std::process::exit(2);
    }
    // the build before this one left its programs, its listeners and its lock (`host.renew`): nothing of them is made anew
    let mut taken = renew::taken(&args).map(|taken| taken.unwrap_or_else(|why| refuse(why)));
    let socket_dir = std::path::Path::new(&socket).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    // every directory of the host defaults to a place under --state-dir, or else beside the socket
    let state_dir = arg("--state-dir", "");
    if args.iter().any(|a| a == "--llm-proc-root") {
        crate::llm::set_proc_root(PathBuf::from(arg("--llm-proc-root", ""))); // a test gives the host a process table of its own
    }
    if args.iter().any(|a| a == "--chats-scan-max") {
        crate::chats::set_scan_max(arg("--chats-scan-max", "").parse().expect("chats-scan-max")); // fewer records in the index than the default bound (the tests of the bound)
    }
    let base = if state_dir.is_empty() { socket_dir.clone() } else { PathBuf::from(&state_dir) };
    let log_dir = PathBuf::from(arg("--log-dir", base.join("lico-log").to_str().unwrap_or("lico-log")));
    // the session kind `agy` (M25): registered here, where its program is known, and before the sessions of an earlier run are recovered (a stored one needs its driver)
    lico_driver::register(Arc::new(crate::agy::Port::new(PathBuf::from(arg("--agy", "agy")), args.windows(2).filter(|w| w[0] == "--agy-arg").map(|w| w[1].clone()).collect())));
    crate::login::set_agy_program(PathBuf::from(arg("--agy", "agy"))); // the sign-in of an account of agy runs the same program (`M25-P11`)
    let agent_default = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("lico-synth-agent"))).unwrap_or_default();
    let cfg = Config {
        log_dir: log_dir.clone(),
        login_bin: if args.iter().any(|a| a == "--login-bin") { Some(PathBuf::from(arg("--login-bin", ""))) } else { None },
        login_timeout: arg("--login-timeout", "300").parse().expect("login-timeout"),
        login_args: args.windows(2).filter(|w| w[0] == "--login-arg").map(|w| w[1].clone()).collect(),
        agent: PathBuf::from(arg("--agent", agent_default.to_str().unwrap_or(""))),
        retain: arg("--retain", "0").parse().expect("retain"), // 0 = every record is kept (the default); N = at least N records, the oldest whole segments dropped
        window: arg("--window", "64").parse::<usize>().expect("window").max(session::SNAPSHOT_LINES),
        queue_bytes: arg("--queue-bytes", "1048576").parse().expect("queue-bytes"),
        payload: arg("--payload", "1024").parse().expect("payload"),
        max_sessions: arg("--max-sessions", "256").parse().expect("max-sessions"),
        codex: PathBuf::from(arg("--codex", "codex")),
        codex_args: {
            let given: Vec<String> = args.windows(2).filter(|w| w[0] == "--codex-arg").map(|w| w[1].clone()).collect();
            if given.is_empty() { vec!["app-server".to_string()] } else { given }
        },
        workspace_root: base.join("workspaces"),
        handoff_dir: base.join("handoff"),
        claude: PathBuf::from(arg("--claude", "claude")),
        claude_args: args.windows(2).filter(|w| w[0] == "--claude-arg").map(|w| w[1].clone()).collect(),
        cred_bin: if args.iter().any(|a| a == "--cred-bin") { PathBuf::from(arg("--cred-bin", "")) } else { std::env::current_exe().unwrap_or_default() },
        cred_args: if args.iter().any(|a| a == "--cred-bin") { Vec::new() } else { vec!["cred".to_string()] }, // this program is its own credential command
        cred_dir: PathBuf::from(arg("--cred-dir", base.join("credentials").to_str().unwrap_or("credentials"))),
        job_bin: if args.iter().any(|a| a == "--job-bin") { PathBuf::from(arg("--job-bin", "")) } else { std::env::current_exe().unwrap_or_default() }, // an X job is this very program, called as `xjob`
        accounts_dir: PathBuf::from(arg("--accounts-dir", base.join("accounts").to_str().unwrap_or("accounts"))),
        registry_dir: PathBuf::from(arg("--registry-dir", base.join("registry").to_str().unwrap_or("registry"))),
        ssh_bin: PathBuf::from(arg("--ssh", "ssh")),
        ssh_config: if args.iter().any(|a| a == "--ssh-config") { Some(PathBuf::from(arg("--ssh-config", ""))) } else { None },
        text: args.iter().any(|a| a == "--text" || a == "--realistic-text"),
        realistic_text: args.iter().any(|a| a == "--realistic-text"),
    };
    let (lock, startup_keep) = {
        use lico_os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        // the socket lives in a directory only its owner can enter
        match std::fs::metadata(&socket_dir) {
            Ok(meta) if meta.is_dir() && meta.mode() & 0o077 == 0 && meta.uid() == unsafe { getuid() } => {}
            _ => refuse("the socket directory must exist, belong to this user and have mode 0700"),
        }
        // one host per socket: a live one is never replaced from behind (it would lose its socket and its segments). A host of any build answers on
        // the socket; two that start at the same moment are told apart by a lock that lives as long as the process.
        let lock = if let Some(taken) = &taken {
            taken.lock
        } else {
            if lico_os::unix::net::UnixStream::connect(&socket).is_ok() {
                refuse("a host is already running on this socket");
            }
            use lico_os::unix::fs::OpenOptionsExt;
            let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(format!("{socket}.lock")).unwrap_or_else(|_| refuse("cannot open the lock beside the socket"));
            if unsafe { flock(lock.as_raw_fd(), 2 | 4) } != 0 {
                refuse("a host is already starting on this socket");
            }
            lock.into_raw_fd() // closed (and so released) only when the process ends
        };
        // the segments of registered sessions are kept (they are recovered below); the segments of anything else
        // (synthetic sessions of an earlier run) are removed, and a directory that holds other files is never touched
        let keep = registry::registered_ids(&cfg.registry_dir).unwrap_or_else(|why| refuse(&why));
        if log_dir.exists() {
            let name_of = |e: &std::fs::DirEntry| e.file_name().to_string_lossy().to_string();
            let entries: Vec<std::fs::DirEntry> = std::fs::read_dir(&log_dir).map_or_else(|_| refuse("cannot read the log directory"), |it| it.flatten().collect());
            if !log_dir.is_dir() || entries.iter().any(|e| !name_of(e).ends_with(".seg") && !name_of(e).ends_with(".damaged")) {
                refuse("the log directory holds files that are not session segments; refusing to clear it");
            }
            for entry in &entries {
                let name = name_of(entry);
                let owner = name.split('.').next().unwrap_or("");
                if (name.ends_with(".seg") || name.ends_with(".damaged")) && !keep.contains(owner) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        crate::stamps::sweep(&log_dir, &keep); // the files of the times of sessions nobody knows go with their logs
        lico_agy_store::cursor::sweep(&log_dir, &keep); // and the files of where a conversation of agy was opened
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&base).expect("state dir");
        lico_os::restrict_private(&base);
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&log_dir).expect("log dir");
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&cfg.registry_dir).expect("registry dir");
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&cfg.workspace_root).expect("workspace root");
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&cfg.handoff_dir).expect("handoff dir");
        for dir in [&base, &log_dir, &cfg.registry_dir, &cfg.workspace_root, &cfg.handoff_dir] {
            lico_os::restrict_private(dir);
        }
        crate::handoff::sweep(&cfg.handoff_dir, session::now_secs()); // received files older than their time go at start, and the oldest of all when the folders of all sessions together are over their budget
        if taken.is_none() {
            crate::pasted::prepare(&cfg.handoff_dir).expect("pasted dir"); // 0700, and every file a window left in it is removed
            crate::capture_files::prepare(&cfg.handoff_dir).expect("captures dir"); // 0700 and empty: what an earlier host left of a capture goes
            crate::tools::reset(base.join("tools")).expect("tools dir");
        }
        let _ = std::fs::set_permissions(&log_dir, std::fs::Permissions::from_mode(0o700));
        lico_os::restrict_private(&log_dir);
        (lock, keep)
    };
    // the loopback port is taken here, before any session starts and before the ready line: `auto` asks the system for a free one, and a port that is taken
    // ends the host with a word instead of leaving one that said `ready` and has no listener
    let http_port = arg("--http-port", "0");
    let wanted_port = wanted_http_port(&http_port).unwrap_or_else(|why| refuse(why));
    let left = taken.as_mut().map(|taken| taken.http.take());
    let http_listener = if left.is_some() { None } else { wanted_port }.map(|wanted| http_api::bind(wanted).unwrap_or_else(|why| refuse(&format!("cannot take the loopback port 127.0.0.1:{wanted}: {why}"))));
    #[cfg(windows)]
    lico_os::sys::end_children_with_me();
    raise_descriptor_limit();
    let sessions: usize = arg("--sessions", "1").parse().expect("sessions");
    let producing: usize = arg("--producing", "1").parse().expect("producing");
    let rate: u64 = arg("--rate", "100").parse::<f64>().expect("rate") as u64;
    let history: u64 = arg("--history", "5000").parse().expect("history");
    let size = cfg.payload;
    let accounts_dir = cfg.accounts_dir.clone();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute()) {
        crate::ipc::roles::own_home(home); // where a session of agy with no account runs, and so where its settings are (`M31-P07`)
    }
    let shared = Arc::new(Shared { cfg, sessions: RwLock::new(Vec::new()), views: Mutex::new(HashMap::new()), started: Instant::now(), pending_creates: AtomicUsize::new(0), accounts: crate::slot::Slot::with(Mutex::new(accounts::Accounts::load(&accounts_dir).unwrap_or_else(|why| refuse(&why)))), logins: Default::default(), clip: Default::default(), calls: Default::default(), panes: Default::default() });
    crate::notify::register(&shared, &socket);
    registry::recover(&shared).unwrap_or_else(|why| refuse(&why)); // sessions of an earlier run come back as disconnected
    let left_socket = taken.map(|taken| {
        let socket = taken.socket.try_clone().expect("the socket of the build before");
        taken.go_on(&shared, base.join("tools")).expect("what the build before left");
        socket
    });
    crate::earlier::find_again(&shared); // the conversations sessions went on from before they were remembered
    crate::ipc::said_live::start(&shared); // what is said in every conversation is kept to be found at once (M33-P52)
    chats::prewarm(&shared, std::sync::Arc::new(crate::chats_port::HostAccountsPort)); // the chat indexes of the homes that exist are built in the background, so the first list is ready
    if let Some(state) = shared.cfg.registry_dir.parent() { chats::archived::open(state); crate::quota::open(state); } // before any session is listed or resumed
    chats::follow::start(shared.clone(), std::sync::Arc::new(crate::chats_port::HostAccountsPort)); // what another process says in a conversation that Lico shows is added to the tab (M25-P32)
    signin::refresh_all(&shared); // each account is asked once whether it is signed in (in the background; M25-P23)
    lico_archive::start_schedule(); // the copy of every conversation the programs keep: one pass a minute after start, then every half hour (only when a folder is set; M25-P29)
    {
        // durability policy: the logs are synced to disk about once a second while records arrive, and the registry is
        // rewritten within a second of a change; a power cut can lose the last second, never leave a torn record read as data
        let shared = shared.clone();
        std::thread::spawn(move || {
            let mut tick: u32 = 0;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(_pass) = DOORS.enter() else { lico_procs::rest() }; // after the sleep: a change of the build waits for the work alone
                crate::vdisplay::sweep_idle();
                crate::quota::keep();
                crate::ipc::decision_tick(&shared);
                let sessions: Vec<_> = shared.sessions.read().unwrap().clone();
                for session in sessions {
                    session.lock().unwrap().sync_log();
                }
                if crate::flags::take_dirty() {
                    registry::save(&shared);
                }
                tick = tick.wrapping_add(1);
                if tick % 60 == 0 {
                    lico_board::shrink_all_memory();
                    crate::ipc::said_live::shrink_memory();
                    lico_util::heap::trim_heap();
                }
            }
        });
    }
    {
        let shared = shared.clone();
        std::thread::spawn(move || loop {
            crate::flags::wait_soon();
            let Some(_pass) = DOORS.enter() else { lico_procs::rest() };
            registry::save(&shared); // (what went over to a new conversation and was taken up there is not given to it again, M36-P02)
        });
    }
    for index in 0..if left_socket.is_some() { 0 } else { sessions } {
        let live = index < producing;
        if core::start_session(&shared, live, if live { rate } else { 0 }, history, size, !live).is_err() {
            refuse("cannot start the first sessions");
        }
    }
    let _chrome_watch = crate::account_chrome::owner_config_root().and_then(|cfg| {
        let shared = shared.clone();
        crate::account_chrome_watch::start(cfg, move || crate::account_keys::sync_agy_chrome_all(&shared))
    });
    crate::account_keys::sync_agy_chrome_all(&shared);
    let _gh_watch = crate::account_keys::owner_gh_hosts_path().and_then(|hosts| {
        let shared = shared.clone();
        crate::account_gh_watch::start(hosts, move || crate::account_keys::sync_gh_all(&shared))
    });
    crate::account_keys::ensure_doors_all(&shared);
    crate::account_keys::sync_gh_all(&shared);
    let ids: Vec<String> = shared.sessions.read().unwrap().iter().map(|s| s.lock().unwrap().id.clone()).collect();
    let ready_again = left_socket.is_some(); // its socket and its token are the ones the windows know, and nobody reads a second ready line
    let listener = left_socket.unwrap_or_else(|| {
        use lico_os::unix::fs::PermissionsExt;
        let _ = std::fs::remove_file(&socket);
        let previous = unsafe { umask(0o077) }; // never group- or world-accessible, even briefly
        let listener = UnixListener::bind(&socket).expect("bind");
        unsafe { umask(previous) };
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).expect("socket mode");
        lico_os::restrict_private(std::path::Path::new(&socket));
        listener
    });
    // the control credential for the loopback listener goes to a private file, never to a log, argv or the ready line
    let http = left.flatten().or_else(|| http_listener.map(|listener| {
        use lico_os::unix::fs::OpenOptionsExt;
        let token_file = arg("--http-token-file", "");
        assert!(!token_file.is_empty(), "--http-token-file is required with --http-port");
        let token = lico_util::random::random_hex(16);
        let _ = std::fs::remove_file(&token_file); // never reuse an existing file or follow a link planted there
        let mut file = std::fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&token_file).expect("token file");
        lico_os::restrict_private(std::path::Path::new(&token_file));
        file.write_all(token.as_bytes()).expect("token file");
        (listener, token)
    }));
    let mut ready = json!({"ready": 1, "pid": std::process::id(), "sessions": ids});
    let http = http.map(|(listener, token)| {
        let port = listener.local_addr().expect("loopback address").port();
        ready["http_port"] = json!(port);
        lico_driver::note_listening(port); // no page may reach this door through an adapter
        let (shared, said, fd) = (shared.clone(), token.clone(), listener.as_raw_fd());
        thread::spawn(move || http_api::serve(listener, shared, token));
        (fd, said)
    });
    let cap: usize = arg("--max-connections", "256").parse().expect("max-connections");
    if !args.iter().any(|a| a == "--no-renew") {
        renew::serve(renew::Standing { args, lock, socket: listener.as_raw_fd(), http });
    }
    if !ready_again {
        println!("{ready}");
        let _ = std::io::stdout().flush();
        let (shared, state) = (
            shared.clone(),
            shared.cfg.registry_dir.parent().map(PathBuf::from).unwrap_or_else(|| base.clone()),
        );
        thread::spawn(move || {
            crate::session_tmp::sweep_orphans_with(&state, |id| {
                startup_keep.contains(id)
                    || shared
                        .sessions
                        .read()
                        .unwrap_or_else(|p| p.into_inner())
                        .iter()
                        .any(|s| s.lock().unwrap_or_else(|p| p.into_inner()).id == id)
            });
        });
    }
    let active = Arc::new(AtomicUsize::new(0));
    loop {
        let Some(_pass) = DOORS.next(listener.as_raw_fd()) else { lico_procs::rest() }; // what waits here is taken by the next build
        let Ok((mut stream, _)) = listener.accept() else {
            thread::sleep(std::time::Duration::from_millis(50)); // out of descriptors or a failed accept: do not spin
            continue;
        };
        if active.load(Ordering::Relaxed) >= cap {
            // a bounded number of local connections: the rest are told the host is busy and closed
            let _ = stream.write_all(b"{\"v\":1,\"ok\":0,\"error\":\"busy\"}\n");
            continue;
        }
        active.fetch_add(1, Ordering::Relaxed);
        let (shared, active) = (shared.clone(), active.clone());
        thread::spawn(move || {
            ipc::connection(stream, shared);
            active.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

fn wanted_http_port(http_port: &str) -> Result<Option<u16>, &'static str> {
    match http_port {
        "auto" => Ok(Some(0)),
        number => match number.parse::<u16>() {
            Ok(0) => Ok(None), // any way to write zero: no listener
            Ok(port) => Ok(Some(port)),
            Err(_) => Err("--http-port is a port number or `auto`"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::wanted_http_port;

    #[test]
    fn http_port_parses_zero_auto_port_and_invalid() {
        assert_eq!(wanted_http_port("0"), Ok(None));
        assert_eq!(wanted_http_port("auto"), Ok(Some(0)));
        assert_eq!(wanted_http_port("8080"), Ok(Some(8080)));
        assert!(wanted_http_port("not-a-port").is_err());
    }
}
