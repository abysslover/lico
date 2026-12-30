//! The list of every record (M33-P52): each conversation once, with the best that is known of it, those of the archive behind all others. No folder of this machine is read.

use super::*;
use lico_records::testing::{put, Scratch};

const A: &str = "7c1d2e3f-0000-4000-8000-0000000000a1";
const B: &str = "7c1d2e3f-0000-4000-8000-0000000000b1";
const C: &str = "7c1d2e3f-0000-4000-8000-0000000000c1";

fn folder(program: &'static str, account: Option<&str>, at: &std::path::Path) -> Folder {
    Folder { program, account: account.map(str::to_string), at: at.into() }
}

fn aged(file: &std::path::Path, secs: u64) {
    std::fs::File::options().write(true).open(file).unwrap().set_modified(std::time::UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
}

#[test]
fn every_record_is_listed_once_the_newest_first_and_a_copy_only_when_its_record_is_gone() {
    let dir = Scratch::new("said-sources");
    let (own, account, kept) = (dir.0.join("own"), dir.0.join("account"), dir.0.join("kept"));
    let main = put(&own, &format!("projects/-w/{A}.jsonl"), b"{}\n");
    let sub = put(&own, &format!("projects/-w/{A}/subagents/agent-1.jsonl"), b"{}\n");
    let other = put(&account, &format!("projects/-w/{A}.jsonl"), b"{}\n");
    put(&kept, &format!("projects/-w/{A}.jsonl"), b"{}\n");
    let gone = put(&kept, &format!("projects/-w/{B}.jsonl"), b"{}\n");
    let thread = put(&dir.0.join("codex"), &format!("sessions/2026/12/01/rollout-2026-12-01T10-00-00-{C}.jsonl"), b"{}\n");
    [(&main, 40), (&sub, 30), (&other, 20), (&thread, 10), (&gone, 90)].into_iter().for_each(|(file, at)| aged(file, at));
    let mut walk = Walk::default();
    let mut copies = HashMap::new();
    walk.walk(&folder("claude", None, &kept), true, &mut copies);
    walk.copies = Some((Instant::now(), copies.into_values().collect()));
    let listed = Source {
        handle: format!("claude:{A}"), program: "claude".into(), id: A.into(), path: main.clone(), stamp: stamp_at("claude", &main).unwrap(), unnamed: false,
        about: About { title: "The harbour".into(), ..About::default() },
    };
    let all = walk.gather(vec![listed], &[folder("claude", None, &own), folder("claude", Some("acct1"), &account), folder("codex", None, &dir.0.join("codex"))]);
    let seen: Vec<(String, i64, bool, bool)> = all.iter().map(|s| (s.handle.clone(), s.stamp.1 / 1_000_000_000, s.about.sub, s.about.gone)).collect();
    let of = |handle: String, at, sub, gone| (handle, at, sub, gone);
    assert_eq!(seen, [
        of(format!("claude:{A}"), 40, false, false), of(format!("claude:{A}/agent-1"), 30, true, false), of(format!("claude:{A}@acct1"), 20, false, false), of(format!("codex:{C}"), 10, false, false),
        of(format!("claude:{B}"), 90, false, true),
    ]);
    assert_eq!((all[0].about.title.as_str(), all[0].unnamed, all[1].unnamed), ("The harbour", false, true), "the Chats list knows its title");
    assert_eq!(all[1].about.parent, format!("claude:{A}"));
    assert_eq!((all[1].path.as_path(), all[4].path.as_path()), (sub.as_path(), gone.as_path()));
    assert_eq!((all[2].beside(B), all[0].beside(B)), (format!("claude:{B}@acct1"), format!("claude:{B}")));
    std::fs::remove_file(&thread).unwrap();
    assert_eq!((all[3].now(), all[0].now()), (None, Some(all[0].stamp)));
}

#[test]
fn agy_names_its_conversations_in_a_list_of_its_own_and_the_copy_of_one_it_deleted_has_that_name_too() {
    let dir = Scratch::new("said-sources-agy");
    let (own, kept) = (dir.0.join("own"), dir.0.join("kept"));
    let store = put(&own, &format!("conversations/{A}.db"), b"x");
    put(&own, "conversation_summaries.db", b"not a list of this program");
    put(&kept, &format!("conversations/{A}.db"), b"x");
    put(&kept, &format!("conversations/{B}.db"), b"x");
    put(&own, &format!("conversations/{A}.db-wal"), b"yy");
    let named = |sub, title: &str, parent: Option<&str>| Summary { title: title.into(), folder: Some("/work/p".into()), parent: parent.map(str::to_string), sub };
    let file = own.join("conversation_summaries.db");
    let mut walk = Walk { copies: Some((Instant::now(), Vec::new())), ..Walk::default() };
    walk.names.insert(file.clone(), (None, HashMap::from([(A.to_string(), named(true, "Count", Some(C))), (B.to_string(), named(false, "Old", None))])));
    let all = walk.gather(Vec::new(), &[folder("agy", None, &own)]);
    assert_eq!(all.len(), 1);
    let about = &all[0].about;
    assert_eq!((all[0].path.as_path(), all[0].stamp.0, about.sub, about.title.as_str(), about.folder.as_str(), about.parent.clone(), all[0].unnamed), (store.as_path(), 3, true, "Count", "/work/p", format!("agy:{C}"), false), "a list that cannot be read now leaves the names it had");
    assert_eq!(walk.names[&file].0, stamp_at("agy", &file), "and it is read again when it has changed");
    let mut copies = HashMap::new();
    walk.walk(&folder("agy", None, &kept), true, &mut copies);
    let old = &copies[&format!("agy:{B}")];
    assert!(old.about.gone && old.about.title == "Old" && !old.unnamed);
}
