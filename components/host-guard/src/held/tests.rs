use super::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const ID: &str = "11111111-2222-3333-4444-555555555555";
const OTHER: &str = "99999999-8888-7777-6666-555555555555";

struct Proc(PathBuf);

impl Proc {
    fn new() -> Proc {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("lico-held-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&dir).unwrap();
        Proc(dir)
    }

    /// A process: its parent, its name, its command line and the targets of its open files.
    fn add(&self, pid: u32, ppid: u32, comm: &str, command: &[&str], fds: &[&str]) {
        let dir = self.0.join(pid.to_string());
        fs::create_dir_all(dir.join("fd")).unwrap();
        fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
        fs::write(dir.join("stat"), format!("{pid} ({comm}) S {ppid} 1 1 0 -1 0")).unwrap();
        fs::write(dir.join("cmdline"), command.join("\0")).unwrap();
        for (n, target) in fds.iter().enumerate() {
            std::os::unix::fs::symlink(target, dir.join("fd").join(n.to_string())).unwrap();
        }
    }

    fn scan(&self, own: &[u32]) -> Held {
        scan(&self.0, own, Limits::DEFAULT)
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn key(program: &str, id: &str) -> (String, String) {
    (program.to_string(), id.to_string())
}

fn agy_db(id: &str, suffix: &str) -> String {
    format!("/h/.gemini/antigravity-cli/conversations/{id}{suffix}")
}

fn rollout(id: &str) -> String {
    format!("/h/.codex/sessions/2026/11/28/rollout-2026-11-28T10-00-00-{id}.jsonl")
}

#[test]
fn a_process_that_keeps_the_store_of_an_agy_conversation_open_holds_it() {
    let p = Proc::new();
    p.add(500, 1, "agy", &["agy"], &[&agy_db(ID, ".db")]);
    p.add(501, 1, "agy", &["agy"], &[&agy_db(OTHER, ".db-wal")]);
    p.add(502, 1, "agy", &["agy"], &[&agy_db(OTHER, ".db-shm"), &format!("{} (deleted)", agy_db(ID, ".db"))]);
    let held = p.scan(&[]);
    assert_eq!(held.get(&key("agy", ID)), Some(&Holder { pid: 500, name: "agy".into() }), "the lowest process number wins a conversation that two hold");
    assert_eq!(held.get(&key("agy", OTHER)).map(|h| h.pid), Some(501), "the log and the index of the store are the store too");
    assert_eq!(held.len(), 2);
}

#[test]
fn only_a_file_of_a_conversation_is_a_conversation() {
    let p = Proc::new();
    p.add(
        500,
        1,
        "x",
        &["x"],
        &[
            &format!("/h/other/{ID}.db"),                                 // not in a folder of conversations
            "/h/.gemini/antigravity-cli/conversations/notes.txt",        // not a store
            &agy_db(ID, ".db.bak"),                                      // not the store
            "/h/.codex/archived_sessions/rollout-2026-11-04T10-00-00-11111111-2222-3333-4444-555555555555.jsonl", // a finished one is not held
            "/h/.codex/sessions/2026/11/28/rollout-2026-11-28T10-00-00-not-an-id.jsonl",
            "/h/.codex/sessions/2026/11/28/rollout-2026-11-28T10-00-00-zzzzzzzz-zzzz-zzzz-zzzz-zzzzzzzzzzzz.jsonl", // the right length and the dashes, but not a UUID
            "/h/.codex/sessions/2026/11/28/history.jsonl",
            "/h/.claude/projects/-p/11111111-2222-3333-4444-555555555555.jsonl", // Claude keeps none open between writes
        ],
    );
    assert!(p.scan(&[]).is_empty(), "{:?}", p.scan(&[]));
}

#[test]
fn a_rollout_of_codex_names_its_thread_by_the_uuid_at_the_end() {
    let p = Proc::new();
    p.add(600, 1, "codex", &["codex"], &[&rollout(ID)]);
    p.add(601, 1, "codex", &["codex"], &[&format!("{} (deleted)", rollout(OTHER))]); // the file was removed under it: the process still has the conversation
    let held = p.scan(&[]);
    assert_eq!(held.get(&key("codex", ID)).map(|h| (h.pid, h.name.as_str())), Some((600, "codex")));
    assert_eq!(held.get(&key("codex", OTHER)).map(|h| h.pid), Some(601), "a link that says `(deleted)` is the conversation too");
}

#[test]
fn a_program_started_to_resume_a_conversation_holds_it_though_it_keeps_no_file_open() {
    let p = Proc::new();
    p.add(700, 1, "claude", &["claude", "--resume", ID], &[]);
    p.add(701, 1, "claude", &["claude", "--session-id", OTHER], &[]);
    p.add(702, 1, "node", &["node", "/x/claude", "--resume=11111111-0000-0000-0000-000000000002"], &[]);
    p.add(703, 1, "claude", &["claude", "-r", "11111111-0000-0000-0000-000000000003"], &[]);
    p.add(704, 1, "codex", &["/usr/bin/codex", "resume", "11111111-0000-0000-0000-000000000004"], &[]);
    p.add(705, 1, "agy", &["/h/bin/agy", "--resume", "11111111-0000-0000-0000-000000000005"], &[]);
    let held = p.scan(&[]);
    assert_eq!(held.get(&key("claude", ID)).map(|h| h.pid), Some(700));
    assert_eq!(held.get(&key("claude", OTHER)).map(|h| h.pid), Some(701));
    assert_eq!(held.get(&key("claude", "11111111-0000-0000-0000-000000000002")).map(|h| h.pid), Some(702));
    assert_eq!(held.get(&key("claude", "11111111-0000-0000-0000-000000000003")).map(|h| h.pid), Some(703));
    assert_eq!(held.get(&key("codex", "11111111-0000-0000-0000-000000000004")).map(|h| h.pid), Some(704), "the program's own name says whose conversation it is");
    assert_eq!(held.get(&key("agy", "11111111-0000-0000-0000-000000000005")).map(|h| h.pid), Some(705));
}

#[test]
fn a_word_that_only_looks_like_a_conversation_is_not_one() {
    let p = Proc::new();
    p.add(700, 1, "claude", &["claude", "--resume"], &[]); // nothing follows
    p.add(701, 1, "claude", &["claude", "--resume", "../../etc/passwd"], &[]);
    p.add(702, 1, "claude", &["claude", "--print", ID], &[]); // the id is not given to a flag that names a conversation
    p.add(703, 1, "claude", &["claude", "--resume=a/b"], &[]);
    assert!(p.scan(&[]).is_empty(), "{:?}", p.scan(&[]));
}

#[test]
fn the_host_and_everything_below_it_are_not_another_process() {
    let p = Proc::new();
    p.add(600, 1, "lico", &["lico"], &[&agy_db(ID, ".db")]); // the host itself: it reads the store for a window
    p.add(601, 600, "agy", &["agy"], &[&agy_db(OTHER, ".db")]); // a program of one of its sessions
    p.add(602, 601, "helper", &["helper"], &[&rollout(ID)]); // a helper of that program
    p.add(603, 600, "lico", &["lico", "archive", "--once"], &[&agy_db("33333333-3333-3333-3333-333333333333", ".db")]); // its archive pass
    p.add(700, 1, "agy", &["agy"], &[&agy_db(ID, ".db")]); // a program of the owner's terminal
    let held = p.scan(&[600]);
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(held.get(&key("agy", ID)).map(|h| h.pid), Some(700), "the one that is not below the host holds it, though the host reads it too");
}

#[test]
fn a_chain_of_parents_that_never_ends_is_not_followed_for_ever() {
    let p = Proc::new();
    p.add(800, 801, "a", &["a"], &[&agy_db(ID, ".db")]);
    p.add(801, 800, "b", &["b"], &[]); // each is the other's parent
    assert_eq!(p.scan(&[600]).len(), 1, "a loop is cut after a few parents and the process is looked at");
}

#[test]
fn the_scan_is_bounded_in_processes_and_in_links_and_a_missing_or_odd_proc_is_nothing() {
    let p = Proc::new();
    p.add(500, 1, "agy", &["agy"], &[&agy_db(ID, ".db")]);
    p.add(501, 1, "agy", &["agy"], &[&agy_db(OTHER, ".db")]);
    assert_eq!(scan(&p.0, &[], Limits { processes: 1, links: 8 }).keys().collect::<Vec<_>>(), vec![&key("agy", ID)], "the oldest process first, and no more than the limit");
    assert!(scan(&p.0, &[], Limits { processes: 0, links: 8 }).is_empty());
    assert!(scan(&p.0, &[], Limits { processes: 8, links: 0 }).is_empty(), "no link is looked at");
    fs::create_dir_all(p.0.join("self")).unwrap();
    fs::create_dir_all(p.0.join("sys")).unwrap();
    fs::create_dir_all(p.0.join("900")).unwrap(); // a process that went away between the list and the look: nothing in it
    assert_eq!(p.scan(&[]).len(), 2);
    assert!(scan(&p.0.join("absent"), &[], Limits::DEFAULT).is_empty());
}

#[test]
fn the_name_of_a_process_is_clean_and_short() {
    let p = Proc::new();
    p.add(500, 1, "a\u{202e}b c\u{7}", &["x", "--resume", ID], &[]);
    p.add(501, 1, "", &["x", "--resume", OTHER], &[]);
    p.add(502, 1, &"n".repeat(40), &["x", "--resume", "11111111-0000-0000-0000-000000000009"], &[]);
    let held = p.scan(&[]);
    assert_eq!(held[&key("claude", ID)].name, "abc");
    assert_eq!(held[&key("claude", OTHER)].name, "program");
    assert_eq!(held[&key("claude", "11111111-0000-0000-0000-000000000009")].name.len(), NAME_MAX);
}

#[test]
fn what_is_asked_for_is_looked_up_by_the_program_and_the_id_and_an_odd_id_finds_nothing() {
    let mut held = Held::new();
    held.insert(key("agy", ID), Holder { pid: 5, name: "agy".into() });
    assert_eq!(holder_in(&held, "agy", ID).map(|h| h.pid), Some(5));
    assert_eq!(holder_in(&held, "codex", ID), None, "another program's conversation of the same number is not this one");
    assert_eq!(holder_in(&held, "agy", OTHER), None);
    held.insert(key("agy", "../x"), Holder { pid: 6, name: "agy".into() });
    assert_eq!(holder_in(&held, "agy", "../x"), None, "an id that no program makes is never asked about");
    let mut entry = serde_json::json!({"session": "s1"});
    annotate(&mut entry, "agy", None);
    assert!(entry.get("held_by").is_none(), "a session with no conversation yet is held by no one");
    assert_eq!(refuse_if_held("agy", None), Ok(()));
}

#[test]
fn the_command_of_lico_that_opens_a_conversation_does_not_hold_it() {
    let p = Proc::new();
    p.add(10, 1, "lico", &["/usr/bin/lico", "session", "create", "--kind", "claude", "--resume", "cl-a1"], &[]);
    p.add(11, 1, "timeout", &["timeout", "9", "lico", "session", "create", "--resume", "cl-a1"], &[]);
    assert!(p.scan(&[]).is_empty());
    p.add(12, 1, "claude", &["claude", "--resume", "cl-a1"], &[]);
    assert_eq!(holder_in(&p.scan(&[]), "claude", "cl-a1").unwrap().pid, 12);
}
