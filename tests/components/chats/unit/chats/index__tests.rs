use super::*;
use std::cell::Cell;
use std::fs;
use std::time::{Duration, UNIX_EPOCH};

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_index_{tag}_{}", lico_util::random::random_hex(6)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn at(path: &Path, secs: u64) {
    fs::File::options().write(true).open(path).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
}

fn claude_record(home: &Path, folder: &str, sid: &str, cwd: &str, prompt: &str, mtime: u64) -> PathBuf {
    let dir = home.join("projects").join(folder);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{sid}.jsonl"));
    fs::write(&path, format!("{{\"type\":\"user\",\"cwd\":\"{cwd}\",\"message\":{{\"role\":\"user\",\"content\":\"{prompt}\"}}}}\n")).unwrap();
    at(&path, mtime);
    path
}

fn ids(read: &Found) -> Vec<String> {
    let mut found = read.found.clone();
    found.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0)));
    found.into_iter().map(|s| s.0).collect()
}

/// An update with a counter of the heads it was asked to read.
fn counted_update(home: &mut Home, dir: &Path, kind: Kind) -> usize {
    let (listed, cut) = list(kind, dir, LIST_MAX);
    let opened = Cell::new(0usize);
    let reads = home.update(listed, cut, &|p| {
        opened.set(opened.get() + 1);
        match kind {
            Kind::Claude => head_claude(p),
            Kind::Codex => head_codex(p),
        }
    });
    assert_eq!(reads, opened.get(), "the count says what was opened");
    reads
}

#[test]
fn a_bound_that_was_asked_for_stays_between_one_record_and_the_most() {
    assert_eq!((super::super::bounded(0), super::super::bounded(2500), super::super::bounded(usize::MAX)), (1, 2500, MAX_SCAN_FILES));
}

#[test]
fn the_newest_are_kept_a_tie_is_broken_by_the_path_and_the_rest_is_said_to_be_left_out() {
    let stamp = |secs| Stamp { size: 1, secs, nanos: 0 };
    let many: Vec<Listed> = (0..MAX_SCAN_FILES + 3).map(|n| (PathBuf::from(format!("/h/{n:07}")), stamp(10 + n as i64))).collect();
    let (kept, left_out) = newest(many, false);
    assert_eq!(kept.len(), MAX_SCAN_FILES);
    assert!(left_out, "three files were not kept");
    assert_eq!(kept[0].0, PathBuf::from(format!("/h/{:07}", MAX_SCAN_FILES + 2)), "the newest first");
    assert!(kept.iter().all(|(p, _)| p != &PathBuf::from("/h/0000000")), "the oldest are the ones left out");
    let tie: Vec<Listed> = (0..=MAX_SCAN_FILES).rev().map(|n| (PathBuf::from(format!("/h/{n:07}")), stamp(5))).collect();
    let (kept, left_out) = newest(tie, false);
    assert!(left_out && kept.len() == MAX_SCAN_FILES);
    assert!(kept.iter().all(|(p, _)| p != &PathBuf::from(format!("/h/{MAX_SCAN_FILES:07}"))), "a tie is broken by the path: the last path is the one left out");
    let few = vec![(PathBuf::from("/h/b"), stamp(5)), (PathBuf::from("/h/a"), stamp(5))];
    assert_eq!(newest(few.clone(), false).1, false, "all of them fit: nothing is left out");
    assert!(newest(few, true).1, "a listing that was cut says so even when what it found fits");
}

#[test]
fn an_unchanged_record_is_not_opened_again_a_grown_one_is_a_new_one_is_and_a_removed_one_goes() {
    let home = scratch("incremental");
    let old = claude_record(&home, "p", "cl-old", "/work/one", "old question", 1_000);
    claude_record(&home, "p", "cl-mid", "/work/two", "mid question", 2_000);
    let mut index = Home::default();
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 2, "the first pass opens both");
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 0, "nothing changed: nothing is opened");
    assert_eq!(ids(&index.read()), ["cl-mid", "cl-old"]);

    claude_record(&home, "q", "cl-new", "/work/one", "new question", 3_000);
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1, "only the new record is opened");
    assert_eq!(ids(&index.read()), ["cl-new", "cl-mid", "cl-old"]);

    claude_record(&home, "p", "cl-old", "/work/one", "an older question that was edited and is longer now", 1_000);
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1, "a record whose size changed is opened again");
    let title = index.read().found.into_iter().find(|s| s.0 == "cl-old").unwrap().2;
    assert!(title.starts_with("an older question"), "{title}");

    let same_size = fs::read_to_string(&old).unwrap().replace("an older", "a newer!");
    assert_eq!(same_size.len(), fs::read_to_string(&old).unwrap().len());
    fs::write(&old, same_size).unwrap();
    at(&old, 1_001);
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1, "a record whose time changed is opened again, whatever its size");

    fs::remove_file(&old).unwrap();
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 0);
    assert_eq!(ids(&index.read()), ["cl-new", "cl-mid"], "a removed record goes");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_file_that_is_no_chat_is_remembered_and_not_opened_again_until_it_changes() {
    let home = scratch("nochat");
    let dir = home.join("projects").join("p");
    fs::create_dir_all(&dir).unwrap();
    let broken = dir.join("cl-broken.jsonl");
    fs::write(&broken, "not json at all\n").unwrap();
    claude_record(&home, "p", "cl-ok", "/work/x", "a question", 5_000);
    let mut index = Home::default();
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 2);
    assert_eq!(ids(&index.read()), ["cl-ok"], "a file without a folder is no chat");
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 0, "and it is not read again while it is the same");
    fs::write(&broken, "{\"cwd\":\"/work/x\",\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"now it is one\"}}\n").unwrap();
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1);
    assert_eq!(ids(&index.read()).len(), 2, "once it has a folder it is a chat");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn only_jsonl_files_are_records_and_a_link_is_never_followed() {
    let home = scratch("jsonl");
    claude_record(&home, "p", "cl-real", "/work/x", "a question", 5_000);
    let dir = home.join("projects").join("p");
    for n in 0..50 {
        fs::write(dir.join(format!("note-{n}.txt")), "x").unwrap();
    }
    fs::write(dir.join("cl-packed.jsonl.zst"), lico_zstd::testing::fixture("codex_one")).unwrap(); // only Codex compresses its records
    fs::write(home.join("projects").join("stray.jsonl"), "{}\n").unwrap(); // a file straight in `projects`: no folder level, no record
    let nested = dir.join("cl-real").join("subagents");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("agent-1.jsonl"), "{}\n").unwrap(); // deeper than a Claude record lives: not listed
    let elsewhere = scratch("elsewhere");
    claude_record(&elsewhere, "q", "cl-outside", "/work/y", "outside", 9_000);
    lico_os::unix::fs::symlink(elsewhere.join("projects").join("q"), home.join("projects").join("linked")).unwrap();
    lico_os::unix::fs::symlink(elsewhere.join("projects").join("q").join("cl-outside.jsonl"), dir.join("cl-link.jsonl")).unwrap();
    let (listed, cut) = list(Kind::Claude, &home, LIST_MAX);
    let names: Vec<String> = listed.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["cl-real.jsonl"], "neither a linked folder, a linked file, another extension nor another depth is listed");
    assert!(!cut);
    let none = list(Kind::Claude, &home.join("absent"), LIST_MAX);
    assert!(none.0.is_empty() && !none.1, "a missing home is empty");
    fs::remove_dir_all(&home).unwrap();
    fs::remove_dir_all(&elsewhere).unwrap();
}

#[test]
fn a_codex_home_is_walked_down_the_dated_folders_and_the_listing_stops_at_its_bound() {
    let home = scratch("codex");
    let day = home.join("sessions").join("2026").join("11").join("12");
    fs::create_dir_all(&day).unwrap();
    for n in 0..5 {
        fs::write(day.join(format!("rollout-2026-11-12T10-00-0{n}-th-{n}.jsonl")), "{}\n").unwrap();
    }
    fs::write(day.join("history.db"), "x").unwrap();
    let too_deep = home.join("sessions").join("a").join("b").join("c").join("d").join("e").join("f");
    fs::create_dir_all(&too_deep).unwrap();
    fs::write(too_deep.join("rollout-deep.jsonl"), "{}\n").unwrap();
    let (listed, cut) = list(Kind::Codex, &home, LIST_MAX);
    assert_eq!((listed.len(), cut), (5, false), "five records; the other file and the one below the depth bound are not listed");
    let (listed, cut) = list(Kind::Codex, &home, 3);
    assert_eq!((listed.len(), cut), (3, true), "a listing that hits its bound says so");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn the_heads_give_the_session_the_folder_and_the_first_question_and_a_codex_thread_may_be_named_by_its_file() {
    let home = scratch("heads");
    let c = claude_record(&home, "p", "cl-1", "/work/a/", "what is the plan", 1_000);
    let (sid, cwd, title, mtime, path, _) = head_claude(&c).unwrap();
    assert_eq!((sid.as_str(), cwd.as_str(), mtime, &path), ("cl-1", "/work/a", 1_000, &c), "the folder has no trailing slash");
    assert!(title.starts_with("what is the plan"), "{title}");
    let bad = home.join("projects").join("p").join("-bad.jsonl");
    fs::write(&bad, fs::read(&c).unwrap()).unwrap();
    assert!(head_claude(&bad).is_none(), "a name that is no session id is no chat");

    let day = home.join("sessions");
    fs::create_dir_all(&day).unwrap();
    let x = day.join("rollout-2026-11-12T10-00-00-019a7654-1234-7000-8000-abcdef123456.jsonl");
    fs::write(&x, "{\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/work/b\"}}\n{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"fix the sidebar\"}}\n").unwrap();
    let (sid, cwd, title, ..) = head_codex(&x).unwrap();
    assert_eq!((sid.as_str(), cwd.as_str()), ("019a7654-1234-7000-8000-abcdef123456", "/work/b"), "no id in the meta record: the file name has it");
    assert!(title.starts_with("fix the sidebar"), "{title}");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_command_its_output_and_orcas_wake_up_are_no_first_question_in_the_head_of_a_chat() {
    let home = scratch("injected");
    let wake_up = "You have 1 orchestration message. Run `orca orchestration check --terminal term_1`.";
    let command = "<command-name>/model</command-name>\n            <command-message>model</command-message>\n            <command-args></command-args>";
    let user = |cwd: Option<&str>, text: &str| {
        let mut v = serde_json::json!({"type": "user", "message": {"role": "user", "content": text}});
        if let Some(cwd) = cwd {
            v["cwd"] = serde_json::json!(cwd);
        }
        v.to_string()
    };
    let dir = home.join("projects").join("p");
    fs::create_dir_all(&dir).unwrap();
    let head = [user(Some("/work/a"), command), user(None, "<local-command-stdout>Kept model as `Sonnet`</local-command-stdout>"), user(None, wake_up)];
    let only = dir.join("cl-only.jsonl");
    fs::write(&only, head.join("\n") + "\n").unwrap();
    assert_eq!(head_claude(&only).unwrap().2, "claude (cl-only)", "nothing of the person's in it: the provider and the id");
    let asked = dir.join("cl-asked.jsonl");
    fs::write(&asked, head.join("\n") + "\n" + &user(None, "plan the release") + "\n").unwrap();
    assert!(head_claude(&asked).unwrap().2.starts_with("plan the release"), "the first thing the person said is the title");

    let day = home.join("sessions");
    fs::create_dir_all(&day).unwrap();
    let x = day.join("rollout-2026-11-12T10-00-00-019a7654-1234-7000-8000-abcdef123456.jsonl");
    let codex = |text: &str| serde_json::json!({"type": "event_msg", "payload": {"type": "user_message", "message": text}}).to_string();
    let item = serde_json::json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": wake_up}]}}).to_string();
    fs::write(&x, ["{\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/work/b\"}}".to_string(), item, codex(wake_up), codex("fix the sidebar")].join("\n") + "\n").unwrap();
    assert!(head_codex(&x).unwrap().2.starts_with("fix the sidebar"), "the wake-up sentence typed into the terminal is no question, as a record or as an event");
    fs::remove_dir_all(&home).unwrap();
}

/// The id of the records the real `zstd` program made (`make-zstd-fixtures`): `session_meta` names it, the folder is `/work/proj`.
const PACKED_ID: &str = "0f3a9c52-1111-4222-8333-444455556666";

/// The frames of the fixture `fixture` as the compressed record of Codex conversation `id`, on day `day` of the sessions tree of `home`.
fn packed_record(home: &Path, day: &str, id: &str, bytes: &[u8]) -> PathBuf {
    let dir = home.join("sessions").join("2026").join("11").join(day);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("rollout-2026-11-{day}T10-00-00-{id}.jsonl.zst"));
    fs::write(&path, bytes).unwrap();
    path
}

/// What the frames of the fixture `name` decode to.
fn decoded(name: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    lico_zstd::Frames::new(lico_zstd::testing::fixture(name), u64::MAX).read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn a_compressed_codex_record_is_a_card_with_the_head_its_plain_form_gives_and_a_plain_one_of_the_same_name_is_listed_in_its_place() {
    let home = scratch("packed");
    let packed = packed_record(&home, "01", PACKED_ID, lico_zstd::testing::fixture("codex_one"));
    let alone = scratch("packed_plain");
    let plain = alone.join(format!("rollout-2026-11-01T10-00-00-{PACKED_ID}.jsonl"));
    fs::write(&plain, decoded("codex_one")).unwrap();
    let (sid, cwd, title, _, path, kin) = head_codex(&packed).unwrap();
    let (plain_sid, plain_cwd, plain_title, _, _, plain_kin) = head_codex(&plain).unwrap();
    assert_eq!((sid.as_str(), cwd.as_str(), path), (PACKED_ID, "/work/proj", packed.clone()));
    assert!(title.starts_with("a secret question"), "{title}");
    assert_eq!((sid, cwd, title, kin), (plain_sid, plain_cwd, plain_title, plain_kin), "the record gives the same head compressed or not");

    let both = "2f3a9c52-1111-4222-8333-444455556666";
    let twin = packed_record(&home, "02", both, lico_zstd::testing::fixture("codex_one"));
    fs::write(twin.with_extension(""), decoded("codex_one")).unwrap(); // Codex writes a plain file again when the conversation goes on
    packed_record(&home, "03", "3f3a9c52-1111-4222-8333-444455556666", lico_zstd::testing::fixture("codex_one"));
    let (listed, cut) = list(Kind::Codex, &home, LIST_MAX);
    let mut names: Vec<String> = listed.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    names.sort();
    assert!(!cut);
    assert_eq!(
        names,
        [
            format!("rollout-2026-11-01T10-00-00-{PACKED_ID}.jsonl.zst"),
            format!("rollout-2026-11-02T10-00-00-{both}.jsonl"),
            "rollout-2026-11-03T10-00-00-3f3a9c52-1111-4222-8333-444455556666.jsonl.zst".to_string(),
        ],
        "each conversation once: the compressed one whose plain form exists is not listed beside it"
    );
    fs::remove_dir_all(&home).unwrap();
    fs::remove_dir_all(&alone).unwrap();
}

#[test]
fn the_head_of_a_compressed_record_stops_where_the_head_of_a_plain_one_does() {
    let home = scratch("packed_head");
    let record = |id: &str, between: &[String]| {
        let meta = serde_json::json!({"type": "session_meta", "payload": {"id": id, "cwd": "/work/proj"}}).to_string();
        let question = serde_json::json!({"type": "event_msg", "payload": {"type": "user_message", "message": "the first question"}}).to_string();
        let lines: Vec<String> = std::iter::once(meta).chain(between.iter().cloned()).chain(std::iter::once(question)).collect();
        lico_zstd::testing::raw_frame((lines.join("\n") + "\n").as_bytes())
    };
    let put = |id: &str, bytes: Vec<u8>| {
        let path = home.join(format!("rollout-2026-11-01T10-00-00-{id}.jsonl.zst"));
        fs::write(&path, bytes).unwrap();
        path
    };
    let filler = serde_json::json!({"type": "turn_context", "payload": {"text": "x".repeat(MAX_CODEX_HEAD_BYTES as usize + 1000)}}).to_string();
    let near = put(PACKED_ID, record(PACKED_ID, &[]));
    assert!(head_codex(&near).unwrap().2.starts_with("the first question"));
    let far_id = "2f3a9c52-1111-4222-8333-444455556666";
    let far = put(far_id, record(far_id, &[filler]));
    let title = head_codex(&far).unwrap().2;
    assert!(title.starts_with("codex (") && !title.contains("first question"), "a question after more than the head's bytes of what the record holds decoded is not reached, as for a plain record: {title}");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_compressed_record_that_is_cut_off_or_no_zstd_or_holds_no_chat_is_no_card_and_is_not_opened_again_until_it_changes() {
    let home = scratch("packed_bad");
    packed_record(&home, "01", PACKED_ID, lico_zstd::testing::fixture("codex_400"));
    let whole = lico_zstd::testing::fixture("codex_400");
    packed_record(&home, "02", "2f3a9c52-1111-4222-8333-444455556666", &whole[..whole.len() / 2]);
    packed_record(&home, "03", "3f3a9c52-1111-4222-8333-444455556666", b"this is not a compressed record at all");
    packed_record(&home, "04", "4f3a9c52-1111-4222-8333-444455556666", lico_zstd::testing::fixture("noise_20k"));
    let mut index = Home::default();
    assert_eq!(counted_update(&mut index, &home, Kind::Codex), 4, "each is opened once");
    assert_eq!(ids(&index.read()), [PACKED_ID], "only the whole record is a chat");
    assert_eq!(counted_update(&mut index, &home, Kind::Codex), 0, "the others are remembered as no chat until they change");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_home_is_read_through_its_registry_slot_and_a_second_read_sees_the_change() {
    let home = scratch("slot");
    claude_record(&home, "p", "cl-a", "/work/a", "first", 1_000);
    assert_eq!(ids(&claude_home(&home)), ["cl-a"]);
    claude_record(&home, "p", "cl-b", "/work/a", "second", 2_000);
    let again = claude_home(&home);
    assert_eq!(ids(&again), ["cl-b", "cl-a"]);
    assert!(!again.left_out);
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn touching_a_claude_jsonl_mtime_or_appending_metadata_does_not_advance_updated_at_past_last_spoken() {
    let home = scratch("resume_touch");
    let dir = home.join("projects").join("p");
    fs::create_dir_all(&dir).unwrap();
    let old = dir.join("cl-old.jsonl");
    let newer = dir.join("cl-newer.jsonl");
    let old_ts = lico_util::time::parse_iso8601_ts("2026-10-01T10:00:00Z").unwrap();
    let newer_ts = lico_util::time::parse_iso8601_ts("2026-11-01T10:00:00Z").unwrap();
    fs::write(&old, "{\"type\":\"user\",\"cwd\":\"/work/a\",\"timestamp\":\"2026-10-01T09:59:00Z\",\"message\":{\"role\":\"user\",\"content\":\"old task\"}}\n{\"type\":\"assistant\",\"timestamp\":\"2026-10-01T10:00:00Z\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"done\"}]}}\n").unwrap();
    fs::write(&newer, "{\"type\":\"user\",\"cwd\":\"/work/a\",\"timestamp\":\"2026-11-01T10:00:00Z\",\"message\":{\"role\":\"user\",\"content\":\"newer task\"}}\n").unwrap();
    at(&old, old_ts);
    at(&newer, newer_ts);
    let mut index = Home::default();
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 2);
    assert_eq!(ids(&index.read()), ["cl-newer", "cl-old"]);
    // Simulate `claude --resume`: touch mtime and append a cost-state line with a much later timestamp.
    let mut body = fs::read_to_string(&old).unwrap();
    body.push_str("{\"type\":\"cost-state\",\"timestamp\":\"2026-12-28T05:00:00Z\",\"totalCostUSD\":0.1}\n");
    fs::write(&old, body).unwrap();
    at(&old, newer_ts + 86_400 * 50);
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 1, "only touched file is re-read");
    assert_eq!(counted_update(&mut index, &home, Kind::Claude), 0, "subsequent read hits cache");
    let read = index.read();
    let old_entry = read.found.iter().find(|r| r.0 == "cl-old").unwrap();
    assert_eq!(old_entry.3, old_ts, "updated_at remains last spoken timestamp despite newer mtime");
    assert_eq!(ids(&read), ["cl-newer", "cl-old"], "old chat stays below newer spoken chat");
    fs::remove_dir_all(&home).unwrap();
}
