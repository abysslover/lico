//! The record kept on another computer, as the host holds it: a stand-in for `ssh` runs the far end here, in a home of its own, so nothing leaves this machine.

use super::*;
use lico_os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

struct Far {
    dir: PathBuf,
    shared: Arc<Shared>,
}

impl Far {
    /// `first`: what the other computer does before it runs what it is asked.
    fn new(first: &str) -> Far {
        let dir = std::env::temp_dir().join(format!("lico_kept_there_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let ssh = dir.join("ssh.sh");
        let script = format!("#!/bin/sh\nfor last; do :; done\nexport HOME={}\nunset XDG_STATE_HOME\necho $$ >> {}\n{first}\nexec sh -c \"$last\"\n", dir.join("home").display(), dir.join("pids").display());
        lico_testkit::stand_in(&ssh, &script);
        let mut cfg = crate::test_shared::config(&dir.join("state"));
        cfg.ssh_bin = ssh;
        std::fs::create_dir_all(cfg.registry_dir.join(KIND)).unwrap();
        Far { dir, shared: Arc::new(crate::test_shared::shared_with(cfg)) }
    }

    /// The record on the other computer.
    fn there(&self, id: &str) -> PathBuf {
        self.dir.join("home/.local/state/lico/kept/local").join(format!("{id}.jsonl"))
    }

    /// The record an earlier Lico kept on this computer.
    fn here(&self, id: &str) -> PathBuf {
        self.shared.cfg.registry_dir.join(KIND).join(format!("{id}.jsonl"))
    }

    fn open(&self, id: &str) -> Result<Opened, &'static str> {
        open(&self.shared, "far", id, false, b"{}")
    }

    /// The first process of the last connection: the far end is in its process group.
    fn last_pid(&self) -> i32 {
        std::fs::read_to_string(self.dir.join("pids")).unwrap().lines().last().unwrap().parse().unwrap()
    }
}

impl Drop for Far {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn read(path: PathBuf) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

fn append(path: PathBuf, bytes: &[u8]) {
    use std::io::Write;
    std::fs::OpenOptions::new().append(true).open(path).unwrap().write_all(bytes).unwrap();
}

fn failed(found: Result<Opened, &'static str>) -> &'static str {
    found.map(|_| ()).unwrap_err()
}

/// Waits until `gone` holds, at most 10 seconds.
fn wait(what: &str, gone: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !gone() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_earlier_record_of_this_computer_is_moved_there_compared_and_only_then_removed_here() {
    let far = Far::new("");
    let old = b"{\"t\":\"user\",\"text\":\"one\",\"v\":1}\n{\"t\":\"assistant\",\"text\":\"two\",\"v\":1}\n".repeat(9000); // more than one piece
    assert!(old.len() > 2 * PIECE);
    std::fs::write(far.here("moved"), &old).unwrap();
    let Opened { mut kept, fresh, notes, left_here } = far.open("moved").unwrap();
    assert!(!fresh && !left_here && notes == ["[the record of this conversation was moved to far, where its work is done]"], "{notes:?}");
    assert!(read(far.there("moved")) == old && !far.here("moved").exists());
    let (bytes, created) = kept.load().unwrap();
    assert!(bytes == old && !created, "the conversation goes on with what was moved");
    assert_eq!(std::fs::metadata(far.there("moved")).unwrap().permissions().mode() & 0o777, 0o600);
    drop(kept);

    // a new conversation makes its record there and nothing here
    let Opened { kept, fresh, notes, left_here } = far.open("new").unwrap();
    assert!(fresh && !left_here && notes.is_empty() && far.there("new").exists() && !far.here("new").exists());
    drop(kept);

    // a move that was stopped: a part is there (it is finished), or all of it is there and more (only the removal here was left)
    for (id, there) in [("part", &old[..PIECE + 7]), ("whole", &old[..])] {
        std::fs::write(far.there(id), there).unwrap();
        std::fs::set_permissions(far.there(id), std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::write(far.here(id), &old).unwrap();
        let Opened { kept, fresh, notes, left_here } = far.open(id).unwrap();
        assert!(!fresh && !left_here && read(far.there(id)) == old && !far.here(id).exists(), "{id}");
        assert_eq!(notes.len(), usize::from(id == "part"), "{id}: {notes:?}");
        drop(kept);
    }

    // two records that are not one another's beginning: both stay as they are, and the person is told
    let another = b"{\"t\":\"user\",\"text\":\"another\",\"v\":1}\n";
    std::fs::write(far.here("part"), another).unwrap();
    let Opened { kept, notes, left_here, .. } = far.open("part").unwrap();
    assert_eq!(notes, ["[an earlier record of this conversation on this computer is not the one kept on far, and was left as it is]"]);
    assert!(left_here, "what this computer keeps of the conversation stays, its lines too");
    assert!(read(far.there("part")) == old && read(far.here("part")) == another);
    drop(kept);

    // something that is not a record file here is left alone
    std::fs::create_dir(far.here("folder")).unwrap();
    let Opened { kept, fresh, notes, left_here } = far.open("folder").unwrap();
    assert!(fresh && left_here && far.here("folder").is_dir() && notes.len() == 1 && notes[0].contains("cannot be read"), "{notes:?}");
    drop(kept);
}

#[test]
fn a_copy_that_the_other_computer_cannot_write_whole_changes_nothing_here_and_leaves_nothing_there() {
    let far = Far::new("case \"$last\" in *record*) ulimit -f 16 ;; esac"); // a record of 8 KiB at the most
    let old = vec![b'x'; 20_000];
    std::fs::write(far.here("big"), &old).unwrap();
    assert_eq!(failed(far.open("big")), "remote_failed");
    assert!(read(far.here("big")) == old, "the record here is as it was");
    wait("the record that the start made there is not left behind", || !far.there("big").exists());
    // a record that was there before is cut back to what it held, and stays
    let part = &old[..1000];
    std::fs::write(far.there("big"), part).unwrap();
    std::fs::set_permissions(far.there("big"), std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(failed(far.open("big")), "remote_failed");
    assert!(read(far.here("big")) == old && read(far.there("big")) == part);
}

#[test]
fn a_connection_that_ended_is_made_again_and_the_record_is_as_the_conversation_left_it_or_nothing_more_is_written() {
    let far = Far::new("");
    let Opened { mut kept, .. } = far.open("s1").unwrap();
    kept.add(b"one\n").unwrap();
    // the far end dies (a computer that restarted): the next line is written over a new connection, once
    let first = far.last_pid();
    unsafe { kill(-first, 9) }; // the connection is a process group of its own
    kept.add(b"two\n").unwrap();
    assert!(read(far.there("s1")) == b"one\ntwo\n" && far.last_pid() != first);

    // a line whose answer never came is there: it is cut off again before the next one, so it is not written twice
    kept.held = None;
    kept.doubt = Some(b"lost?\n".to_vec());
    append(far.there("s1"), b"lost?\n");
    kept.add(b"three\n").unwrap();
    assert_eq!(read(far.there("s1")), b"one\ntwo\nthree\n");
    // and when it is not there, nothing is cut
    kept.held = None;
    kept.doubt = Some(b"lost?\n".to_vec());
    kept.add(b"four\n").unwrap();
    assert_eq!(read(far.there("s1")), b"one\ntwo\nthree\nfour\n");
    assert!(kept.doubt.is_none());

    // another Lico wrote it while the connection was away: nothing more is written, and its lines are not touched
    kept.held = None;
    append(far.there("s1"), b"theirs\n");
    assert_eq!(kept.add(b"five\n").unwrap_err(), Error::Changed);
    assert_eq!(kept.cut(4).unwrap_err(), Error::Changed);
    assert_eq!(read(far.there("s1")), b"one\ntwo\nthree\nfour\ntheirs\n");

    // the record was removed there meanwhile: the empty one this look made is not left behind
    std::fs::remove_file(far.there("s1")).unwrap();
    assert_eq!(kept.add(b"five\n").unwrap_err(), Error::Changed);
    wait("no new record in its place", || !far.there("s1").exists());
}

#[test]
fn a_record_another_holds_is_said_in_plain_words_and_every_refusal_has_a_word_of_the_protocol() {
    let far = Far::new("");
    let first = far.open("s1").unwrap();
    assert_eq!(failed(far.open("s1")), "record_held");
    drop(first);
    assert!(far.open("s1").is_ok());
    let line = |code| refusal("far", code);
    assert_eq!(line("record_held"), (Some("[the conversation record on far cannot be opened: another Lico has this conversation open, or the connection to it was just lost (try again in a minute)]".into()), "record_held"));
    assert_eq!(line("remote_unsupported"), (Some("[far cannot run the small program that keeps the conversation there (Linux on Intel, AMD or ARM)]".into()), "remote_unsupported"));
    assert_eq!(line("record_refused").1, "record_unreadable");
    assert_eq!(line("record_full"), (Some("[the conversation record on far cannot be opened: it is full]".into()), "too_large"));
    assert_eq!(line("remote_full").1, "remote_full");
    assert_eq!(line("folder_missing"), (Some("[the conversation record on far cannot be opened: the home folder there is missing (is its disk mounted?)]".into()), "folder_missing"));
    assert_eq!(line("remote_failed").1, "remote_failed");
    assert_eq!(line("ssh_unreachable"), (None, "ssh_unreachable"));
    for (code, error) in [("record_full", Error::Full), ("record_held", Error::Held), ("record_refused", Error::NotOwnerOnly), ("remote_full", Error::NoRoom), ("ssh_unreachable", Error::Away), ("remote_failed", Error::Away)] {
        assert_eq!(error_of(code), error);
    }
}

fn target() -> Target {
    Target { context_tokens: 8192, ssh_host: Some("far".into()), ..Target::simple("127.0.0.1:8000".parse().unwrap(), lico_driver::Api::OpenAi, "fake") }
}

#[test]
fn the_note_names_the_model_server_the_model_the_folder_and_the_title_and_one_too_long_goes_without_its_title() {
    let note: Value = serde_json::from_slice(&about(&target(), Some("  The plan of the week "), Some("/work/plan"))).unwrap();
    assert_eq!(note, json!({"v": 1, "endpoint": "127.0.0.1:8000", "api": "openai", "model": "fake", "context_tokens": 8192, "cwd": "/work/plan", "title": "The plan of the week"}));
    let bare: Value = serde_json::from_slice(&about(&Target { context_tokens: 0, vision: Some(false), enable_thinking: Some(true), ..target() }, Some("  "), None)).unwrap();
    assert_eq!(bare, json!({"v": 1, "endpoint": "127.0.0.1:8000", "api": "openai", "model": "fake", "vision": false, "enable_thinking": true}), "what was not chosen is not written");
    let long: Value = serde_json::from_slice(&about(&target(), Some(&"t".repeat(500)), None)).unwrap();
    assert_eq!(long["title"].as_str().map(str::len), Some(TITLE_MAX));
    let deep = format!("/{}", "d".repeat(NOTE_MAX - 150));
    let tight = about(&target(), Some(&"t".repeat(TITLE_MAX)), Some(&deep));
    let read: Value = serde_json::from_slice(&tight).unwrap();
    assert!(tight.len() <= NOTE_MAX && read.get("title").is_none() && read["cwd"] == deep.as_str(), "the folder is what places the conversation; the title is what gives way");
}

#[test]
fn a_record_given_by_its_name_is_held_with_its_note_and_one_that_is_not_there_is_not_made() {
    let far = Far::new("");
    assert_eq!(failed(open(&far.shared, "far", "s9", true, b"{}")), "record_not_found");
    assert!(!far.there("s9").exists() && !far.there("s9").parent().unwrap().exists(), "nothing was made for it");
    assert_eq!(refusal("far", "record_not_found"), (Some("[the conversation kept on far is no longer there: it was deleted from another Lico, or that computer keeps its files in another place now]".into()), "record_not_found"));
    drop(far.open("s9").unwrap());
    append(far.there("s9"), b"{\"v\":1,\"t\":\"user\",\"text\":\"hello\"}\n");
    // an earlier record of this computer under the same name is not this session's: it is not looked at
    std::fs::write(far.here("s9"), b"other\n").unwrap();
    let Opened { mut kept, fresh, notes, left_here } = open(&far.shared, "far", "s9", true, br#"{"model":"fake"}"#).unwrap();
    assert!(!fresh && !left_here && notes.is_empty());
    assert_eq!(kept.load().unwrap(), (b"{\"v\":1,\"t\":\"user\",\"text\":\"hello\"}\n".to_vec(), false));
    assert_eq!(read(far.there("s9").with_extension("about")), br#"{"model":"fake"}"#);
    assert_eq!(std::fs::metadata(far.there("s9").with_extension("about")).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(read(far.here("s9")), b"other\n");
}

struct NoKeys;

impl lico_local::Keys for NoKeys {
    fn get(&self, _addr: std::net::SocketAddr) -> Option<String> {
        None
    }
}

#[test]
fn a_creation_that_names_a_kept_conversation_is_completed_from_its_note_and_what_the_note_says_is_checked_like_a_request() {
    let far = Far::new("");
    let kind: &'static str = Box::leak(format!("local-note-{}", lico_util::random::random_hex(4)).into_boxed_str());
    lico_driver::register(Arc::new(super::super::Port::with_kind(Arc::new(NoKeys), kind)));
    let ask = |more: Value| -> Map<String, Value> {
        let mut request = json!({"op": "session.create", "kind": kind, "ssh_host": "far", "resume_id": "s7"}).as_object().unwrap().clone();
        request.extend(more.as_object().unwrap().clone());
        request
    };
    let done = |request: &Map<String, Value>| crate::ipc::completed_create(&far.shared, request).map(|whole| Value::Object(whole.into_owned()));
    let note = |text: &str| {
        std::fs::write(far.there("s7").with_extension("about"), text).unwrap();
        std::fs::set_permissions(far.there("s7").with_extension("about"), std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    // a request that is not this one is returned as it is, and nothing is asked of the other computer
    for plain in [json!({"op": "session.create", "kind": "claude", "ssh_host": "far", "resume_id": "s7"}), json!({"op": "session.create", "kind": kind, "resume_id": "s7"}), Value::Object(ask(json!({"endpoint": "127.0.0.1:9"})))] {
        assert_eq!(done(plain.as_object().unwrap()), Ok(plain.clone()));
    }
    assert!(!far.dir.join("pids").exists(), "nothing was asked");
    assert_eq!(done(&ask(json!({}))), Err("record_not_found"));
    assert_eq!(done(&ask(json!({"ssh_host": "-oProxyCommand=x"}))), Err("bad_request"));
    drop(far.open("s7").unwrap()); // its holder wrote the note `{}`: no model server is named
    assert_eq!(done(&ask(json!({}))), Err("record_format"));
    note(r#"{"v":1,"endpoint":"127.0.0.1:8000","api":"openai","model":"fake","context_tokens":8192,"cwd":"/work/plan","title":"The plan","vision":false}"#);
    assert_eq!(
        done(&ask(json!({}))),
        Ok(json!({"op": "session.create", "kind": kind, "ssh_host": "far", "resume_id": "s7", "endpoint": "127.0.0.1:8000", "api": "openai", "model": "fake", "context_tokens": 8192, "cwd": "/work/plan", "name": "The plan", "vision": false}))
    );
    let own = done(&ask(json!({"cwd": "/elsewhere", "name": "Mine"}))).unwrap();
    assert_eq!((own["cwd"].as_str(), own["name"].as_str(), own["model"].as_str()), (Some("/elsewhere"), Some("Mine"), Some("fake")), "what the request says itself is kept");
    // a note is trusted no more than a request: a model server that is not of that computer itself, an interface Lico does not know, a field of another shape
    for bad in [
        r#"{"endpoint":"10.0.0.5:8000","api":"openai","model":"fake"}"#,
        r#"{"endpoint":"127.0.0.1:8000","api":"other","model":"fake"}"#,
        r#"{"endpoint":"127.0.0.1:8000","api":"openai","model":""}"#,
        r#"{"endpoint":"127.0.0.1:8000","api":"openai","model":"fake","cwd":7}"#,
        r#"{"endpoint":"127.0.0.1:8000","api":"openai","model":"fake","context_tokens":1}"#,
        "not json",
    ] {
        note(bad);
        assert_eq!(done(&ask(json!({}))), Err("record_format"), "{bad}");
    }
    note(&format!(r#"{{"endpoint":"127.0.0.1:8000","api":"openai","model":"fake","title":"{}"}}"#, "\\u0007"));
    assert!(done(&ask(json!({}))).unwrap().get("name").is_none(), "a title that is no name is left out and the conversation is still opened");
    std::fs::set_permissions(far.there("s7").parent().unwrap(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(done(&ask(json!({}))), Err("record_unreadable"));
}
