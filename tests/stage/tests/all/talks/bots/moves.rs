//! A pin moves a session of Codex or agy into the folder and an unpin brings it back, always with the same conversation. A turn that runs is not cut for it, a session in a worktree stays, and a
//! program that does not start again loses nothing.

use lico_stage::accounts::account;
use lico_stage::flows::host_of_three;
use lico_stage::{lines, new_session, received, wait_for, wait_until, Conn, Folder, Host};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::talks::common::{path, place, said, tells, text, valid};

struct Pinned {
    run: Host,
    conn: Conn,
    /// The folder of the pin.
    alpha: PathBuf,
    folder: Folder,
}

#[track_caller]
fn world() -> Pinned {
    let folder = Folder::new();
    let run = host_of_three(&folder, "yes");
    Pinned { conn: run.conn(), alpha: place(&folder, "alpha"), run, folder }
}

/// What the stand-in of `kind` was sent since each of its starts, and the folder it was started in where it says so.
fn starts(folder: &Folder, kind: &str) -> Vec<(Value, Vec<Value>)> {
    let file = std::fs::read_to_string(received(folder, kind)).unwrap_or_default();
    let mut all: Vec<(Value, Vec<Value>)> = Vec::new();
    for line in file.split_inclusive('\n').filter(|line| line.ends_with('\n')) {
        if line.starts_with("ARGV ") {
            all.push((Value::Null, Vec::new()));
        } else if let (Some(at), Some(last)) = (line.strip_prefix("CWD "), all.last_mut()) {
            last.0 = at.trim_end().into();
        } else if let Ok(message) = serde_json::from_str::<Value>(line) {
            if message.get("argv").is_some() {
                all.push((message["cwd"].clone(), Vec::new()));
            } else if let Some(last) = all.last_mut() {
                last.1.push(message);
            }
        }
    }
    all
}

/// The parameters of the calls of one start whose name is one of `names`.
fn of<'a>(start: &'a (Value, Vec<Value>), names: &[&str]) -> Vec<&'a Value> {
    start.1.iter().filter(|m| names.iter().any(|name| m["method"] == *name)).map(|m| &m["params"]).collect()
}

const LOADS: [&str; 2] = ["session/load", "session/resume"];

impl Pinned {
    /// A session outside every folder that has answered `hello`.
    #[track_caller]
    fn session(&mut self, kind: &str) -> String {
        let (session, _) = new_session(&mut self.conn, kind, json!({}));
        self.say(&session, "hello");
        session
    }

    #[track_caller]
    fn say(&mut self, session: &str, words: &str) {
        tells(&mut self.conn, session, words);
        wait_until(|| said(&self.run.log, session, &format!("echo: {words}")));
    }

    fn pin_of(&self, session: &str) -> Value {
        json!({"op": "bot.pin", "session": session, "dir": self.alpha})
    }

    #[track_caller]
    fn pin(&mut self, session: &str) -> Value {
        let request = self.pin_of(session);
        valid(&mut self.conn, request)
    }

    /// The word a pin is refused with; nothing is written down for it.
    #[track_caller]
    fn refused(&mut self, session: &str) -> String {
        let request = self.pin_of(session);
        let word = self.conn.refused(request);
        assert_eq!(self.conn.ok(json!({"op": "bot.list"}))["bots"], json!([]), "{word}");
        word
    }

    #[track_caller]
    fn unpin(&mut self, pin: &Value) -> Value {
        valid(&mut self.conn, json!({"op": "bot.unpin", "bot": pin["address"]}))
    }

    #[track_caller]
    fn resume(&mut self, session: &str) {
        let generation = self.conn.session(session)["generation"].clone();
        self.conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
    }

    #[track_caller]
    fn idle(&mut self, session: &str) -> Value {
        wait_for(|| Some(self.conn.session(session)).filter(|now| now["state"] == "running" && now["activity"] == "idle"))
    }

    #[track_caller]
    fn lost(&mut self, session: &str) -> Value {
        wait_for(|| Some(self.conn.session(session)).filter(|now| now["state"] == "disconnected"))
    }

    /// The starts of a program once there are `count` of them and the last was sent one of `calls`: the host answers before the program has written it down.
    #[track_caller]
    fn starts(&self, kind: &str, count: usize, calls: &[&str]) -> Vec<(Value, Vec<Value>)> {
        let all = wait_for(|| Some(starts(&self.folder, kind)).filter(|all| all.len() >= count && !of(&all[count - 1], calls).is_empty()));
        assert_eq!(all.len(), count);
        all
    }

    /// The file `what` that steers the stand-in of `kind`.
    fn beside(&self, kind: &str, what: &str) -> PathBuf {
        PathBuf::from(format!("{}.{what}", received(&self.folder, kind).display()))
    }

    #[track_caller]
    fn line(&self, session: &str, line: &str) {
        let record = lines(&self.run.log, session);
        assert!(record.iter().any(|one| one == line), "{line}: {record:?}");
    }

    /// The session was moved into the folder.
    #[track_caller]
    fn moved(&mut self, session: &str, generation: &Value, pin: &Value) {
        let alpha = path(&self.alpha).to_string();
        assert_eq!((&pin["moved"], &pin["origin"], &pin["dir"]), (&json!(true), &json!(""), &json!(alpha)), "{pin}");
        let now = self.idle(session);
        assert!(now["cwd"] == *alpha && now["generation"].as_i64() > generation.as_i64(), "{now}");
        self.line(session, &format!("[moved to {alpha}]"));
    }

    /// It was moved back to the place of the Bots.
    #[track_caller]
    fn back(&mut self, session: &str) {
        let now = self.idle(session);
        assert!(now["cwd"].as_str().is_none_or(str::is_empty) && now["scratch"] == true, "{now}");
        self.line(session, "[moved to the Bots place]");
    }
}

#[test]
fn a_session_of_codex_goes_into_the_folder_with_its_thread_and_back() {
    let mut w = world();
    let session = w.session("codex");
    let generation = w.conn.session(&session)["generation"].clone();
    assert_eq!(starts(&w.folder, "codex").len(), 1);
    let pin = w.pin(&session);
    w.moved(&session, &generation, &pin);
    let second = w.starts("codex", 2, &["thread/resume"]).remove(1);
    let resumed = of(&second, &["thread/resume"]);
    assert_eq!(resumed.iter().map(|p| text(&p["threadId"])).collect::<Vec<_>>(), ["th-1"], "the same thread, once");
    assert!(of(&second, &["thread/start"]).is_empty(), "and no new one");
    tells(&mut w.conn, &session, "env");
    let at = format!("CWD {}", w.alpha.display());
    wait_until(|| lines(&w.run.log, &session).contains(&at)); // the program runs there
    let gone = w.unpin(&pin);
    assert_eq!((&gone["moved"], &gone["dir"]), (&json!(true), &json!("")), "{gone}");
    w.back(&session);
    let third = w.starts("codex", 3, &["thread/resume"]).remove(2);
    assert_eq!(of(&third, &["thread/resume"])[0]["threadId"], "th-1");
}

#[test]
fn a_session_of_agy_goes_into_the_folder_with_its_conversation_and_back() {
    let mut w = world();
    let session = w.session("agy");
    let generation = w.conn.session(&session)["generation"].clone();
    let first = starts(&w.folder, "agy");
    assert_eq!((first.len(), of(&first[0], &["session/new"]).len()), (1, 1));
    let pin = w.pin(&session);
    w.moved(&session, &generation, &pin);
    let second = w.starts("agy", 2, &LOADS).remove(1);
    assert_eq!(second.0, path(&w.alpha), "the program runs in the folder");
    assert_eq!((of(&second, &LOADS).len(), of(&second, &["session/new"]).len()), (1, 0), "the conversation is loaded and no new one is made");
    w.say(&session, "again");
    let gone = w.unpin(&pin);
    assert_eq!(gone["moved"], true, "{gone}");
    w.back(&session);
    wait_until(|| starts(&w.folder, "agy").len() == 3);
}

/// A repository with one file.
#[track_caller]
fn repository(at: &Path) {
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(at).args(["-c", "user.name=t", "-c", "user.email=t@e"]).args(args).env_clear().env("PATH", "/usr/bin:/bin");
        let done = lico_stage::proc::run(&mut command, lico_stage::COMMAND);
        assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
    };
    git(&["init", "-b", "main"]);
    std::fs::write(at.join("README.txt"), "tracked\n").unwrap();
    git(&["add", "README.txt"]);
    git(&["commit", "-m", "init"]);
}

#[test]
fn a_turn_that_runs_is_not_cut_for_a_move_and_a_session_in_a_worktree_stays_in_it() {
    let mut w = world();
    let session = w.session("codex");
    tells(&mut w.conn, &session, "stall");
    wait_until(|| said(&w.run.log, &session, "stalling"));
    assert_eq!(w.refused(&session), "busy");
    assert_eq!(starts(&w.folder, "codex").len(), 1, "nothing was ended");
    std::fs::write(w.beside("codex", "end"), "").unwrap();
    w.idle(&session);

    let repo = place(&w.folder, "repo");
    repository(&repo);
    let of = account(&mut w.conn, "codex", "Work");
    let (branch, _) = new_session(&mut w.conn, "codex", json!({"account": of, "cwd": repo, "worktree_branch": "feat/x"}));
    let count = starts(&w.folder, "codex").len();
    assert_eq!(w.refused(&branch), "option_unavailable");
    assert_eq!(starts(&w.folder, "codex").len(), count);
}

/// Codex answers its start, so a pin knows whether the thread is there again; agy is started and not waited for, as at any start.
#[test]
fn a_program_that_does_not_start_again_after_a_move_leaves_its_session_to_be_taken_up_later_with_the_same_conversation() {
    let mut w = world();
    let session = w.session("codex");
    let generation = w.conn.session(&session)["generation"].as_i64();
    std::fs::write(w.beside("codex", "die"), "").unwrap(); // it ends as soon as it is started
    assert_eq!(w.refused(&session), "busy");
    let now = w.lost(&session);
    assert!(now["cwd"].as_str().is_none_or(str::is_empty) && now["bot"].as_str().is_none_or(str::is_empty), "the folder it had: {now}");
    std::fs::remove_file(w.beside("codex", "die")).unwrap();
    w.resume(&session);
    w.idle(&session);
    let last = starts(&w.folder, "codex").pop().unwrap();
    assert_eq!(of(&last, &["thread/resume"])[0]["threadId"], "th-1");
    assert!(w.conn.session(&session)["generation"].as_i64() > generation);

    // the program is there and does not take the thread
    std::fs::write(w.beside("codex", "refuse_resume"), "").unwrap();
    let before = starts(&w.folder, "codex").len();
    assert_eq!(w.refused(&session), "busy");
    wait_until(|| starts(&w.folder, "codex").len() > before);
    w.lost(&session);
    assert_eq!(w.conn.ok(json!({"op": "bot.list"}))["bots"], json!([]));
    std::fs::remove_file(w.beside("codex", "refuse_resume")).unwrap();
    w.resume(&session);
    w.idle(&session);

    let session = w.session("agy");
    std::fs::write(w.beside("agy", "die"), "").unwrap();
    let pin = w.pin(&session);
    assert_eq!(pin["moved"], true, "{pin}");
    let now = w.lost(&session);
    assert!(now["cwd"] == path(&w.alpha) && now["bot"].as_str().is_some_and(|bot| !bot.is_empty()), "{now}");
    std::fs::remove_file(w.beside("agy", "die")).unwrap();
    w.resume(&session);
    w.idle(&session);
    let last = starts(&w.folder, "agy").pop().unwrap();
    assert!(of(&last, &["session/new"]).is_empty(), "the conversation is loaded again: {last:?}");
}
