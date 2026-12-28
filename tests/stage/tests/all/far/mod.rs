//! Work on other computers of the person, reached with `ssh`. No connection leaves this machine: `ssh` is the stand-in whose computers are folders (`lico_stage::Computers`).

mod accounts;
mod dropped;
mod files;
mod hosts;
mod kept;
mod llm_dialog_follow_up;
mod llm_end_to_end;
mod llm_end_to_end_m13;
mod llm_window;
mod local;
mod words;
mod work;

use lico_stage::model_server::{processes_at, ModelServer, Process, Socket};
use lico_stage::{centre, claude_args, host, http, lines, wait_until, Computers, Conn, Desk, Folder, Host, Start, Window};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

const BOX: &str = "gpu-box";

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn mode(path: &Path) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(&path.metadata().unwrap_or_else(|cause| panic!("{}: {cause}", path.display())).permissions()) & 0o777
}

/// A host with the HTTP door, and the token of it.
fn with_http(folder: &Folder, start: Start) -> (Host, impl Fn(&str, &str, Option<Value>) -> (u16, Value)) {
    let token = folder.join("http.token");
    let host = host(folder, start.args(["--text", "--http-port", "auto", "--http-token-file"]).arg(&token));
    let (port, token) = (host.http_port.expect("a port"), std::fs::read_to_string(token).unwrap());
    (host, move |method: &str, path: &str, body: Option<Value>| http::api(port, token.trim(), method, path, body))
}

/// What the command line prints, which must be one JSON answer.
fn printed(host: &Host, args: &[&str]) -> Value {
    let done = host.cli(args);
    serde_json::from_slice(&done.stdout).unwrap_or_else(|cause| panic!("{args:?}: {cause} {done:?}"))
}

/// Text in a path or a query of an address.
fn quoted(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The computers most tests work on: `gpu-box` with a project and both programs, `build-srv` with nothing on it, `offline-box` that is not found and `hang-box` that takes its time.
struct Bench {
    computers: Computers,
    home: PathBuf,
    /// `~/projects/experiment`, a git repository.
    project: PathBuf,
}

fn bench(folder: &Folder) -> Bench {
    let computers = Computers::new(folder, &[BOX, "build-srv", "offline-box", "hang-box"], &[BOX, "build-srv"]);
    let home = computers.home(BOX).canonicalize().unwrap();
    let (project, own) = (home.join("projects/experiment"), home.join(".local/state/lico"));
    std::fs::create_dir_all(project.join("sub")).unwrap();
    lico_stage::seeds::private_folder(&own);
    for (at, said) in [
        (project.join("README.md"), "# Remote GPU Experiment\nReady on gpu-box.\n"),
        (project.join("report.html"), "<!doctype html><html><body>Remote Report</body></html>\n"),
        (project.join(".env.local"), "GPU_SLOT=0\n"),
        (project.join("sub/notes.txt"), "sub-note\n"),
        (own.join("secret.txt"), "do-not-read\n"),
    ] {
        std::fs::write(at, said).unwrap();
    }
    std::os::unix::fs::symlink("/etc/hosts", project.join("escape_link")).unwrap();
    assert!(std::process::Command::new("git").args(["init", "-q"]).current_dir(&project).status().unwrap().success());
    ["claude", "codex"].iter().for_each(|kind| computers.install(BOX, kind));
    Bench { computers, home, project }
}

/// A new account on a computer: its id.
fn account_there(conn: &mut Conn, provider: &str, label: &str, computer: &str) -> String {
    conn.ok(json!({"op": "account.create", "provider": provider, "label": label, "ssh_host": computer}))["account"].as_str().unwrap().to_string()
}

// ---- chats of a model that runs on `gpu-box`, kept in the home there ----

const REPLY: &str = "Remote SSH reply OK";
const FIRST: &str = "remember the number 42";

/// `gpu-box` with a server of models, and the arguments of a host that reaches it.
struct Models {
    server: ModelServer,
    /// The home of the person on `gpu-box`.
    home: PathBuf,
    /// Where the chats of models are kept there.
    kept: PathBuf,
    args: Vec<OsString>,
}

fn models(folder: &Folder) -> Models {
    let computers = Computers::new(folder, &[BOX], &[BOX]);
    let home = computers.home(BOX).canonicalize().unwrap();
    let args = [claude_args(folder), computers.args()].concat();
    Models { server: ModelServer::chats(&["remote-llama"], REPLY), kept: home.join(".local/state/lico/kept/local"), home, args }
}

impl Models {
    /// The request of a chat; `there` is false for one of this computer.
    fn chat(&self, there: bool) -> Value {
        let mut made = json!({"op": "session.create", "kind": "local", "endpoint": format!("127.0.0.1:{}", self.server.port), "api": "openai", "model": "remote-llama"});
        if there {
            made["ssh_host"] = BOX.into();
        }
        made
    }

    fn record(&self, name: &str) -> PathBuf {
        self.kept.join(format!("{name}.jsonl"))
    }

    fn said(&self, name: &str) -> String {
        std::fs::read_to_string(self.record(name)).unwrap_or_default()
    }

    /// Another Lico of the person, with a state of its own in `folder`, as on another computer.
    fn another_lico(&self, folder: &Folder) -> Host {
        host(folder, Start::default().args(self.args.clone()))
    }

    /// One turn of a chat that another Lico had, which has ended: the name of its record on `gpu-box`.
    fn chat_of_another_lico(&self, folder: &Folder) -> String {
        let other = self.another_lico(folder);
        let mut conn = other.conn();
        let mut wanted = self.chat(true);
        wanted["cwd"] = text(&self.home).into();
        let made = conn.ok(wanted);
        let name = made["session"].as_str().unwrap().to_string();
        conn.ok(json!({"op": "input", "session": name, "generation": made["generation"], "request_id": "r1", "text": FIRST}));
        wait_until(|| self.said(&name).contains(REPLY));
        name
    }
}

/// The table of processes at `root`: one process that holds these servers, each listening at `address`.
fn table(root: &Path, address: &'static str, servers: &[&ModelServer]) {
    let sockets: Vec<_> = servers.iter().zip(10..).map(|(server, inode)| Socket::listens(address, server.port, inode)).collect();
    let held = sockets.iter().map(|s| s.inode).collect();
    processes_at(root, &sockets, &[Process { pid: 7, name: "serve", sockets: held, readable: true }]);
}

// ---- the window ----

/// The names of a list of things.
fn all<'a>(list: &'a Value, name: &str) -> Vec<&'a str> {
    list.as_array().into_iter().flatten().map(|one| one[name].as_str().unwrap_or("")).collect()
}

fn holds(lines: &Value, words: &str) -> bool {
    lines.as_array().is_some_and(|all| all.iter().any(|line| line.as_str().unwrap_or("").contains(words)))
}

/// The things of `list` that fit, when they are drawn.
fn drawn(list: &Value, fits: impl Fn(&Value) -> bool) -> Option<Value> {
    list.as_array()?.iter().find(|one| one["rect"].is_array() && fits(one)).cloned()
}

/// The person picks a computer on the left side; what the left side says once it has listed the home there.
#[track_caller]
fn picks(window: &Window, computer: &str) -> Value {
    window.click(centre(&window.when(|u| Some(u["sidebar"]["host_rect"].clone()).filter(Value::is_array))));
    let item = window.when(|u| drawn(&u["sidebar"]["host_items"], |i| i["host"] == computer).filter(|_| u["sidebar"]["host_popup_open"] == true));
    window.click(centre(&item["rect"]));
    window.when(|u| (u["sidebar"]["ssh_host"] == computer && u["sidebar"]["loading"].is_null() && u["sidebar"]["chats_loading"] != true).then(|| u["sidebar"].clone()))
}

#[track_caller]
fn presses(window: &Window, button: &str) {
    window.click(centre(&window.when(|u| drawn(&u["toolbar"]["buttons"], |b| b["id"] == button))["rect"]));
}

fn button(u: &Value, id: &str) -> Value {
    u["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == id).unwrap_or_else(|| panic!("no button {id}")).clone()
}

fn tabs(u: &Value) -> Vec<&str> {
    all(&u["tabs"]["items"], "session")
}

/// The files of this computer that hold lines a tab showed, or their times, for a session.
fn line_files(desk: &Desk, session: &str) -> Vec<String> {
    let log = desk.state().join("lico-log");
    let names = [log.clone(), log.with_file_name("lico-log.times")].into_iter().flat_map(|at| std::fs::read_dir(at).into_iter().flatten().flatten()).map(|e| e.file_name().to_string_lossy().into_owned());
    names.filter(|name| name.starts_with(&format!("{session}."))).collect()
}

#[track_caller]
fn has(log: &Path, session: &str, line: &str) {
    wait_until(|| lines(log, session).iter().any(|l| l == line));
}

/// Whether the conversation the window shows has these words on the screen.
fn has_line(u: &Value, words: &str) -> bool {
    holds(&u["shown_lines"], words)
}
