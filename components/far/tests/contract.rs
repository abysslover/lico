//! Contract tests of `lico-far`: the program itself, one run for one question, in a home of its own; and the public names of the search for model servers.

#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use lico_far::llm;
use lico_util::sha256::Sha256;
use serde_json::{json, Value};

const NOBODY: &str = "s00000000000000ff";

/// The home of a user on another computer.
struct Home(PathBuf);

impl Home {
    fn new() -> Home {
        let dir = std::env::temp_dir().join(format!("lico_far_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        Home(dir.canonicalize().unwrap())
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_lico-far"));
        cmd.args(args).env_clear().env("HOME", &self.0).env("TMPDIR", self.0.join("tmp")).stdin(Stdio::piped()).stdout(Stdio::piped());
        cmd
    }

    /// Asks one question with `fed` on standard input: what was said, and the exit code.
    fn fed(&self, args: &[&str], fed: &[u8]) -> (String, i32) {
        let mut child = self.command(args).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(fed);
        let done = child.wait_with_output().unwrap();
        (String::from_utf8(done.stdout).unwrap(), done.status.code().unwrap())
    }

    fn ask(&self, args: &[&str]) -> String {
        let (said, code) = self.fed(args, b"");
        assert_eq!(code, 0, "{args:?}: {said}");
        said
    }

    fn json(&self, args: &[&str], fed: &[u8]) -> Value {
        let (said, _) = self.fed(args, fed);
        serde_json::from_str(said.trim_end().strip_prefix("LICO_JSON=").unwrap_or_else(|| panic!("{args:?}: {said}"))).unwrap()
    }

    fn state(&self) -> PathBuf {
        self.0.join(".local/state/lico")
    }

    fn write(&self, path: &Path, bytes: &[u8], mode: u32) {
        let folder = path.parent().unwrap();
        if !folder.is_dir() {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        std::fs::write(path, bytes).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn record(&self, name: &str) -> PathBuf {
        self.state().join("kept/local").join(format!("{name}.jsonl"))
    }

    fn hold(&self, what: &str, name: &str, top: &str) -> Held {
        let mut child = self.command(&["record", what, "local", name, top, "60"]).spawn().unwrap();
        let (to, from) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Held { child, to: Some(to), from }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A record that is held, as the other side of the connection sees it.
struct Held {
    child: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
}

impl Held {
    fn line(&mut self) -> String {
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        line.trim_end().to_string()
    }

    fn ask(&mut self, request: &[u8]) -> String {
        self.to.as_mut().unwrap().write_all(request).unwrap();
        self.line()
    }

    /// The other side goes away.
    fn leave(&mut self) {
        self.to = None;
        self.child.wait().unwrap();
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.leave();
    }
}

fn kept(said: &str) -> (Vec<Value>, String) {
    let lines: Vec<&str> = said.lines().map(|l| l.strip_prefix("LICO_KEPT ").unwrap()).collect();
    let (last, hits) = lines.split_last().unwrap();
    (hits.iter().map(|l| serde_json::from_str(l).unwrap()).collect(), last.to_string())
}

#[test]
fn a_question_it_does_not_know_is_an_exit_code_of_its_own_and_nothing_is_said() {
    let home = Home::new();
    assert!(home.ask(&["hello"]).starts_with("LICO_FAR "));
    for asked in [&[][..], &["nothing"], &["hello", "again"], &["read", "/x", "many"], &["find", "local", "1", "2"], &["record", "steal", "local", "a", "1"], &["put", "[]", "-1"]] {
        assert_eq!(home.fed(asked, b""), (String::new(), 2), "{asked:?}");
    }
}

#[test]
fn a_folder_is_listed_with_what_its_links_lead_to_and_the_folder_of_the_accounts_is_shown_to_nobody() {
    let home = Home::new();
    let work = home.0.join("work");
    home.write(&work.join("a.txt"), b"12345", 0o600);
    home.write(&work.join(".hidden"), b"", 0o600);
    std::fs::create_dir(work.join("sub")).unwrap();
    symlink(work.join("sub"), work.join("to_sub")).unwrap();
    symlink("nowhere", work.join("to_nothing")).unwrap();
    home.write(&home.state().join("accounts/a/secret"), b"x", 0o600);
    symlink(home.state(), home.0.join("sly")).unwrap();
    let names = |hidden: &str| {
        let answer = home.json(&["list", "~/work", hidden], b"");
        assert_eq!((answer["cwd"].as_str(), answer["parent"].as_str()), (work.to_str(), home.0.to_str()));
        let mut all: Vec<(String, String, u64)> = answer["items"].as_array().unwrap().iter().map(|i| (i[0].as_str().unwrap().into(), i[1].as_str().unwrap().into(), i[2].as_u64().unwrap())).collect();
        all.sort();
        all
    };
    let entry = |name: &str, kind: &str, size: u64| (name.to_string(), kind.to_string(), size);
    let plain = [entry("a.txt", "file", 5), entry("sub", "dir", 0), entry("to_nothing", "link", 0), entry("to_sub", "dir", 0)];
    assert_eq!(names("0"), plain);
    assert_eq!(names("1")[1..], plain);
    for (folder, code) in [("~/none", "folder_missing"), ("~/work/a.txt", "folder_not_directory"), ("~/.local/state/lico", "folder_protected"), ("~/sly/accounts", "folder_protected")] {
        for question in [&["list", folder, "0"][..], &["check", folder]] {
            assert_eq!(home.ask(question), format!("LICO_ERR={code}\n"), "{question:?}");
        }
    }
    assert_eq!(home.ask(&["check", "~/work/to_sub"]), format!("LICO_OK={}\n", work.join("sub").display()));
}

#[test]
fn the_beginning_of_a_file_is_read_and_no_pipe_no_folder_and_no_login_is() {
    let home = Home::new();
    let work = home.0.join("work");
    home.write(&work.join("a"), b"\x00\xff12345", 0o600);
    symlink(work.join("a"), work.join("b")).unwrap();
    home.write(&home.state().join("accounts/a/secret"), b"x", 0o600);
    symlink(home.state().join("accounts/a/secret"), work.join("sly")).unwrap();
    assert!(Command::new("mkfifo").arg(work.join("pipe")).status().unwrap().success());
    let read = |name: &str, most: &str| home.json(&["read", work.join(name).to_str().unwrap(), most], b"");
    assert_eq!(read("a", "3"), json!({"path": work.join("a"), "cwd": work, "size": 7, "hex": "00ff3132"}), "one byte more than asked says that there is more");
    assert_eq!(read("b", "100")["hex"], "00ff3132333435");
    let began = Instant::now();
    for (name, code) in [("none", "file_missing"), ("pipe", "file_not_regular"), ("sly", "folder_protected"), ("../work", "file_not_regular")] {
        assert_eq!(home.ask(&["read", work.join(name).to_str().unwrap(), "10"]), format!("LICO_ERR={code}\n"), "{name}");
    }
    assert!(began.elapsed() < Duration::from_secs(5), "a pipe without a writer is not waited for");
}

#[test]
fn files_that_are_sent_are_there_whole_or_not_at_all() {
    let home = Home::new();
    let tmp = home.0.join("tmp");
    let old = tmp.join("lico-files-old");
    std::fs::create_dir(&old).unwrap();
    std::fs::File::open(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(8 * 86_400)).unwrap();
    let (said, _) = home.fed(&["put", r#"[["a b.txt",3],["c",0],["d",2]]"#, "7"], b"onetw");
    let paths: Vec<String> = serde_json::from_str(said.trim_end().strip_prefix("LICO_OK=").unwrap()).unwrap();
    assert_eq!(paths.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect::<Vec<_>>(), ["one", "", "tw"]);
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(Path::new(&paths[0])), mode(Path::new(&paths[0]).parent().unwrap()), old.exists()), (0o600, 0o700, false));
    let there = || std::fs::read_dir(&tmp).unwrap().count();
    for (names, sent) in [(r#"[["a",3],["b",9]]"#, "onetw"), (r#"[["../a",3]]"#, "one"), (r#"[["",3]]"#, "one"), (r#"[["a",1],["a",1]]"#, "ab"), ("no list", "")] {
        assert_eq!(home.fed(&["put", names, "7"], sent.as_bytes()).0, "LICO_ERR=remote_failed\n", "{names}");
        assert_eq!(there(), 1, "{names}: its folder is gone again");
    }
}

#[test]
fn a_held_record_takes_lines_a_note_and_a_cut_and_is_free_when_the_other_side_leaves() {
    let home = Home::new();
    let mut held = home.hold("hold", "one", "10");
    assert_eq!(held.line(), "LICO_REC ok 1 0");
    assert_eq!(held.ask(b"a 5\nabcd\n"), "LICO_REC ok");
    assert_eq!(std::fs::read(home.record("one")).unwrap(), b"abcd\n", "it is on the disk when the answer comes");
    assert_eq!(held.ask(b"a 6\nabcdef"), "LICO_REC err record_full");
    assert_eq!(held.ask(b"n 2\n{}"), "LICO_REC ok");
    let mut sum = Sha256::new();
    sum.update(b"abcd\n");
    assert_eq!(held.ask(b"h\n"), format!("LICO_REC ok {}", sum.finish_hex()));
    assert_eq!(held.ask(b"w\nc 2\n"), "LICO_REC ok", "a word that asks nothing gets no answer");
    assert_eq!((std::fs::read(home.record("one")).unwrap(), std::fs::read(home.record("one").with_extension("about")).unwrap()), (b"ab".to_vec(), b"{}".to_vec()));
    assert_eq!(home.ask(&["record", "held", "local", "one", "0"]), "LICO_REC err record_held\n");
    assert_eq!(home.ask(&["record", "remove", "local", "one", "0"]), "LICO_REC err record_held\n");
    assert_eq!(home.hold("hold", "one", "10").line(), "LICO_REC err record_held");
    let mut look = home.hold("look", "one", "10");
    assert_eq!(look.line(), "LICO_REC ok 0 2", "a look needs no lock");
    let mut bytes = [0; 2];
    look.from.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes, b"ab");
    held.leave();
    assert_eq!(home.ask(&["record", "held", "local", "one", "5"]), "LICO_REC ok\n");
    assert_eq!(home.ask(&["record", "remove", "local", "one", "5"]), "LICO_REC ok\n");
    assert_eq!(std::fs::read_dir(home.record("one").parent().unwrap()).unwrap().count(), 0, "the note went with it");
    assert_eq!(home.ask(&["record", "held", "local", "one", "0"]), "LICO_REC err record_not_found\n");
    assert_eq!((home.hold("open", "one", "10").line(), home.record("one").exists()), ("LICO_REC err record_not_found".to_string(), false));
}

#[test]
fn a_line_that_does_not_fit_is_taken_back_whole_and_the_record_goes_on() {
    let home = Home::new();
    let mut limited = Command::new("sh");
    limited.args(["-c", "ulimit -f 16; exec \"$0\" \"$@\"", env!("CARGO_BIN_EXE_lico-far"), "record", "hold", "local", "one", "100000", "60"]); // a file of 16 KiB at the most, in a shell that counts so
    let mut child = limited.env_clear().env("HOME", &home.0).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (to, from) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
    let mut held = Held { child, to: Some(to), from };
    assert_eq!(held.line(), "LICO_REC ok 1 0");
    assert_eq!(held.ask(b"a 5\nabcd\n"), "LICO_REC ok");
    let long = [b"a 40000\n".to_vec(), vec![b'x'; 40_000]].concat();
    assert_eq!(held.ask(&long), "LICO_REC err remote_failed");
    assert_eq!(std::fs::read(home.record("one")).unwrap(), b"abcd\n", "no half line stays");
    assert_eq!(held.ask(b"a 3\nef\n"), "LICO_REC ok");
    assert_eq!(std::fs::read(home.record("one")).unwrap(), b"abcd\nef\n");
}

#[test]
fn a_record_that_is_not_this_users_alone_is_refused_and_a_silent_holder_is_let_go() {
    let home = Home::new();
    home.write(&home.record("open"), b"x\n", 0o644);
    home.write(&home.record("fine"), b"x\n", 0o600);
    symlink(home.record("fine"), home.record("link")).unwrap();
    for name in ["open", "link"] {
        for what in ["hold", "open", "look"] {
            assert_eq!(home.hold(what, name, "100").line(), "LICO_REC err record_refused", "{what} {name}");
        }
    }
    let mut child = home.command(&["record", "hold", "local", "fine", "100", "1"]).spawn().unwrap();
    let (_open, began) = (child.stdin.take(), Instant::now());
    assert!(child.wait().unwrap().success() && (900..20_000).contains(&began.elapsed().as_millis()), "{:?}", began.elapsed());
}

#[test]
fn the_kept_records_of_a_folder_are_named_the_newest_first_and_only_the_ones_of_this_user() {
    let home = Home::new();
    let work = home.0.join("work");
    std::fs::create_dir(&work).unwrap();
    let ask = |folder: &str, top: &str, only: &str| kept(&home.ask(&["kept", "local", folder, top, "2048", "5", only]));
    assert_eq!(ask("-", "9", "-"), (vec![], "end 0".to_string()), "nothing was ever kept");
    for (n, name) in ["s1", "s2", "s3"].iter().enumerate() {
        home.write(&home.record(name), b"{\"t\":\"user\",\"text\":\" hello there \"}\n", 0o600);
        std::fs::File::open(home.record(name)).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + n as u64)).unwrap();
    }
    home.write(&home.record("s1").with_extension("about"), json!({"cwd": "~/work", "title": "The plan"}).to_string().as_bytes(), 0o600);
    home.write(&home.record("s9"), b"", 0o644);
    let (all, end) = ask("-", "2", "-");
    assert_eq!((all, end.as_str()), (vec![json!({"name": "s3", "bytes": 36, "at": 1002, "about": null, "first": "hello"}), json!({"name": "s2", "bytes": 36, "at": 1001, "about": null, "first": "hello"})], "end 1"));
    let (of_work, end) = ask(work.to_str().unwrap(), "9", "-");
    assert_eq!((of_work.len(), of_work[0]["name"].as_str(), of_work[0]["first"].as_str(), end.as_str()), (1, Some("s1"), Some(""), "end 0"), "a title needs no first words");
    assert_eq!((ask("-", "9", "s2").0.len(), ask("-", "9", NOBODY).0.len(), ask("-", "9", "s9").0.len()), (1, 0, 0));
    std::fs::set_permissions(home.record("s1").parent().unwrap(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(ask("-", "9", "-").1, "err record_refused");
}

const BOUNDS: [&str; 9] = ["2048", "200", "100", "2", "5", "1000000", "100000", "1000", "10"];

#[test]
fn a_word_is_found_in_every_kind_of_conversation_of_the_accounts_that_are_named() {
    let home = Home::new();
    let accounts = home.state().join("accounts");
    home.write(&home.record("s1"), b"{\"t\":\"user\",\"text\":\"a ripe Papaya\"}\n", 0o600);
    let claude = json!({"type": "user", "cwd": "/srv/w", "message": {"role": "user", "content": "one papaya"}});
    let codex = [json!({"type": "session_meta", "payload": {"id": "thread-1", "cwd": "/srv/x"}}), json!({"type": "response_item", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "papaya it is"}]}})];
    home.write(&accounts.join("acc-1/claude/projects/-srv-w/id-1.jsonl"), format!("{claude}\n").as_bytes(), 0o644);
    home.write(&accounts.join("acc-3/claude/projects/-srv-w/id-3.jsonl"), format!("{claude}\n").as_bytes(), 0o600);
    home.write(&accounts.join("acc-2/codex/sessions/2026/12/rollout-x.jsonl"), format!("{}\n{}\n", codex[0], codex[1]).as_bytes(), 0o600);
    let args: Vec<&str> = ["find", "local"].into_iter().chain(BOUNDS).collect();
    let ask = |after: Value| kept(&home.fed(&args, json!({"words": ["papaya"], "limit": 5, "after": after, "accounts": [["acc-1", "claude"], ["acc-2", "codex"]]}).to_string().as_bytes()).0);
    let (found, end) = ask(Value::Null);
    let mut keys: Vec<&str> = found.iter().map(|f| f["key"].as_str().unwrap()).collect();
    let last = *keys.last().unwrap();
    assert_eq!(end, format!("end 3 3 - {last} 0 0"));
    assert_eq!(ask(json!(last)), (vec![], format!("end 0 0 - {last} 0 0")));
    assert_eq!(ask(json!("local:s9")).1, "err record_not_found");
    keys.sort();
    assert_eq!(keys, ["claude:id-1@acc-1", "codex:rollout-x@acc-2", "local:s1"], "the account that was not named is not read");
    let of_codex = found.iter().find(|f| f["prov"] == "codex").unwrap();
    assert_eq!((of_codex["session"].as_str(), of_codex["cwd"].as_str(), of_codex["said"][0]["text"].as_str().or(of_codex["said"][0][1].as_str())), (Some("thread-1"), Some("/srv/x"), Some("papaya it is")));
    assert_eq!(kept(&home.fed(&args, b"no question").0).1, "err bad_request");
    let mut few = args.clone();
    few[2 + 7] = "1"; // the names of the accounts that may be listed
    let end = kept(&home.fed(&few, json!({"words": ["papaya"], "limit": 5, "accounts": [["acc-1", "claude"]]}).to_string().as_bytes()).0).1;
    assert_eq!(end, "end 1 1 - local:s1 0 1", "it says that not every name was looked at");
}

#[test]
fn a_name_that_leads_out_of_its_folder_is_no_question_and_nothing_is_made() {
    let home = Home::new();
    let bounds: Vec<&str> = ["find", "../local"].into_iter().chain(BOUNDS).collect();
    for asked in [
        &["record", "hold", "local", "../x", "10", "1"][..], &["record", "hold", "../local", "x", "10", "1"], &["record", "remove", "local", "a/b", "0"], &["record", "hold", "local", "-x", "10", "1"], &["record", "hold", "local", "", "10", "1"],
        &["kept", "..", "-", "5", "10", "10", "-"], &["kept", "local", "-", "5", "10", "10", "../x"], &["turns", "..", "claude", "id-1"], &["turns", "acc-1", "claude", "../id-1"], &bounds,
    ] {
        assert_eq!(home.fed(asked, b"{}"), (String::new(), 2), "{asked:?}");
    }
    assert!(!home.0.join(".local").exists());
    let secret = home.state().join("else/claude/projects/p/id-1.jsonl");
    home.write(&secret, format!("{}\n", json!({"type": "user", "cwd": home.0, "message": {"content": "x"}})).as_bytes(), 0o600);
    assert_eq!(home.json(&["chats", home.0.to_str().unwrap()], br#"[["../else","claude"]]"#)["items"], json!([]));
}

#[test]
fn a_search_with_steps_for_a_clock_ends_at_the_same_line_whatever_the_load_is() {
    let home = Home::new();
    let line = "{\"t\":\"user\",\"text\":\"filling\"}\n";
    home.write(&home.record("s1"), line.repeat(200).as_bytes(), 0o600);
    let mut bounds = BOUNDS;
    bounds[4] = "3";
    let mut child = home.command(&["find", "local"]).args(bounds).env("LICO_FAR_STEPS", "1").spawn().unwrap();
    child.stdin.take().unwrap().write_all(br#"{"words":["papaya"],"limit":5}"#).unwrap();
    let said = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    assert_eq!(kept(&said), (vec![], format!("end 0 0 time local:s1+{} 1 0", 127 * line.len())));
}

#[test]
fn the_conversations_of_a_folder_are_listed_and_the_end_of_one_is_read_as_it_is() {
    let home = Home::new();
    let work = home.0.join("work");
    std::fs::create_dir(&work).unwrap();
    let accounts = home.state().join("accounts");
    let line = |cwd: &Path, text: &str| format!("{}\n", json!({"type": "user", "cwd": cwd, "message": {"content": text}}));
    let here = line(&work, "first words");
    home.write(&accounts.join("acc-1/claude/projects/p/id-1.jsonl"), here.as_bytes(), 0o600);
    home.write(&accounts.join("acc-1/claude/projects/p/id-2.jsonl"), line(Path::new("/srv/else"), "x").as_bytes(), 0o600);
    symlink(accounts.join("acc-1/claude/projects/p/id-1.jsonl"), accounts.join("acc-1/claude/projects/p/id-3.jsonl")).unwrap();
    home.write(&accounts.join("acc-2/codex/sessions/2026/rollout-a-id-4.jsonl"), format!("{}\n", json!({"type": "session_meta", "payload": {"id": "id-4", "cwd": work}})).as_bytes(), 0o600);
    let answer = home.json(&["chats", work.to_str().unwrap()], br#"[["acc-1","claude"],["acc-2","codex"]]"#);
    let items: Vec<(&str, &str, &str, &str)> = answer["items"].as_array().unwrap().iter().map(|i| (i["p"].as_str().unwrap(), i["s"].as_str().unwrap(), i["a"].as_str().unwrap(), i["t"].as_str().unwrap())).collect();
    assert_eq!((answer["cwd"].as_str(), items), (work.to_str(), vec![("claude", "id-1", "acc-1", "first words"), ("codex", "id-4", "acc-2", "")]));
    assert_eq!(home.json(&["chats", work.to_str().unwrap()], b"[]")["items"], json!([]));
    assert_eq!(home.fed(&["chats", "~/none"], b"[]").0, "LICO_ERR=folder_missing\n");
    assert_eq!((home.ask(&["turns", "acc-1", "claude", "id-1"]), home.ask(&["turns", "acc-1", "claude", "id-3"])), (here, String::new()), "no link is followed");
    assert!(home.ask(&["turns", "acc-2", "codex", "id-4"]).contains("session_meta"));
    let long = format!("{}the end", "x".repeat(300 * 1024));
    home.write(&accounts.join("acc-1/claude/projects/p/id-5.jsonl"), long.as_bytes(), 0o600);
    let end = home.ask(&["turns", "acc-1", "claude", "id-5"]);
    assert_eq!((end.len(), &end[end.len() - 7..]), (256 * 1024, "the end"));
}

#[test]
fn the_search_for_model_servers_is_the_same_there_and_here_but_for_where_it_says_it_was() {
    let home = Home::new();
    let root = home.0.join("no_table");
    let mut there = home.json(&["llm", root.to_str().unwrap(), "0", "2"], b"");
    let mut here = llm::run(&root, false, llm::BUDGET);
    assert_eq!((there["reason"].as_str(), there["supported"].as_bool()), (Some("proc_unreadable"), Some(false)));
    assert_eq!((there["source"].as_str(), here["source"].as_str()), (Some("remote_script"), Some("proc")));
    let again = llm::run_as(&root, false, llm::BUDGET, llm::THERE);
    assert_eq!(again["source"], there["source"]);
    for answer in [&mut there, &mut here] {
        ["source", "elapsed_ms"].iter().for_each(|name| drop(answer.as_object_mut().unwrap().remove(*name)));
    }
    assert_eq!(there, here);
    assert_eq!(llm::run_as(&root, false, llm::BUDGET, llm::HERE)["source"], "proc");
    assert_eq!(llm::MAX_PROBED, 64);
}
