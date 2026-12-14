//! The contract of `lico-terminal`: the seven operations through `Terminals::run`, the validator the host's two doors share, the short environment of a shell, the choice of the shell and
//! the table's limits, through the public names only. A terminal here is a real shell script on a real pty; every test owns its table and closes it when it ends (a guard), and a watchdog
//! closes every terminal after 20 seconds so that a watch that never comes fails the test instead of hanging it.

use lico_terminal::{child_env, choose_shell, valid, valid_tab_id, Host, Terminals, DEFAULT_SIZE, MAX_INPUT, MAX_TERMINALS, NAMES};
use serde_json::{json, Map, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

type Reply = Result<Map<String, Value>, &'static str>;

fn req(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn plain_folder(path: &str) -> Result<String, &'static str> {
    std::fs::canonicalize(path).map(|c| c.to_string_lossy().into_owned()).map_err(|_| "folder_missing")
}

/// A table of terminals, a folder of the test's own and what ends them: the guard closes every terminal and removes the folder, the watchdog closes them after 20 seconds.
struct World {
    terminals: Arc<Terminals>,
    dir: PathBuf,
    scripts: Mutex<u32>,
    vars: Vec<(String, String)>,
    finished: Arc<AtomicBool>,
}

impl World {
    fn new() -> World {
        static SPAWNER: Once = Once::new();
        static N: AtomicU32 = AtomicU32::new(0);
        SPAWNER.call_once(lico_procs::init_spawner);
        let dir = std::env::temp_dir().join(format!("lico-terminal-contract-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        let vars = vec![("PATH".to_string(), std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into())), ("HOME".to_string(), dir.to_string_lossy().into_owned())];
        let (terminals, finished) = (Terminals::new(), Arc::new(AtomicBool::new(false)));
        let (watched, flag) = (terminals.clone(), finished.clone());
        std::thread::spawn(move || {
            for _ in 0..200 {
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            watched.close_all();
        });
        World { terminals, dir, scripts: Mutex::new(0), vars, finished }
    }

    fn script(&self, body: &str) -> String {
        let mut n = self.scripts.lock().unwrap();
        *n += 1;
        let path = self.dir.join(format!("s{n}.sh"));
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn call(&self, v: Value) -> Reply {
        let request = req(v);
        let op = request["op"].as_str().unwrap().to_string();
        assert!(valid(&op, &request), "{request:?}");
        self.terminals.run(&op, &request, &Host { folder: &plain_folder, ssh_open: None, vars: self.vars.clone() })
    }

    fn open(&self, body: &str) -> String {
        let shell = self.script(body);
        self.call(json!({"op": "terminal.open", "cwd": self.dir.to_string_lossy(), "shell": shell})).unwrap()["tab"].as_str().unwrap().to_string()
    }

    /// Watches until `pred` is true of the answer; the watchdog ends a watch that never comes.
    fn until(&self, tab: &str, what: &str, pred: impl Fn(&Map<String, Value>) -> bool) -> Map<String, Value> {
        let (mut seq, mut last) = (0, String::new());
        loop {
            match self.call(json!({"op": "terminal.watch", "tab": tab, "seq": seq})) {
                Ok(w) => {
                    seq = w["seq"].as_u64().unwrap();
                    last = screen(&w);
                    if pred(&w) {
                        return w;
                    }
                }
                Err(e) => panic!("the terminal never showed {what} ({e}); its screen was:\n{last}"),
            }
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.finished.store(true, Ordering::SeqCst);
        self.terminals.close_all();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn screen(w: &Map<String, Value>) -> String {
    let lines = w["lines"].as_array().cloned().unwrap_or_default();
    lines.iter().map(|l| l.as_array().unwrap().iter().map(|r| r[0].as_str().unwrap()).collect::<String>()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_terminal_opens_shows_what_the_shell_writes_takes_input_resizes_gives_its_text_and_closes() {
    let w = World::new();
    let tab = w.open("echo ready-contract; read line; echo got-$line; exec sleep 30");
    assert_eq!(tab, "t1");
    w.until(&tab, "the first words", |s| screen(s).contains("ready-contract"));
    assert_eq!(w.call(json!({"op": "terminal.input", "tab": tab, "text": "abc\n"})).unwrap()["written"], json!(4));
    let seen = w.until(&tab, "what the shell said back", |s| screen(s).contains("got-abc"));
    assert_eq!((seen["cols"].clone(), seen["rows"].clone()), (json!(DEFAULT_SIZE.0), json!(DEFAULT_SIZE.1)), "a terminal opened with no size has the default one");

    // the text between two places of the screen, and the same input as bytes
    let said = w.call(json!({"op": "terminal.text", "tab": tab, "from": [0, 0], "to": [3, 0]})).unwrap();
    assert!(said["text"].as_str().unwrap().contains("ready-contract"), "{said:?}");
    let bytes = lico_util::base64::base64_encode(b"x");
    assert_eq!(w.call(json!({"op": "terminal.input", "tab": tab, "data": bytes})).unwrap()["written"], json!(1));

    assert_eq!(w.call(json!({"op": "terminal.resize", "tab": tab, "cols": 100, "rows": 30})).unwrap(), req(json!({"cols": 100, "rows": 30})));
    let list = w.call(json!({"op": "terminal.list"})).unwrap();
    assert_eq!(list["max_terminals"], json!(MAX_TERMINALS));
    let rows = list["terminals"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0]["tab"].clone(), rows[0]["cols"].clone(), rows[0]["rows"].clone()), (json!("t1"), json!(100), json!(30)), "{rows:?}");

    assert_eq!(w.call(json!({"op": "terminal.close", "tab": tab})).unwrap()["closed"], json!(true));
    assert_eq!(w.call(json!({"op": "terminal.list"})).unwrap()["terminals"], json!([]));
    for op in [json!({"op": "terminal.close", "tab": tab}), json!({"op": "terminal.watch", "tab": tab}), json!({"op": "terminal.input", "tab": tab, "text": "x"})] {
        assert_eq!(w.call(op.clone()), Err("unknown_tab"), "{op}: a closed terminal is gone");
    }
}

#[test]
fn the_folder_is_the_one_the_host_checks_and_a_refusal_is_the_reply_and_starts_nothing() {
    let w = World::new();
    let shell = w.script("exec sleep 30");
    let asked = Mutex::new(Vec::new());
    let refuse = |p: &str| {
        asked.lock().unwrap().push(p.to_string());
        Err("folder_protected")
    };
    let host = Host { folder: &refuse, ssh_open: None, vars: w.vars.clone() };
    let open = |v: Value| w.terminals.run("terminal.open", &req(v), &host);
    assert_eq!(open(json!({"op": "terminal.open", "cwd": "/anywhere", "shell": shell})), Err("folder_protected"));
    assert_eq!(open(json!({"op": "terminal.open", "shell": shell})), Err("folder_protected"));
    assert_eq!(*asked.lock().unwrap(), vec!["/anywhere".to_string(), w.dir.to_string_lossy().into_owned()], "no folder asked for: the home folder of the host is the one checked");
    assert_eq!(w.call(json!({"op": "terminal.list"})).unwrap()["terminals"], json!([]), "nothing was started");
    assert_eq!(w.call(json!({"op": "terminal.open", "cwd": w.dir.to_string_lossy(), "shell": w.dir.join("none.sh").to_string_lossy()})), Err("shell_missing"), "a shell that is not there is not replaced");
}

#[test]
fn the_ninth_terminal_is_refused_and_a_closed_one_makes_room() {
    assert_eq!(MAX_TERMINALS, 8, "the number is written out here: the test must not follow the constant");
    let w = World::new();
    let tabs: Vec<String> = (0..8).map(|_| w.open("exec sleep 30")).collect();
    let shell = w.script("exec sleep 30");
    let ninth = json!({"op": "terminal.open", "cwd": w.dir.to_string_lossy(), "shell": shell});
    assert_eq!(w.call(ninth.clone()), Err("tab_limit"));
    w.call(json!({"op": "terminal.close", "tab": tabs[3]})).unwrap();
    assert_eq!(w.call(ninth).unwrap()["tab"], json!("t9"), "an id is not used again");
}

#[test]
fn close_all_ends_every_terminal_and_releases_every_watch() {
    let w = World::new();
    let tab = w.open("exec sleep 30");
    w.open("exec sleep 30");
    let seq = w.call(json!({"op": "terminal.watch", "tab": tab, "seq": 0})).unwrap()["seq"].as_u64().unwrap();
    let (terminals, vars, tab2) = (w.terminals.clone(), w.vars.clone(), tab.clone());
    let waiting = std::thread::spawn(move || terminals.run("terminal.watch", &req(json!({"op": "terminal.watch", "tab": tab2, "seq": seq})), &Host { folder: &plain_folder, ssh_open: None, vars }));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!waiting.is_finished(), "a watch with nothing new waits");
    w.terminals.close_all();
    assert_eq!(waiting.join().unwrap(), Err("unknown_tab"), "the stop releases the watch");
    assert_eq!(w.call(json!({"op": "terminal.list"})).unwrap()["terminals"], json!([]));
}

#[test]
fn the_names_and_the_limits_are_what_the_hosts_doors_were_written_against() {
    assert_eq!(NAMES, ["terminal.open", "terminal.list", "terminal.close", "terminal.input", "terminal.resize", "terminal.watch", "terminal.text"]);
    assert_eq!(MAX_INPUT, 65_536);
    assert_eq!(DEFAULT_SIZE, (80, 24));
}

#[test]
fn the_validator_accepts_exactly_the_fields_of_each_operation_and_one_payload_of_an_input() {
    let ok = |v: Value| {
        let r = req(v);
        valid(r["op"].as_str().unwrap(), &r)
    };
    for good in [
        json!({"op": "terminal.open"}),
        json!({"op": "terminal.open", "v": 1, "id": "a", "cwd": "/work", "shell": "/bin/sh", "cols": 80, "rows": 24}),
        json!({"op": "terminal.open", "ssh_host": "gpu-box", "cwd": "/srv/app"}),
        json!({"op": "terminal.open", "ssh_host": "gpu-box"}),
        json!({"op": "terminal.list"}),
        json!({"op": "terminal.close", "tab": "t1"}),
        json!({"op": "terminal.input", "tab": "t2", "text": "ls\n"}),
        json!({"op": "terminal.resize", "tab": "t3", "cols": 100, "rows": 30}),
        json!({"op": "terminal.watch", "tab": "t4", "seq": 7, "scroll": 3}),
        json!({"op": "terminal.text", "tab": "t5", "from": [0, 0], "to": [2, 10]}),
    ] {
        assert!(ok(good.clone()), "{good}");
    }
    for bad in [
        json!({"op": "terminal.nothing"}),
        json!({"op": "terminal.list", "tab": "t1"}),
        json!({"op": "terminal.close"}),
        json!({"op": "terminal.close", "tab": "t0"}),
        json!({"op": "terminal.close", "tab": "t01"}),
        json!({"op": "terminal.close", "tab": "x1"}),
        json!({"op": "terminal.open", "shell": "relative/sh"}),
        json!({"op": "terminal.open", "cols": 0}),
        json!({"op": "terminal.open", "v": 2}),
        json!({"op": "terminal.open", "ssh_host": "-bad"}),
        json!({"op": "terminal.open", "ssh_host": "bad host"}),
        json!({"op": "terminal.open", "ssh_host": "gpu-box", "shell": "/bin/sh"}),
        json!({"op": "terminal.input", "tab": "t1"}),
        json!({"op": "terminal.input", "tab": "t1", "text": ""}),
        json!({"op": "terminal.input", "tab": "t1", "text": "a", "data": "YQ=="}),
        json!({"op": "terminal.input", "tab": "t1", "text": "x".repeat(65_537)}),
        json!({"op": "terminal.resize", "tab": "t1", "cols": 80}),
        json!({"op": "terminal.watch", "tab": "t1", "seq": -1}),
        json!({"op": "terminal.text", "tab": "t1", "from": [0, 0]}),
    ] {
        assert!(!ok(bad.clone()), "{bad}");
    }
    assert!(valid_tab_id(&json!("t12")) && !valid_tab_id(&json!("t")) && !valid_tab_id(&json!(1)) && !valid_tab_id(&json!("t12345678")));
}

#[test]
fn a_shell_is_given_the_short_list_of_names_and_the_terminal_variables_and_nothing_else() {
    let host = |names: &[&str]| names.iter().map(|n| (n.to_string(), format!("value-of-{n}"))).collect::<Vec<_>>();
    let given: Vec<String> = child_env(host(&["PATH", "HOME", "LANG", "LC_ALL", "XDG_RUNTIME_DIR", "LICO_SOCKET", "SSH_AUTH_SOCK", "INPUTRC", "LICO_SECRET", "BASH_ENV", "AWS_SECRET_ACCESS_KEY", "HF_TOKEN", "lc_all", "Path"]))
        .into_iter()
        .map(|(k, _)| k)
        .collect();
    assert_eq!(given, ["PATH", "HOME", "LANG", "LC_ALL", "XDG_RUNTIME_DIR", "LICO_SOCKET", "SSH_AUTH_SOCK", "INPUTRC", "TERM", "COLORTERM"], "listed names in the host's order, then the two of the emulator; a name is matched in its case");
    let terms: Vec<(String, String)> = child_env(host(&["TERM", "COLORTERM"]));
    assert_eq!(terms, [("TERM".to_string(), "xterm-256color".to_string()), ("COLORTERM".to_string(), "truecolor".to_string())], "the host's own TERM is not the terminal's");
}

#[test]
fn the_shell_asked_for_is_never_replaced_and_the_default_is_the_persons_then_bin_sh() {
    let only = |ok: &'static [&'static str]| move |s: &str| ok.contains(&s);
    assert_eq!(choose_shell(Some("/opt/asked"), Some("/bin/zsh"), &only(&["/opt/asked", "/bin/zsh", "/bin/sh"])), Ok("/opt/asked".to_string()));
    assert_eq!(choose_shell(Some("/opt/asked"), Some("/bin/zsh"), &only(&["/bin/zsh", "/bin/sh"])), Err("shell_missing"), "asked for and not there: not replaced");
    assert_eq!(choose_shell(None, Some("/bin/zsh"), &only(&["/bin/zsh", "/bin/sh"])), Ok("/bin/zsh".to_string()));
    assert_eq!(choose_shell(None, Some("zsh"), &only(&["/bin/sh"])), Ok("/bin/sh".to_string()), "a shell that is no absolute path is not taken");
    assert_eq!(choose_shell(None, Some("/bin/zsh"), &only(&["/bin/sh"])), Ok("/bin/sh".to_string()), "the person's shell is not there: /bin/sh");
    assert_eq!(choose_shell(None, None, &only(&[])), Err("shell_missing"));
}

#[test]
fn ssh_terminal_open_uses_ssh_open_hook_preserves_ssh_host_and_requires_hook() {
    let w = World::new();
    let no_hook = json!({"op": "terminal.open", "ssh_host": "gpu-box"});
    assert_eq!(w.call(no_hook.clone()), Err("bad_request"));

    let shell = w.script("printf 'ssh:%s\\n' \"$PWD\"; exec sleep 30");
    let seen = Mutex::new(None);
    let opener = |host: &str, cwd: Option<&str>| -> Result<(std::process::Command, String, String), &'static str> {
        *seen.lock().unwrap() = Some((host.to_string(), cwd.map(str::to_string)));
        let mut cmd = std::process::Command::new(&shell);
        cmd.current_dir(&w.dir);
        Ok((cmd, cwd.unwrap_or("~").to_string(), "/usr/bin/ssh".to_string()))
    };
    let host = Host::of_process(&plain_folder).with_ssh(&opener);
    let mut vars = host;
    vars.vars = w.vars.clone();
    let r = w.terminals.run("terminal.open", &req(json!({"op": "terminal.open", "ssh_host": "gpu-box", "cwd": "/srv/app"})), &vars).unwrap();
    assert_eq!(*seen.lock().unwrap(), Some(("gpu-box".to_string(), Some("/srv/app".to_string()))));
    assert_eq!((r["ssh_host"].clone(), r["cwd"].clone()), (json!("gpu-box"), json!("/srv/app")));
    let list = w.call(json!({"op": "terminal.list"})).unwrap();
    assert_eq!(list["terminals"][0]["ssh_host"], json!("gpu-box"));
    w.until(r["tab"].as_str().unwrap(), "ssh:", |snap| screen(snap).contains("ssh:"));
}
