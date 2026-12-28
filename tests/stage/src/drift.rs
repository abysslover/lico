//! What an installed agy or Codex says today against what Lico has written down of it (`src/host/adapters/<program>/capabilities.json`). They update themselves, so no commit waits for this: it is
//! asked by hand, `cargo drift check`, which only says what it finds; `cargo drift accept agy|codex` is the one step that follows an update.
//!
//! The installed program runs in an empty private home with a bare environment: no sign-in is read, no turn of a model runs.

use serde_json::{json, Value};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use crate::provider_record::{json_of, message_errors, problems, Offered};
use crate::proc::signal;
use crate::{repo, Folder, Proc};

pub const PROGRAMS: [&str; 2] = ["agy", "codex"];
const USAGE: &str = "cargo drift check             what the installed programs say today against their records\ncargo drift accept agy|codex  take the record from the installed program, then check it";
/// Where a file may name the version that a record describes: alone in quotes. A number in a sentence says in which version something was seen, and stays.
const NAMED_IN: [&str; 2] = ["src/host/adapters", "tests"];
/// The schema that the pinned Codex generated.
const SCHEMA: &str = "tests/fixtures/codex_app_server/schema";
const SCHEMA_FILES: [&str; 4] = ["ClientRequest.json", "ServerRequest.json", "ServerNotification.json", "ClientNotification.json"];

/// The end of a program that was started, and what it wrote.
struct Said {
    /// As a shell says it, but for a signal: its number below zero.
    code: i32,
    out: String,
    err: String,
}

fn bare(program: &Path, home: &Path) -> Command {
    let mut command = Command::new(program);
    command.env_clear().env("PATH", "/usr/bin:/bin").env("LANG", "C.UTF-8").env("HOME", home).env("CODEX_HOME", home.join(".codex")).current_dir(home);
    command
}

fn once(program: &Path, args: &[&str], upto: Duration) -> Result<Said, String> {
    let place = Folder::new();
    let home = place.folder("home");
    std::fs::create_dir(home.join(".codex")).unwrap(); // Codex wants its folder to be there
    let file = |name: &str| std::fs::File::create(place.join(name)).unwrap();
    let mut command = bare(program, &home);
    command.args(args).stdin(Stdio::null()).stdout(file("out")).stderr(file("err"));
    let mut child = Proc(command.spawn().map_err(|cause| format!("{}: {cause}", program.display()))?);
    let end = child.ends_within(upto).ok_or_else(|| format!("{} did not end in {upto:?}", program.display()))?;
    let read = |name: &str| String::from_utf8_lossy(&std::fs::read(place.join(name)).unwrap()).into_owned();
    Ok(Said { code: end.code().unwrap_or_else(|| -end.signal().unwrap_or_default()), out: read("out"), err: read("err") })
}

/// Starts the program, and once more when a signal ended it: what these starts print hangs on the program alone, so one that something on the computer stopped says nothing. Any other end is the answer.
fn asked(what: &str, program: &Path, args: &[&str], upto: Duration) -> Result<String, String> {
    let mut starts = 1;
    let mut said = once(program, args, upto)?;
    if said.code < 0 {
        starts = 2;
        said = once(program, args, upto)?;
    }
    if said.code == 0 {
        return Ok(said.out);
    }
    let letters: Vec<char> = said.err.trim().chars().collect();
    let tail: String = letters[letters.len().saturating_sub(300)..].iter().collect();
    Err(format!("{what} failed after {starts} start(s), code {}, its errors end: {tail}", said.code))
}

pub fn version_of(program: &Path) -> Result<String, String> {
    let said = asked("the version", program, &["--version"], Duration::from_secs(30))?;
    let number = |word: &&str| {
        let parts: Vec<&str> = word.split('.').collect();
        parts.len() == 3 && parts.iter().all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    };
    said.split(|c: char| !c.is_ascii_digit() && c != '.').find(number).map(str::to_string).ok_or_else(|| format!("it says no version: {}", said.trim()))
}

pub fn generate_schema(codex: &Path, into: &Path) -> Result<(), String> {
    let into = into.to_str().ok_or("the folder has no name in UTF-8")?;
    asked("the schema", codex, &["app-server", "generate-json-schema", "--out", into], Duration::from_secs(60)).map(drop)
}

/// One line for a program: `agy 1.5.28 ok`, `agy 1.5.29 differs: …`, `agy not installed …`.
pub fn line(name: &str, pinned: Option<&str>, live: Option<&str>, differences: &[String]) -> String {
    let Some(live) = live else { return format!("{name} not installed (or it does not say its version)") };
    match differences.first() {
        None if pinned == Some(live) => format!("{name} {live} ok"),
        None => format!("{name} {live} differs: the record describes {}", pinned.unwrap_or("no version")),
        Some(why) => format!("{name} {live} differs: {}", why.chars().take(200).collect::<String>()),
    }
}

/// The tree whose records are looked at, and where the programs are looked for.
pub struct Drift {
    pub root: PathBuf,
    pub path: OsString,
    /// How long an agy is listened to after its last answer: it may say something that nobody waits for.
    pub listens: Duration,
}

impl Drift {
    pub fn here() -> Drift {
        Drift { root: repo(), path: std::env::var_os("PATH").unwrap_or_default(), listens: Duration::from_secs(2) }
    }

    fn record(&self, name: &str) -> PathBuf {
        self.root.join("src/host/adapters").join(name).join("capabilities.json")
    }

    /// The version the record says it describes; none when it cannot be read.
    pub fn pinned(&self, name: &str) -> Option<String> {
        let record: Value = serde_json::from_slice(&std::fs::read(self.record(name)).ok()?).ok()?;
        record["version"]["cli"].as_str().map(str::to_string)
    }

    fn program(&self, name: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        let runs = |path: &PathBuf| std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0);
        std::env::split_paths(&self.path).map(|folder| folder.join(name)).find(runs)
    }

    /// The version of the installed program; none when it is not there or says none.
    pub fn live(&self, name: &str) -> Option<String> {
        version_of(&self.program(name)?).ok()
    }

    /// What the installed program does otherwise than its record says. A comparison that breaks off is a difference too.
    pub fn differences(&self, name: &str) -> Vec<String> {
        let Some(program) = self.program(name) else { return vec!["it is not installed".into()] };
        let compared = catch_unwind(AssertUnwindSafe(|| if name == "codex" { self.of_codex(&program) } else { self.of_agy(&program) }));
        let compared = compared.unwrap_or_else(|cause| Err(cause.downcast_ref::<String>().cloned().or(cause.downcast_ref::<&str>().map(|text| text.to_string())).unwrap_or_default()));
        compared.unwrap_or_else(|why| vec![format!("the comparison broke off: {why}")])
    }

    /// The schema it generates is the recorded one, the decisions of the record cover it, and the recorded turn is still valid.
    fn of_codex(&self, codex: &Path) -> Result<Vec<String>, String> {
        let place = Folder::new();
        let schema = place.join("schema");
        let version = version_of(codex)?;
        generate_schema(codex, &schema)?;
        let offered = Offered::of(&schema);
        let mut found = problems(&json_of(&self.record("codex")), &version, &offered);
        if offered.hashes != Offered::of(&self.root.join(SCHEMA)).hashes {
            found.push("the schema it generates is not the recorded one".into());
        }
        let turn = json_of(&self.root.join("tests/fixtures/codex_app_server/turn_with_approval.json"));
        for step in turn.as_array().into_iter().flatten().filter(|step| step["dir"] == "server") {
            found.extend(message_errors(&schema, &step["msg"]));
        }
        Ok(found)
    }

    /// What it answers without a sign-in is what the record says was seen.
    fn of_agy(&self, agy: &Path) -> Result<Vec<String>, String> {
        let record = json_of(&self.record("agy"));
        let seen = &record["observed_without_credentials"];
        let mut found = Vec::new();
        let mut same = |what: &str, now: Value, then: &Value| {
            if now != *then {
                found.push(format!("{what} is {now} and was {then}"));
            }
        };
        same("the version", json!(version_of(agy)?), &record["version"]["cli"]);
        let place = Folder::new();
        let home = place.folder("home");
        let mut acp = Acp::start(agy, &home)?;
        let client = json!({"protocolVersion": 1, "clientCapabilities": record["client_capabilities_offered"], "clientInfo": {"name": "lico", "version": "0"}});
        let (init, then) = (acp.call("initialize", client)?["result"].take(), &seen["initialize"]);
        let can = &init["agentCapabilities"];
        same("protocolVersion", init["protocolVersion"].clone(), &then["protocolVersion"]);
        same("loadSession", can["loadSession"].clone(), &then["loadSession"]);
        same("promptCapabilities", can["promptCapabilities"].clone(), &then["promptCapabilities"]);
        same("agentInfo", init["agentInfo"].clone(), &then["agentInfo"]);
        same("sessionCapabilities", names(&can["sessionCapabilities"]), &then["sessionCapabilities"]);
        same("authMethods", sorted(&init["authMethods"], "id"), &then["authMethods"]);
        same("session/list in an empty home", acp.call("session/list", json!({}))?["result"].take(), &seen["session/list"]["empty_home_answers"]);

        let made = acp.call("session/new", json!({"cwd": home, "mcpServers": []}))?["result"].take();
        let then = &seen["session/new"];
        same("the answer of session/new", names(&made), &then["result_keys"]);
        same("its models", names(&made["models"]), &then["models_keys"]);
        same("one of its models", names(&made["models"]["availableModels"][0]), &then["model_entry_keys"]);
        same("a current model", json!(made["models"]["currentModelId"].as_str().is_some_and(|id| !id.is_empty())), &json!(true));
        same("the mode", made["modes"]["currentModeId"].clone(), &then["modes"]["currentModeId"]);
        same("the modes", sorted(&made["modes"]["availableModes"], "id"), &then["modes"]["ids"]);

        let unknown = json!({"sessionId": "00000000-0000-0000-0000-000000000000", "cwd": home, "mcpServers": []});
        let calls = [
            ("session/load of an unknown session", "session/load", unknown.clone()),
            ("session/resume of an unknown session", "session/resume", unknown),
            ("session/prompt to an unknown session", "session/prompt", json!({"sessionId": "nope", "prompt": [{"type": "text", "text": "x"}]})),
            ("an unknown method", "nonsense/method", json!({})),
        ];
        for (what, method, params) in calls {
            same(what, acp.call(method, params)?["error"]["code"].take(), &seen["errors"][what]);
        }
        same("what follows session/new", acp.updates(self.listens), &then["notifications_after"]);
        Ok(found)
    }

    /// One line for each program, also kept in `private/drift/last.json`. Nothing it finds is an error.
    pub fn check(&self, names: &[&str]) -> Vec<String> {
        let mut rows = json!({});
        let mut lines = Vec::new();
        for name in names {
            let (pinned, live) = (self.pinned(name), self.live(name));
            let differences = if live.is_some() { self.differences(name) } else { Vec::new() };
            let text = line(name, pinned.as_deref(), live.as_deref(), &differences);
            rows[*name] = json!({"pinned": pinned, "live": live, "differences": differences, "line": text});
            lines.push(text);
        }
        let folder = self.root.join("private/drift");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("last.json"), format!("{rows:#}\n")).unwrap();
        lines
    }

    /// Takes the version `live` into every file that names the old one, and for Codex the schema and its hashes from the installed program. The files that changed: none when it is that version
    /// already or the record cannot be read. The record is written last: when anything breaks off before, it still names the old version, and the next `accept` does all of it again.
    pub fn accept(&self, name: &str, live: &str) -> Result<Vec<String>, String> {
        let Some(old) = self.pinned(name).filter(|old| old != live) else { return Ok(Vec::new()) };
        let schema = if name == "codex" { Some(Generated::by(&self.program(name).ok_or("codex is not installed")?)?) } else { None };
        let (mut changed, record) = (Vec::new(), self.record(name));
        let mut files: Vec<PathBuf> = NAMED_IN.iter().flat_map(|part| files_below(&self.root.join(part))).collect();
        files.sort_by_key(|file| *file == record);
        for file in files {
            if let (true, Some(schema)) = (file == record, &schema) {
                schema.follow(&record, &self.root.join(SCHEMA), &today())?;
                changed.extend([SCHEMA.to_string(), file.strip_prefix(&self.root).unwrap().to_str().unwrap().to_string()]);
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let new = ['"', '`'].iter().fold(text.clone(), |text, quote| text.replace(&format!("{quote}{old}{quote}"), &format!("{quote}{live}{quote}")));
            if new != text {
                std::fs::write(&file, new).map_err(|cause| format!("{}: {cause}", file.display()))?;
                changed.push(file.strip_prefix(&self.root).unwrap().to_str().unwrap().to_string());
            }
        }
        changed.sort();
        Ok(changed)
    }

    /// The command: its end and the lines it says.
    pub fn run(&self, args: &[&str]) -> (i32, Vec<String>) {
        match args {
            ["check"] => (0, self.check(&PROGRAMS)),
            ["accept", name] if PROGRAMS.contains(name) => {
                let Some(live) = self.live(name) else { return (2, vec![format!("{name} is not installed here; nothing to accept")]) };
                match self.accept(name, &live) {
                    Err(why) => (1, vec![format!("{name}: {why}")]),
                    Ok(changed) => {
                        let already = if changed.is_empty() { " (it already was)" } else { "" };
                        let said = format!("{name}: the pin is {live} in {} files{already}", changed.len());
                        (0, std::iter::once(said).chain(changed.iter().map(|file| format!("  {file}"))).chain(self.check(&[name])).collect())
                    }
                }
            }
            _ => (2, USAGE.lines().map(str::to_string).collect()),
        }
    }
}

/// The schema an installed Codex generated, with its version.
pub struct Generated {
    place: Folder,
    version: String,
    offered: Offered,
}

impl Generated {
    pub fn by(codex: &Path) -> Result<Generated, String> {
        let (version, place) = (version_of(codex)?, Folder::new());
        generate_schema(codex, &place.join("schema"))?;
        let offered = Offered::read(&place.join("schema"))?;
        Ok(Generated { place, version, offered })
    }

    /// Moves a record to this Codex: the version, the day, the hashes and the counts, and the copy of the schema. The decisions are a person's and stay as they are; `problems` says afterwards what
    /// they no longer cover. The record is changed in place, so that a person sees in it what moved and nothing else.
    pub fn follow(&self, record: &Path, copy: &Path, day: &str) -> Result<(), String> {
        let (generated, offered) = (self.place.join("schema"), &self.offered);
        let mut text = std::fs::read_to_string(record).map_err(|cause| format!("{}: {cause}", record.display()))?;
        let before: Value = serde_json::from_str(&text).map_err(|cause| cause.to_string())?;
        put(&mut text, "version", "cli", &json!(self.version).to_string())?;
        put(&mut text, "version", "checked", &json!(day).to_string())?;
        if let (Some(old), Some(with)) = (before["version"]["cli"].as_str(), before["version"]["fixtures_recorded_with"].as_str()) {
            put(&mut text, "version", "fixtures_recorded_with", &json!(renamed(with, old, &self.version)).to_string())?;
        }
        for name in SCHEMA_FILES {
            put(&mut text, "protocol_schema", name, &offered.hashes[name].to_string())?;
        }
        put(&mut text, "protocol_schema", "client_requests", &offered.client_requests.len().to_string())?;
        put(&mut text, "protocol_schema", "server_notifications", &offered.notifications.len().to_string())?;
        let listed: Vec<String> = offered.server_requests.iter().map(|method| json!(method).to_string()).collect();
        put(&mut text, "protocol_schema", "server_requests", &format!("[\n   {}\n  ]", listed.join(",\n   ")))?;
        std::fs::create_dir_all(copy).map_err(|cause| cause.to_string())?;
        for name in SCHEMA_FILES {
            std::fs::read(generated.join(name)).and_then(|text| std::fs::write(copy.join(name), text)).map_err(|cause| format!("{name}: {cause}"))?;
        }
        std::fs::write(record, text).map_err(|cause| format!("{}: {cause}", record.display()))
    }
}

/// Puts `value` in the place of the value of `key` in the part `part` of a JSON text; every other letter stays.
fn put(text: &mut String, part: &str, key: &str, value: &str) -> Result<(), String> {
    let missing = || format!("the record has no {part}.{key}");
    let after = |from: usize, name: &str| text[from..].find(&format!("\"{name}\":")).map(|at| from + at + name.len() + 3);
    let begin = after(after(0, part).ok_or_else(missing)?, key).ok_or_else(missing)?;
    let begin = begin + (text[begin..].len() - text[begin..].trim_start().len());
    let mut values = serde_json::Deserializer::from_str(&text[begin..]).into_iter::<Value>();
    values.next().and_then(Result::ok).ok_or_else(missing)?;
    let end = begin + values.byte_offset();
    text.replace_range(begin..end, value);
    Ok(())
}

/// `text` with the version `new` where `old` stands as a whole number: `1.2.3` is not in `11.2.3` or `1.2.30`.
fn renamed(text: &str, old: &str, new: &str) -> String {
    let (mut made, mut from) = (String::new(), 0);
    for (at, _) in text.match_indices(old) {
        let (before, after) = (text[..at].chars().next_back(), &text[at + old.len()..]);
        let mut next = after.chars();
        let goes_on = match next.next() {
            Some('.') => next.next().is_some_and(|c| c.is_ascii_digit()),
            other => other.is_some_and(|c| c.is_ascii_digit()),
        };
        if !goes_on && !before.is_some_and(|c| c.is_ascii_digit() || c == '.') {
            made += &text[from..at];
            made += new;
            from = at + old.len();
        }
    }
    made + &text[from..]
}

fn files_below(folder: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => all.extend(files_below(&entry.path())),
            Ok(kind) if kind.is_file() => all.push(entry.path()),
            _ => {}
        }
    }
    all
}

fn today() -> String {
    String::from_utf8(Command::new("date").arg("+%F").output().expect("date").stdout).unwrap().trim().to_string()
}

fn names(of: &Value) -> Value {
    let mut all: Vec<&String> = of.as_object().into_iter().flat_map(|fields| fields.keys()).collect();
    all.sort();
    json!(all)
}

fn sorted(all: &Value, field: &str) -> Value {
    let mut found: Vec<&str> = all.as_array().into_iter().flatten().filter_map(|one| one[field].as_str()).collect();
    found.sort_unstable();
    json!(found)
}

/// `agy acp`, spoken to without a host.
struct Acp {
    child: Proc,
    said: Receiver<Value>,
    asked: u64,
    updates: Vec<String>,
}

/// The end of its input is the end of an agy; what is still there after five seconds, or was started by it, is killed.
impl Drop for Acp {
    fn drop(&mut self) {
        drop(self.child.0.stdin.take());
        self.child.ends_within(Duration::from_secs(5));
        signal(-self.child.pid(), libc::SIGKILL);
    }
}

impl Acp {
    fn start(agy: &Path, home: &Path) -> Result<Acp, String> {
        let mut command = bare(agy, home);
        command.process_group(0).args(["acp", "--disable-telemetry"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = Proc(command.spawn().map_err(|cause| cause.to_string())?);
        let (out, (tell, said)) = (child.0.stdout.take().unwrap(), channel());
        std::thread::spawn(move || {
            for message in BufReader::new(out).lines().map_while(Result::ok).filter_map(|line| serde_json::from_str(&line).ok()) {
                if tell.send(message).is_err() {
                    return;
                }
            }
        });
        Ok(Acp { child, said, asked: 0, updates: Vec::new() })
    }

    fn next(&mut self, end: Instant) -> Option<Value> {
        let message = self.said.recv_timeout(end.saturating_duration_since(Instant::now())).ok()?;
        self.updates.extend(message["params"]["update"]["sessionUpdate"].as_str().map(str::to_string));
        Some(message)
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.asked += 1;
        let message = json!({"jsonrpc": "2.0", "id": self.asked, "method": method, "params": params});
        writeln!(self.child.0.stdin.as_mut().unwrap(), "{message}").map_err(|cause| format!("{method}: {cause}"))?;
        let end = Instant::now() + Duration::from_secs(20);
        while let Some(message) = self.next(end) {
            if message["id"] == self.asked && message.get("method").is_none() {
                return Ok(message);
            }
        }
        Err(format!("no answer to {method}"))
    }

    /// The kinds of updates that came, and that come while it `listens` on.
    fn updates(&mut self, listens: Duration) -> Value {
        let end = Instant::now() + listens;
        while self.next(end).is_some() {}
        let mut kinds = self.updates.clone();
        kinds.sort();
        kinds.dedup();
        json!(kinds)
    }
}
