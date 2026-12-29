//! What a Bot finds in the conversations on a host that has no store of what was said (it could not open it; `tools/said_at_once.rs` has the usual one) once it has an index of the records: the same as without it, and more of what was said long ago. The index is made in the background, `history` in the
//! reply says how it stood, and it only rules out: a conversation written after it is read as it is, a long record piece by piece and only up to a budget.

use lico_stage::{flows, host, seeds, wait_upto, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::talks::common::{mode, path, place, text, valid};

const IN_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000a1";
const DEEP_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000a2";
const OUT_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000b1";
const SECRET_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000c1";
const LONG_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000d1";
const PRIVATE_NOTE: &str = "hunter2-is-not-for-a-reader";

/// A host without the store of what was said, which is the one that searches by this index, and makes it as soon as it is wanted: a record is old enough at once, a build may follow a build at once, and one new conversation or an index of any age asks for one.
#[track_caller]
fn hist_host(folder: &Folder, more: &[(&str, &str)]) -> Host {
    let usual = [("LICO_SAID", "off"), ("LICO_HIST_INDEX_YOUNG_MS", "0"), ("LICO_HIST_INDEX_SPACING_MS", "0"), ("LICO_HIST_INDEX_MIN_NEW", "1"), ("LICO_HIST_INDEX_AGE_SECS", "0")];
    host(folder, usual.iter().chain(more).fold(Start::default().args(flows::three_programs(folder, "yes")), |start, (name, value)| start.env(name, *value)))
}

/// Pins a Bot of Claude on a folder; its address.
#[track_caller]
fn pin(conn: &mut Conn, at: &Path) -> String {
    text(&valid(conn, json!({"op": "bot.pin", "dir": at, "kind": "claude"}))["address"]).to_string()
}

#[track_caller]
fn find_in(conn: &mut Conn, bot: &str, query: &str, kind: &str) -> Value {
    valid(conn, json!({"op": "bot.find", "bot": bot, "query": query, "kind": kind}))
}

#[track_caller]
fn find(conn: &mut Conn, bot: &str, query: &str) -> Value {
    find_in(conn, bot, query, "chats")
}

/// The answer once the index holds every conversation of the folder: a search asks for a build and does not wait for it.
#[track_caller]
fn fresh_chats(conn: &mut Conn, bot: &str, query: &str) -> Value {
    wait_upto(Duration::from_secs(30), || Some(find(conn, bot, query)).filter(|reply| reply["history"]["state"] == "fresh"))
}

/// The conversations a reply names, as `claude:ID`, in a fixed order.
fn chat_handles(reply: &Value) -> Vec<String> {
    let mut named: Vec<String> = text(&reply["text"]).lines().filter(|line| line.starts_with("  claude:")).map(|line| line.split_whitespace().next().unwrap().to_string()).collect();
    named.sort();
    named
}

fn record_path(folder: &Folder, id: &str) -> PathBuf {
    seeds::claude_place(&folder.join("home/.claude"), "-work-alpha", id)
}

/// Puts a conversation where Claude keeps it in the home of the person, written this moment; its sayings are five seconds apart.
fn record(folder: &Folder, held_in: &Path, id: &str, sayings: &[(&str, &str)]) {
    let mut out = String::new();
    for (n, (role, words)) in sayings.iter().enumerate() {
        let mut said = seeds::claude_said(path(held_in), role, words);
        let fields = said.as_object_mut().unwrap();
        fields.extend([("version".into(), json!("2.1.330")), ("timestamp".into(), json!(format!("2026-11-01T10:{:02}:{:02}Z", n / 12, n % 12 * 5)))]);
        if n == 0 {
            fields.insert("sessionId".into(), json!(id));
        } else {
            fields.remove("cwd");
        }
        out.push_str(&format!("{said}\n"));
    }
    let at = record_path(folder, id);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, out).unwrap();
}

/// The folder of the Bot with four conversations in it and below it, one of them with a secret and one long, and the folder beside it, whose name begins with the same letters, with one.
fn librarian_world(folder: &Folder) -> (PathBuf, PathBuf) {
    let (own, next) = (place(folder, "alpha"), place(folder, "alphabet"));
    std::fs::create_dir(own.join("notes")).unwrap();
    std::fs::write(own.join("notes/plan.txt"), "The ferry timetable is in the blue binder.\nNothing else here.\n").unwrap();
    record(folder, &own, IN_ID, &[("user", "where is the ferry timetable kept"), ("assistant", "In the blue binder, as the plan says."), ("user", "thanks")]);
    record(folder, &own.join("notes"), DEEP_ID, &[("user", "which page of the binder holds the harbour map"), ("assistant", "Page three.")]);
    record(folder, &next, OUT_ID, &[("user", "what does the ferry cost"), ("assistant", "Nine coins.")]);
    record(folder, &own, SECRET_ID, &[("user", &format!("my password: {PRIVATE_NOTE} and the ferry")), ("assistant", "I will not repeat it.")]);
    let long: Vec<String> = (0..60).map(|n| format!("saying number {n:02} about the lighthouse {}", "x".repeat(600))).collect();
    let long: Vec<_> = long.iter().enumerate().map(|(n, words)| (["user", "assistant"][n % 2], words.as_str())).collect();
    record(folder, &own, LONG_ID, &long);
    (own, next)
}

fn has_line(text: &str, exact: &str) -> bool {
    text.lines().any(|l| l == exact)
}

fn count_prefix(text: &str, prefix: &str) -> usize {
    text.lines().filter(|l| l.starts_with(prefix)).count()
}

fn a_long_record(folder: &Folder, a: &Path, sid: &str, mib: u64) {
    record(folder, a, sid, &[("user", "the long talk about the weather"), ("assistant", "The old bridge is closed since the flood.")]);
    let f = OpenOptions::new().read(true).write(true).open(record_path(folder, sid)).unwrap();
    f.set_len(mib * 1024 * 1024).unwrap();
}

fn a_record_with_what_is_said_far_apart(folder: &Folder, a: &Path, sid: &str) {
    record(folder, a, sid, &[("user", "the old talk about the hangar"), ("assistant", "The zeppelin hangar is closed.")]);
    let filler = format!("{}\n", json!({"type": "attachment", "attachment": {"type": "x".repeat(30_000)}}));
    let filler_bytes = filler.as_bytes();
    let lorem = "lorem ipsum ".repeat(330);

    let file = OpenOptions::new().append(true).open(record_path(folder, sid)).unwrap();
    let mut pos = file.metadata().unwrap().len();
    let mut out = BufWriter::with_capacity(256 * 1024, file);
    let pad_to = |out: &mut BufWriter<std::fs::File>, pos: &mut u64, size: u64| {
        while *pos < size {
            out.write_all(filler_bytes).unwrap();
            *pos += filler_bytes.len() as u64;
        }
    };
    let say_many = |out: &mut BufWriter<std::fs::File>, pos: &mut u64, first: usize, last: usize, closing: &str| {
        for n in first..last {
            let tail = if n == last - 1 { closing } else { "" };
            let text = format!("talk {n} {lorem}{tail}");
            let doc = json!({
                "type": "assistant",
                "version": "2.1.330",
                "timestamp": format!("2026-11-02T10:{:02}:{:02}Z", (n / 60) % 60, n % 60),
                "message": {"role": "assistant", "content": [{"type": "text", "text": text}]},
            });
            let line = format!("{doc}\n");
            out.write_all(line.as_bytes()).unwrap();
            *pos += line.len() as u64;
        }
    };
    pad_to(&mut out, &mut pos, 33 << 20);
    say_many(&mut out, &mut pos, 0, 1050, "");
    pad_to(&mut out, &mut pos, 65 << 20);
    say_many(&mut out, &mut pos, 1050, 2100, "marzipan");
    out.flush().unwrap();
}

#[test]
fn the_conversations_are_indexed_in_the_background_and_the_answer_is_the_one_the_plain_search_gives() {
    let folder = Folder::new();
    let h = hist_host(&folder, &[]);
    let mut conn = h.conn();
    let (a, other) = librarian_world(&folder);
    let address = pin(&mut conn, &a);

    let first = find(&mut conn, &address, "binder");
    assert!(first["history"]["state"] == "building" && first["history"]["covered"] == 0, "{first}");
    assert!(first["files"].is_null() && first["commits"].is_null() && first["chats"] == 2 && first["index"].is_null(), "{first}");
    let mut expected_binder = vec![format!("claude:{IN_ID}"), format!("claude:{DEEP_ID}")];
    expected_binder.sort();
    assert_eq!(chat_handles(&first), expected_binder, "{}", first["text"]);
    let first_text = first["text"].as_str().unwrap();
    assert!(first_text.contains("history: ") && !first_text.contains("index: "), "{first_text}");
    assert!(find_in(&mut conn, &address, "ferry", "files")["history"].is_null());

    let second = fresh_chats(&mut conn, &address, "binder");
    let history = &second["history"];
    assert!(history["uncovered"] == 0 && history["unusable"] == 0 && history["late"] == 0 && history["failed"].is_null(), "{history}");
    assert!(history["covered"] == 4 && history["unread"] == 2, "{history}");
    assert!(second["chats"] == first["chats"] && chat_handles(&second) == chat_handles(&first));
    let second_text = second["text"].as_str().unwrap();
    assert!(second_text.contains("history: fresh (4 conversations in it, 2 of them not read, 0 not in it)"), "{second_text}");
    assert!(has_line(second_text, "chats: 2 of 2 that hold every word (4 looked at, 1 read, 0 could not be read, 2 ruled out by the index)"), "{second_text}");

    for (query, count) in [
        ("ferry", 1),
        ("ferry harbour", 0),
        ("lighthouse", 1),
        ("lighthouse ferry", 0),
        (PRIVATE_NOTE, 0),
        ("password hunter2", 0),
        ("nonexistentword", 0),
        ("blue binder", 1),
        ("harbour map", 1),
    ] {
        let said = find(&mut conn, &address, query);
        assert!(said["chats"] == count && said["history"]["state"] == "fresh", "{query}: {said}");
        let body = said["text"].as_str().unwrap().split_once('\n').map_or("", |(_, b)| b);
        assert!(!body.contains(PRIVATE_NOTE), "{query}: {body}");
    }

    let next_door = pin(&mut conn, &other);
    let door = find(&mut conn, &next_door, "ferry");
    assert!(door["chats"] == 1 && chat_handles(&door) == [format!("claude:{OUT_ID}")] && door["history"]["state"] == "fresh", "{door}");
    assert!(chat_handles(&find(&mut conn, &address, "ferry cost")).is_empty());

    let via_cli = h.cli(&["bot", "find", &address, "binder", "--kind", "chats"]);
    let out = String::from_utf8_lossy(&via_cli.stdout);
    assert!(via_cli.status.code() == Some(0) && out.contains("history: fresh (") && out.contains(&format!("claude:{IN_ID}")), "{out}");
}

#[test]
fn a_conversation_written_after_the_index_is_found_as_it_is_and_the_index_follows_it() {
    let folder = Folder::new();
    let h = hist_host(&folder, &[]);
    let mut conn = h.conn();
    let (a, _) = librarian_world(&folder);
    let address = pin(&mut conn, &a);
    fresh_chats(&mut conn, &address, "binder");

    let turns = [
        ("user", "where is the ferry timetable kept"),
        ("assistant", "In the blue binder, as the plan says."),
        ("user", "thanks"),
        ("assistant", "and the spare lamp is in the cellar"),
    ];
    record(&folder, &a, IN_ID, &turns);
    let grown = find(&mut conn, &address, "cellar");
    assert_eq!(chat_handles(&grown), [format!("claude:{IN_ID}")], "{}", grown["text"]);
    assert!(matches!(grown["history"]["state"].as_str(), Some("building" | "partial" | "fresh")));
    assert!(matches!(grown["history"]["uncovered"].as_u64(), Some(0 | 1)), "{}", grown["history"]);
    let settled = fresh_chats(&mut conn, &address, "cellar");
    assert!(chat_handles(&settled) == [format!("claude:{IN_ID}")] && settled["history"]["uncovered"] == 0);
    let mut expected_binder = vec![format!("claude:{IN_ID}"), format!("claude:{DEEP_ID}")];
    expected_binder.sort();
    assert_eq!(chat_handles(&find(&mut conn, &address, "binder")), expected_binder);

    let new_id = "7c1d2e3f-0000-4000-8000-0000000000e1";
    record(&folder, &a, new_id, &[("user", "is the quay open on sundays"), ("assistant", "The quay is open on sundays.")]);
    let added = find(&mut conn, &address, "quay");
    assert_eq!(chat_handles(&added), [format!("claude:{new_id}")], "{}", added["text"]);
    assert_eq!(fresh_chats(&mut conn, &address, "quay")["history"]["covered"], 5);
}

#[test]
fn a_word_said_long_ago_in_a_long_conversation_is_found_through_the_index_which_holds_more_of_it_than_the_plain_search_reads() {
    let folder = Folder::new();
    let h = hist_host(&folder, &[]);
    let mut conn = h.conn();
    let (a, _) = librarian_world(&folder);
    let long_id = "7c1d2e3f-0000-4000-8000-0000000000e2";
    let filler = "bollard capstan ".repeat(3200);
    let mut owned: Vec<(&str, String)> = vec![
        ("user", "hello there".into()),
        ("assistant", "the keeper of the lighthouse is called Wilhelmina".into()),
    ];
    for n in 0..6 {
        owned.push((if n % 2 == 0 { "user" } else { "assistant" }, format!("{filler}part {n}")));
    }
    let refs: Vec<(&str, &str)> = owned.iter().map(|(r, t)| (*r, t.as_str())).collect();
    record(&folder, &a, long_id, &refs);

    let address = pin(&mut conn, &a);
    let first = find(&mut conn, &address, "wilhelmina");
    assert!(first["history"]["state"] == "building" && chat_handles(&first).is_empty(), "{}", first["text"]);
    let found = fresh_chats(&mut conn, &address, "wilhelmina");
    assert_eq!(chat_handles(&found), [format!("claude:{long_id}")], "{}", found["text"]);
    assert!(found["text"].as_str().unwrap().contains("Wilhelmina"), "{}", found["text"]);
}

#[test]
fn a_record_that_is_too_long_for_a_search_is_not_tried_again_once_the_index_knows_it_and_the_search_says_how_many_it_passed_over() {
    let folder = Folder::new();
    let h = hist_host(&folder, &[]);
    let mut conn = h.conn();
    let (a, _) = librarian_world(&folder);
    let big = "7c1d2e3f-0000-4000-8000-0000000000e2";
    record(&folder, &a, big, &[("user", "the long talk about the old bridge"), ("assistant", "The old bridge is closed.")]);
    OpenOptions::new().read(true).write(true).open(record_path(&folder, big)).unwrap().set_len(2 * 1024u64.pow(3) + 1).unwrap();

    let address = pin(&mut conn, &a);
    let first = find(&mut conn, &address, "nonexistentword");
    assert!(first["history"]["state"] == "building", "{first}");
    assert!(has_line(first["text"].as_str().unwrap(), "chats: 0 of 0 that hold every word (5 looked at, 5 read, 1 could not be read)"), "{}", first["text"]);

    let second = fresh_chats(&mut conn, &address, "nonexistentword");
    assert!(second["history"]["covered"] == 5 && second["history"]["uncovered"] == 0 && second["history"]["unread"] == 4, "{}", second["history"]);
    assert!(
        has_line(second["text"].as_str().unwrap(), "chats: 0 of 0 that hold every word (5 looked at, 0 read, 0 could not be read, 4 ruled out by the index, 1 too long to read)"),
        "{}",
        second["text"]
    );
    let kept = std::fs::read_to_string(folder.join("hist_index/manifest")).unwrap();
    assert!(count_prefix(&kept, "d l ") == 1 && count_prefix(&kept, "d b ") == 0, "{kept}");

    let found = find(&mut conn, &address, "binder");
    let mut expected_binder = vec![format!("claude:{IN_ID}"), format!("claude:{DEEP_ID}")];
    expected_binder.sort();
    assert!(chat_handles(&found) == expected_binder && found["text"].as_str().unwrap().contains("1 too long to read"), "{}", found["text"]);

    OpenOptions::new().read(true).write(true).open(record_path(&folder, big)).unwrap().set_len(66 * 1024 * 1024).unwrap();
    let again = find(&mut conn, &address, "nonexistentword");
    let again_text = again["text"].as_str().unwrap();
    assert!(!again_text.contains("too long to read") && again_text.contains("1 could not be read"), "{again_text}");
}

#[test]
fn a_record_over_64_mib_is_read_as_a_stream_when_the_index_names_it_and_is_ruled_out_by_its_words() {
    let folder = Folder::new();
    let h = hist_host(&folder, &[]);
    let mut conn = h.conn();
    let (a, _) = librarian_world(&folder);
    let big = "7c1d2e3f-0000-4000-8000-0000000000e3";
    a_long_record(&folder, &a, big, 65);
    let address = pin(&mut conn, &a);

    let first = find(&mut conn, &address, "flood");
    assert!(first["history"]["state"] == "building" && chat_handles(&first).is_empty(), "{}", first["text"]);
    assert!(first["text"].as_str().unwrap().contains("1 could not be read"), "{}", first["text"]);

    let found = fresh_chats(&mut conn, &address, "flood");
    let found_text = found["text"].as_str().unwrap();
    assert!(chat_handles(&found) == [format!("claude:{big}")] && found_text.contains("bridge is closed"), "{found_text}");
    assert!(
        has_line(found_text, "chats: 1 of 1 that hold every word (5 looked at, 1 read, 0 could not be read, 4 ruled out by the index, 1 of them long records read in depth)"),
        "{found_text}"
    );
    assert!(!found_text.contains("left unread") && !found_text.contains("limits:"), "{found_text}");
    let kept = std::fs::read_to_string(folder.join("hist_index/manifest")).unwrap();
    assert!(count_prefix(&kept, "d p0/1 ") == 1 && count_prefix(&kept, "d l ") == 0, "{kept}");

    let nothing = find(&mut conn, &address, "nonexistentword");
    assert!(has_line(nothing["text"].as_str().unwrap(), "chats: 0 of 0 that hold every word (5 looked at, 0 read, 0 could not be read, 5 ruled out by the index)"), "{}", nothing["text"]);
    let mut expected_binder = vec![format!("claude:{IN_ID}"), format!("claude:{DEEP_ID}")];
    expected_binder.sort();
    assert_eq!(chat_handles(&find(&mut conn, &address, "binder")), expected_binder);
}

#[test]
fn a_word_said_only_far_back_in_a_long_record_is_found_by_the_piece_that_holds_it_and_one_that_no_one_saying_holds_is_not() {
    let folder = Folder::new();
    let h = hist_host(&folder, &[]);
    let mut conn = h.conn();
    let (a, _) = librarian_world(&folder);
    let far = "7c1d2e3f-0000-4000-8000-0000000000e5";
    a_record_with_what_is_said_far_apart(&folder, &a, far);
    let address = pin(&mut conn, &a);

    let old = fresh_chats(&mut conn, &address, "zeppelin");
    let old_text = old["text"].as_str().unwrap();
    assert!(chat_handles(&old) == [format!("claude:{far}")] && old_text.contains("zeppelin hangar is closed"), "{old_text}");
    assert!(old_text.lines().any(|l| l.ends_with("1 of them long records read in depth)")) && !old_text.contains("left unread"), "{old_text}");
    let kept = std::fs::read_to_string(folder.join("hist_index/manifest")).unwrap();
    let piece_lines = kept
        .lines()
        .filter(|l| {
            let Some(rest) = l.strip_prefix("d p").or_else(|| l.strip_prefix("d P")) else { return false };
            rest.split_once("/3 ").is_some_and(|(num, _)| !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()))
        })
        .count();
    assert_eq!(piece_lines, 3, "{kept}");

    let new = find(&mut conn, &address, "marzipan");
    assert!(chat_handles(&new) == [format!("claude:{far}")] && new["text"].as_str().unwrap().contains("marzipan"), "{}", new["text"]);
    let both = find(&mut conn, &address, "zeppelin marzipan");
    let both_text = both["text"].as_str().unwrap();
    assert!(chat_handles(&both).is_empty() && both_text.lines().any(|l| l.ends_with("0 read, 0 could not be read, 5 ruled out by the index)")), "{both_text}");
}

#[test]
fn a_search_reads_long_records_only_up_to_its_budget_and_says_how_many_it_left() {
    let folder = Folder::new();
    let cap = (1u64 << 20).to_string();
    let h = hist_host(&folder, &[("LICO_HIST_HUGE_BYTES", &cap)]);
    let mut conn = h.conn();
    let (a, _) = librarian_world(&folder);
    let big = "7c1d2e3f-0000-4000-8000-0000000000e4";
    a_long_record(&folder, &a, big, 65);
    let address = pin(&mut conn, &a);

    let left = fresh_chats(&mut conn, &address, "flood");
    let left_text = left["text"].as_str().unwrap();
    assert!(chat_handles(&left).is_empty(), "{left_text}");
    assert!(
        has_line(left_text, "chats: 0 of 0 that hold every word (5 looked at, 0 read, 0 could not be read, 4 ruled out by the index, 1 long records left unread)"),
        "{left_text}"
    );
    assert!(left["cut"].as_array().unwrap().iter().any(|w| w.as_str().is_some_and(|s| s.contains("left unread"))) && left_text.contains("limits: "), "{left}");
}

#[test]
fn the_files_of_the_index_of_the_conversations_are_private_to_the_owner_and_hold_no_secret() {
    let folder = Folder::new();
    let h = hist_host(&folder, &[]);
    let mut conn = h.conn();
    let (a, _) = librarian_world(&folder);
    let address = pin(&mut conn, &a);
    fresh_chats(&mut conn, &address, "binder");

    let kept = folder.join("hist_index");
    assert!(kept.is_dir() && mode(&kept) == 0o700, "{}", kept.display());
    let paths: Vec<PathBuf> = std::fs::read_dir(&kept).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(!paths.is_empty());
    let names: Vec<String> = paths.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert!(names.iter().any(|n| n == "manifest") && names.iter().any(|n| n.ends_with(".fm")) && !names.iter().any(|n| n.ends_with(".tmp")), "{names:?}");
    for path in &paths {
        assert_eq!(mode(path), 0o600, "{}", path.display());
        let raw = std::fs::read(path).unwrap();
        assert!(!raw.windows(PRIVATE_NOTE.len()).any(|w| w == PRIVATE_NOTE.as_bytes()), "{}", path.display());
    }
}
