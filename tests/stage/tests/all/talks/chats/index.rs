//! The list of chats is kept and not read anew each time: it is exact all the same, it bounds how many it holds and says so, and it is there at once.

use lico_stage::accounts::account;
use lico_stage::{seeds, Conn, Folder, Host};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::talks::common::{card, chats, chats_host, home_of, ids, path, place, text};

const AT: u64 = 1_760_000_000;
/// The chats of one home that a host of these tests keeps (`--chats-scan-max`); its own bound is 100,000.
pub const SMALL: u64 = 2500;

/// A host with an account of each program, and the homes of the two.
pub struct Indexed {
    pub conn: Conn,
    pub run: Host,
    pub claude: PathBuf,
    pub codex: PathBuf,
}

pub fn indexed(folder: &Folder, bound: Option<u64>) -> Indexed {
    let run = chats_host(folder, bound.into_iter().flat_map(|bound| ["--chats-scan-max".into(), bound.to_string().into()]).collect());
    let mut conn = run.conn();
    let (claude, codex) = (account(&mut conn, "claude", "IndexClaude"), account(&mut conn, "codex", "IndexCodex"));
    Indexed { conn, run, claude: home_of(folder, &claude, "claude"), codex: home_of(folder, &codex, "codex") }
}

fn all(conn: &mut Conn, offset: u64) -> Value {
    chats(conn, json!({"all": true, "offset": offset, "limit": 100}))
}

/// So many chats of one question, each a second newer than the one before it, in forty projects.
fn many(home: &Path, cwd: &Path, count: u64) {
    for n in 0..count {
        seeds::record(&seeds::claude_place(home, &format!("p{:02}", n % 40), &numbered(n)), &[seeds::claude_said(path(cwd), "user", &format!("question {n}"))], AT + n);
    }
}

fn numbered(n: u64) -> String {
    format!("cl-{n:05}")
}

/// Every chat of the list, read page by page.
fn every(conn: &mut Conn, total: u64) -> HashSet<String> {
    (0..total).step_by(100).flat_map(|offset| ids(&all(conn, offset)).into_iter().map(str::to_string).collect::<Vec<_>>()).collect()
}

#[test]
fn files_that_are_no_chats_are_not_counted_and_hide_none() {
    const NEW: &str = "019a1111-2222-7000-8000-0000000000b2";
    const OLD: &str = "019a1111-2222-7000-8000-0000000000a1";
    let folder = Folder::new();
    let (alpha, beta) = (place(&folder, "proj-alpha"), place(&folder, "proj-beta"));
    let Indexed { mut conn, claude, codex, run: _run } = indexed(&folder, Some(SMALL));
    let nowhere = folder.join("state/workspaces/sanon1");
    seeds::private_folder(&nowhere);
    seeds::claude(&claude, "proj-alpha", "cl-a1", path(&alpha), "alpha question", "answer", AT + 10);
    seeds::claude(&claude, "proj-beta", "cl-b1", path(&beta), "beta question", "answer", AT + 20);
    seeds::claude(&claude, "workspaces", "cl-h1", path(&nowhere.canonicalize().unwrap()), "home question", "answer", AT + 30);
    let day = seeds::codex(&codex, OLD, path(&alpha), "alpha codex question", "answer", AT + 40);
    seeds::codex(&codex, NEW, path(&beta), "beta codex question", "answer", AT + 50);
    seeds::record(&seeds::claude_place(&claude, "proj-alpha", "cl-nowhere"), &[json!({"type": "user", "message": {"role": "user", "content": "in no folder"}})], AT + 60);
    for beside in [claude.join("projects/proj-alpha"), day.parent().unwrap().to_path_buf()] {
        (0..SMALL + 500).for_each(|n| std::fs::write(beside.join(format!("noise-{n:05}.txt")), "").unwrap());
    }
    let list = all(&mut conn, 0);
    assert_eq!((ids(&list), json!([list["total"], list["truncated"]])), (vec![NEW, OLD, "cl-h1", "cl-b1", "cl-a1"], json!([5, false])));
    assert_eq!(ids(&chats(&mut conn, json!({"cwd": alpha}))), [OLD, "cl-a1"]);
    assert_eq!(ids(&chats(&mut conn, json!({"cwd": beta}))), [NEW, "cl-b1"]);
    assert_eq!(ids(&chats(&mut conn, json!({"global": true}))), ["cl-h1"]);
}

#[test]
fn a_new_chat_a_longer_one_and_a_removed_one_show_at_once_and_one_that_did_not_change_is_not_read_again() {
    let folder = Folder::new();
    let project = place(&folder, "proj-alpha");
    let Indexed { mut conn, claude, run: _run, .. } = indexed(&folder, Some(SMALL));
    let put = |id: &str, asked: &str, second: u64| seeds::claude(&claude, "proj-alpha", id, path(&project), asked, "answer", AT + second);
    let kept = put("cl-1", "first question", 10);
    put("cl-2", "second question", 20);
    let doomed = put("cl-3", "third question", 30);
    assert_eq!(ids(&all(&mut conn, 0)), ["cl-3", "cl-2", "cl-1"]);
    put("cl-4", "fourth question", 40);
    assert_eq!(ids(&all(&mut conn, 0)), ["cl-4", "cl-3", "cl-2", "cl-1"]);
    put("cl-2", "a much longer second question than before", 50);
    let list = all(&mut conn, 0);
    assert_eq!(ids(&list), ["cl-2", "cl-4", "cl-3", "cl-1"]);
    assert!(text(&list["items"][0]["title"]).starts_with("a much longer second"), "{list}");
    std::fs::remove_file(doomed).unwrap();
    assert_eq!(ids(&all(&mut conn, 0)), ["cl-2", "cl-4", "cl-1"]);
    // nobody can read it now: its card is what was read before
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0)).unwrap();
    put("cl-5", "fifth question", 60);
    let list = all(&mut conn, 0);
    assert_eq!(ids(&list), ["cl-5", "cl-2", "cl-4", "cl-1"]);
    assert!(text(&card(&list, "cl-1")["title"]).starts_with("first question"), "{list}");
}

#[test]
fn of_more_chats_than_the_bound_the_newest_are_listed_and_it_is_said_also_when_one_more_comes() {
    let folder = Folder::new();
    let project = place(&folder, "proj-scale");
    let Indexed { mut conn, claude, run: _run, .. } = indexed(&folder, Some(SMALL));
    many(&claude, &project, SMALL + 100);
    let list = all(&mut conn, 0);
    assert_eq!(json!([list["total"], list["truncated"], ids(&list)[0]]), json!([SMALL, true, numbered(SMALL + 99)]));
    let listed = every(&mut conn, SMALL);
    assert!(listed.len() as u64 == SMALL && !listed.contains(&numbered(99)) && listed.contains(&numbered(100)), "the oldest hundred are left out");
    seeds::claude(&claude, "p00", "cl-newest", path(&project), "the newest question", "answer", AT + SMALL + 1000);
    let list = all(&mut conn, 0);
    assert_eq!(json!([list["total"], list["truncated"], ids(&list)[0]]), json!([SMALL, true, "cl-newest"]));
    let last = all(&mut conn, SMALL - 100);
    assert!(!ids(&last).contains(&numbered(100).as_str()) && ids(&last).contains(&numbered(101).as_str()), "the oldest one went out for it: {:?}", ids(&last));
}

#[test]
fn a_host_as_it_is_started_lists_them_all() {
    let folder = Folder::new();
    let project = place(&folder, "proj-whole");
    let Indexed { mut conn, claude, run: _run, .. } = indexed(&folder, None);
    many(&claude, &project, SMALL + 100);
    let list = all(&mut conn, 0);
    assert_eq!(json!([list["total"], list["truncated"]]), json!([SMALL + 100, false]));
    let listed = every(&mut conn, SMALL + 100);
    assert!(listed.len() as u64 == SMALL + 100 && listed.contains(&numbered(0)));
}

#[test]
fn a_page_of_many_chats_that_was_asked_before_is_there_at_once() {
    let folder = Folder::new();
    let project = place(&folder, "proj-fast");
    let Indexed { mut conn, claude, run: _run, .. } = indexed(&folder, Some(SMALL));
    many(&claude, &project, 1500);
    all(&mut conn, 0); // reads them all
    let took = (0..5).map(|_| {
        let begins = Instant::now();
        assert_eq!(all(&mut conn, 0)["total"], 1500);
        begins.elapsed()
    });
    let least = took.min().unwrap();
    assert!(least < Duration::from_millis(250), "{least:?}"); // (wide: the machine may be busy)
}
