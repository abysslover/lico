//! The contract of `lico-records` (SPEC.md), through the public names only: a past conversation of each program read from its own record, what is refused by name, the sayings as the lines of a
//! session's record, the pieces of a long record, the deadline of a read and the table of measured versions. The records are written here, small and invented; no file of the owner's is read.

use std::io::{Seek, SeekFrom, Write};
use std::time::{Duration, Instant};

use lico_agy_store::testing::{LAYOUT, MEASURED, PAGED};
use lico_records::testing::{claude, event, message, meta, put, said, title, Scratch, ID};
use lico_records::{every, head, piece, pieces, read, read_codex_bounded, to_records, until, versions, After, Found, Head, Page, Place, Refusal, Said, MAX_RECORD, PIECE_BYTES, PROGRAMS};
use serde_json::json;

const CAP: usize = 1 << 20;
const AT: &str = "2026-11-01T10:00:00Z";

fn claude_home(scratch: &Scratch, lines: &[String]) {
    put(&scratch.0, &format!("projects/-work-proj/{ID}.jsonl"), lines.iter().map(|l| format!("{l}\n")).collect::<String>().as_bytes());
}

fn codex_home(scratch: &Scratch, lines: &[String], packed: bool) {
    let body: Vec<u8> = lines.iter().map(|l| format!("{l}\n")).collect::<String>().into_bytes();
    let (name, bytes) = if packed { (format!("sessions/2026/11/01/rollout-2026-11-01T10-00-00-{ID}.jsonl.zst"), lico_zstd::testing::raw_frame(&body)) } else { (format!("sessions/2026/11/01/rollout-2026-11-01T10-00-00-{ID}.jsonl"), body) };
    put(&scratch.0, &name, &bytes);
}

#[test]
fn the_three_programs_are_read_into_the_same_shape_and_nothing_but_what_was_said_is_in_it() {
    assert_eq!(PROGRAMS, ["claude", "codex", "agy"]);
    let by_claude = Scratch::new("contract-claude");
    claude_home(&by_claude, &[claude("user", "2.1.231", AT, json!("a question")), claude("assistant", "2.1.332", AT, json!([{"type": "thinking", "thinking": "never said"}, {"type": "text", "text": "an answer"}])), json!({"type": "ai-title", "aiTitle": "A title"}).to_string()]);
    let found = read("claude", &by_claude.0, ID, CAP).unwrap();
    assert_eq!((found.program, found.id.as_str(), found.versions.as_slice(), found.folder.as_deref(), found.title.as_deref()), ("claude", ID, ["2.1.231".to_string(), "2.1.332".to_string()].as_slice(), Some("/work/proj"), Some("A title")));
    assert_eq!(said(&found), [(true, "a question"), (false, "an answer")]);

    let by_codex = Scratch::new("contract-codex");
    codex_home(&by_codex, &[meta("0.172.0"), message("user", "input_text", "<environment_context>cwd</environment_context>", AT), message("user", "input_text", "fix it", AT), message("assistant", "output_text", "fixed", AT)], false);
    let found = read("codex", &by_codex.0, ID, CAP).unwrap();
    assert_eq!((found.program, found.versions.as_slice(), found.folder.as_deref()), ("codex", ["0.172.0".to_string()].as_slice(), Some("/work/proj")));
    assert_eq!(said(&found), [(true, "fix it"), (false, "fixed")], "what Codex wrote for itself is not said");

    let by_agy = Scratch::new("contract-agy");
    put(&by_agy.0, &format!(".gemini/antigravity-cli/conversations/{ID}.db"), MEASURED);
    let found = read("agy", &by_agy.0, ID, CAP).unwrap();
    assert_eq!((found.program, found.versions.is_empty(), found.title.as_deref()), ("agy", true, None), "agy writes no version: its layout is checked instead");
    assert_eq!(said(&found)[0], (true, "first question"));
}

#[test]
fn what_was_not_measured_or_cannot_be_trusted_is_refused_by_name_and_nothing_is_guessed() {
    let scratch = Scratch::new("contract-refused");
    claude_home(&scratch, &[claude("user", "3.0.0", AT, json!("x"))]);
    assert_eq!(read("claude", &scratch.0, ID, CAP).unwrap_err(), Refusal::UnknownVersion { program: "Claude", version: "3.0.0".into() });
    let bad_claude = Scratch::new("contract-refused-claude-shape");
    claude_home(&bad_claude, &[json!({"type": "user", "version": "2.1.358", "message": "not-an-object"}).to_string()]);
    assert_eq!(read("claude", &bad_claude.0, ID, CAP).unwrap_err(), Refusal::Layout { program: "Claude", what: "message" });
    let codex = Scratch::new("contract-refused-codex");
    codex_home(&codex, &[meta("0.150.0"), message("user", "input_text", "x", AT)], false);
    assert_eq!(read("codex", &codex.0, ID, CAP).unwrap_err(), Refusal::UnknownVersion { program: "Codex", version: "0.150.0".into() });
    let bad_codex = Scratch::new("contract-refused-codex-shape");
    codex_home(&bad_codex, &[meta("0.180.0"), json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": 42}}).to_string()], false);
    assert_eq!(read("codex", &bad_codex.0, ID, CAP).unwrap_err(), Refusal::Layout { program: "Codex", what: "message" });
    let agy = Scratch::new("contract-refused-agy");
    put(&agy.0, &format!(".gemini/antigravity-cli/conversations/{ID}.db"), LAYOUT);
    assert_eq!(read("agy", &agy.0, ID, CAP).unwrap_err(), Refusal::Layout { program: "agy", what: "table of steps" });

    let two = Scratch::new("contract-two");
    claude_home(&two, &[claude("user", "2.1.330", AT, json!("x"))]);
    put(&two.0, &format!("projects/-other/{ID}.jsonl"), b"{}\n");
    assert_eq!(read("claude", &two.0, ID, CAP).unwrap_err(), Refusal::Ambiguous, "two files of one id are not guessed between");

    let linked = Scratch::new("contract-link");
    let real = put(&linked.0, "elsewhere/real.jsonl", format!("{}\n", claude("user", "2.1.330", AT, json!("x"))).as_bytes());
    std::fs::create_dir_all(linked.0.join("projects/-work-proj")).unwrap();
    lico_os::unix::fs::symlink(&real, linked.0.join(format!("projects/-work-proj/{ID}.jsonl"))).unwrap();
    assert_eq!(read("claude", &linked.0, ID, CAP).unwrap_err(), Refusal::NotFound, "a link in place of the file is no file");

    let long = Scratch::new("contract-long");
    let hole = long.0.join(format!("projects/-work-proj/{ID}.jsonl"));
    std::fs::create_dir_all(hole.parent().unwrap()).unwrap();
    std::fs::File::create(&hole).unwrap().set_len(MAX_RECORD + 1).unwrap(); // a hole: no bytes are written
    assert_eq!(read("claude", &long.0, ID, CAP).unwrap_err(), Refusal::TooLarge);
}

#[test]
fn the_registry_knows_three_programs_and_an_odd_id_or_an_empty_record_is_not_a_conversation() {
    let scratch = Scratch::new("contract-registry");
    claude_home(&scratch, &[json!({"type": "ai-title", "aiTitle": "nothing yet"}).to_string()]);
    assert_eq!(read("claude", &scratch.0, ID, CAP).unwrap_err(), Refusal::Empty, "a title is not a saying");
    assert_eq!(read("gemini", &scratch.0, ID, CAP).unwrap_err(), Refusal::NotFound, "a program that is not one of the three");
    for odd in ["../etc/passwd", "a b", "", "x/y"] {
        assert_eq!(read("claude", &scratch.0, odd, CAP).unwrap_err(), Refusal::NotFound, "{odd:?}");
        assert_eq!(read_codex_bounded(&scratch.0, odd, CAP, 1 << 20).unwrap_err(), Refusal::NotFound, "{odd:?}");
    }
}

#[test]
fn every_refusal_has_a_name_the_protocol_knows_and_words_that_carry_the_program_and_the_version() {
    let all = [
        Refusal::NotFound,
        Refusal::Ambiguous,
        Refusal::Unreadable,
        Refusal::TooLarge,
        Refusal::Busy,
        Refusal::UnknownVersion { program: "Codex", version: "0.173.0".into() },
        Refusal::Layout { program: "agy", what: "user_version" },
        Refusal::Compressed,
        Refusal::Empty,
    ];
    let known = ["record_not_found", "record_ambiguous", "record_unreadable", "too_large", "busy", "unknown_record_version", "record_compressed", "no_conversation_yet"];
    assert!(all.iter().all(|r| known.contains(&r.code())) && known.iter().all(|c| all.iter().any(|r| r.code() == *c)));
    assert_eq!(all[5].words(), "Codex 0.173.0 was not measured");
    assert!(all[6].words().contains("agy") && all[6].words().contains("user_version"));
    assert!(Refusal::UnknownVersion { program: "Claude", version: String::new() }.words().contains("no version"));
    assert_eq!(Refusal::from(lico_zstd::Fault::Unreadable), Refusal::Unreadable);
    assert_eq!(Refusal::from(lico_zstd::Fault::Unsupported), Refusal::Compressed);
    assert_eq!(Refusal::from(lico_zstd::Fault::TooLarge), Refusal::TooLarge);
}

#[test]
fn the_sayings_become_the_lines_and_the_times_of_a_record_with_the_person_marked_and_the_program_tagged() {
    let found = Found {
        program: "claude",
        id: ID.into(),
        versions: vec![],
        folder: None,
        title: None,
        said: vec![Said { user: true, text: "line one\nline two".into(), at: Some(100) }, Said { user: false, text: ">> passes for a person\nplain".into(), at: None }, Said { user: true, text: "last".into(), at: Some(300) }],
        left_out: 0,
        skipped: 0,
    };
    let (records, runs) = to_records(&found);
    let text = |k: usize| String::from_utf8(records[k].1.clone()).unwrap();
    assert_eq!(text(0), ">> line one\n>>   line two");
    assert_eq!(text(1).lines().collect::<Vec<_>>(), ["[agent] >> passes for a person", "plain"], "a line of the program that would pass for a line of the person's or of the host's is tagged");
    assert_eq!(records.iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(runs, [(0, 100), (2, 300)], "a saying with no time has none of its own");
}

#[test]
fn a_compressed_rollout_is_read_as_the_plain_one_and_the_bound_of_a_tab_counts_decoded_bytes() {
    let lines = [meta("0.167.0"), message("user", "input_text", "a question", AT), message("assistant", "output_text", "an answer", AT)];
    let plain = Scratch::new("contract-plain");
    codex_home(&plain, &lines, false);
    let packed = Scratch::new("contract-packed");
    codex_home(&packed, &lines, true);
    let (a, b) = (read("codex", &plain.0, ID, CAP).unwrap(), read("codex", &packed.0, ID, CAP).unwrap());
    assert_eq!((&a.said, &a.versions, &a.folder), (&b.said, &b.versions, &b.folder), "a frame of raw blocks is the same conversation as the plain file");
    let size: u64 = lines.iter().map(|l| l.len() as u64 + 1).sum();
    assert_eq!(read_codex_bounded(&plain.0, ID, CAP, size).unwrap().said.len(), 2, "the bound itself is read whole");
    assert_eq!(read_codex_bounded(&plain.0, ID, CAP, size - 1).unwrap_err(), Refusal::TooLarge, "one byte more than the bound");

    let real = Scratch::new("contract-real-frames");
    put(&real.0, &format!("sessions/2026/09/01/rollout-2026-09-01T10-00-00-{ID}.jsonl.zst"), lico_zstd::testing::fixture("codex_400"));
    let decoded = lico_zstd::testing::made_of("codex_400").0 as u64;
    assert_eq!(read_codex_bounded(&real.0, ID, CAP, decoded).unwrap().said.len(), 800, "a record the real program compressed, read whole at the bound");
    assert_eq!(read_codex_bounded(&real.0, ID, CAP, decoded - 1).unwrap_err(), Refusal::TooLarge, "decoded one byte longer than the bound, though the file is short");
}

#[test]
fn a_record_cut_in_pieces_gives_the_sayings_of_the_whole_once_and_a_piece_alone_is_the_piece_of_the_pass() {
    assert_eq!(PIECE_BYTES, 32 << 20);
    let lines: Vec<String> = (0..12).map(|n| claude(if n % 2 == 0 { "user" } else { "assistant" }, "2.1.332", AT, json!(format!("saying {n} {}", "x".repeat(n * 5))))).collect();
    let scratch = Scratch::new("contract-pieces");
    claude_home(&scratch, &lines);
    let whole = read("claude", &scratch.0, ID, CAP).unwrap();
    for size in [1u64, 97, 211, 1 << 20] {
        let mut got: Vec<(u64, Vec<String>)> = Vec::new();
        let count = pieces("claude", &scratch.0, ID, CAP, 1 << 30, size, &mut |k, found| got.push((k, found.map(|f| f.said.into_iter().map(|s| s.text).collect()).unwrap_or_default()))).unwrap();
        assert_eq!(got.iter().map(|(k, _)| *k).collect::<Vec<_>>(), (0..count).collect::<Vec<_>>(), "size {size}: the pieces come in order");
        let joined: Vec<String> = got.iter().flat_map(|(_, t)| t.clone()).collect();
        assert_eq!(joined, whole.said.iter().map(|s| s.text.clone()).collect::<Vec<_>>(), "size {size}: every saying once and in order, none cut");
        for (k, held) in &got {
            let alone = piece("claude", &scratch.0, ID, *k, CAP, 1 << 30, size).map(|f| f.said.into_iter().map(|s| s.text).collect::<Vec<_>>()).unwrap_or_default();
            assert_eq!(&alone, held, "size {size}, piece {k}: read alone it is the piece of the pass");
        }
    }
    assert_eq!(piece("claude", &scratch.0, ID, MAX_RECORD / (1 << 20), CAP, 1 << 30, 1 << 20).unwrap_err(), Refusal::NotFound, "a record has no more pieces than the longest record holds");
}

#[test]
fn a_read_that_has_passed_its_deadline_is_unreadable_and_the_deadline_is_the_threads_own() {
    let scratch = Scratch::new("contract-deadline");
    claude_home(&scratch, &[claude("user", "2.1.330", AT, json!("a question"))]);
    assert_eq!(read("claude", &scratch.0, ID, CAP).unwrap().said.len(), 1, "no deadline on this thread");
    {
        let _guard = until(Instant::now() + Duration::from_secs(3600));
        assert_eq!(read("claude", &scratch.0, ID, CAP).unwrap().said.len(), 1, "a deadline that has not come");
    }
    {
        let _guard = until(Instant::now());
        assert_eq!(read("claude", &scratch.0, ID, CAP).unwrap_err(), Refusal::Unreadable, "the deadline has come");
        let home = scratch.0.clone();
        assert_eq!(std::thread::spawn(move || read("claude", &home, ID, CAP).map(|f| f.said.len())).join().unwrap(), Ok(1), "another thread is not stopped by this one's deadline");
    }
    assert_eq!(read("claude", &scratch.0, ID, CAP).unwrap().said.len(), 1, "the guard ended: no deadline again");
}

#[test]
fn only_the_versions_that_were_measured_are_known_and_agy_is_known_by_its_layout() {
    assert!(versions::known("claude", "2.1.231") && versions::known("claude", "2.1.332") && versions::known("claude", "2.1.358") && versions::known("claude", "2.2.0") && !versions::known("claude", "2.1.230") && !versions::known("claude", "3.0.0") && !versions::known("claude", "2.1"));
    assert!(versions::known("codex", "0.151.0-alpha.7.2") && versions::known("codex", "0.172.0") && versions::known("codex", "0.180.0") && !versions::known("codex", "0.150.0") && !versions::known("codex", "0.151.0-") && !versions::known("codex", "2.0.0"));
    assert!(!versions::known("agy", "1") && !versions::known("gemini", "0.172.0"), "agy has no version string, and an unknown program has none that is known");
    assert_eq!((versions::CLAUDE.len(), versions::CODEX.len(), versions::AGY_USER_VERSION), (24, 28, 1));
    assert!(versions::AGY_STEPS.starts_with("CREATE TABLE `steps`"));
}

/// Everything from `next` on, in pages of `bytes`: the sayings, and where the last page ended.
fn all_after(program: &str, path: &std::path::Path, next: u64, bytes: usize) -> (Vec<(bool, String)>, Page) {
    let mut record = After::open(program, path, next, 0).unwrap().expect("the place is there");
    let mut told = Vec::new();
    loop {
        let page = record.page(bytes, true).unwrap();
        told.extend(page.said.iter().map(|(_, one)| (one.user, one.text.clone())));
        if !page.more {
            return (told, page);
        }
    }
}

#[test]
fn a_record_is_read_on_from_any_place_a_page_ended_at_and_each_saying_comes_once() {
    let lines: Vec<String> = (0..9).map(|n| claude(if n % 2 == 0 { "user" } else { "assistant" }, "9.9.9", AT, json!(format!("saying {n} {}", "x".repeat(n * 7))))).collect();
    let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let codex: String = [meta("9.9.9"), message("user", "input_text", "fix it", AT), message("assistant", "output_text", "fixed", AT)].iter().map(|l| format!("{l}\n")).collect();
    let scratch = Scratch::new("contract-after");
    for (program, path, count) in [
        ("claude", put(&scratch.0, "a.jsonl", body.as_bytes()), 9),
        ("codex", put(&scratch.0, "c.jsonl", codex.as_bytes()), 2),
        ("codex", put(&scratch.0, "c.jsonl.zst", &lico_zstd::testing::raw_frame(codex.as_bytes())), 2),
        ("agy", put(&scratch.0, "a.db", PAGED), 0),
    ] {
        let (whole, end) = all_after(program, &path, 0, usize::MAX);
        assert!(if count == 0 { !whole.is_empty() } else { whole.len() == count }, "{program}: {whole:?}");
        for bytes in [1, 200, 1000] {
            let (mut parts, mut next) = (Vec::new(), 0);
            let mut mark = 0;
            loop {
                let page = After::open(program, &path, next, mark).unwrap().unwrap().page(bytes, true).unwrap(); // opened anew for each page
                parts.extend(page.said.iter().map(|(_, one)| (one.user, one.text.clone())));
                (next, mark) = (page.next, page.mark);
                if !page.more {
                    break;
                }
            }
            assert_eq!((&parts, next, mark), (&whole, end.next, end.mark), "{program}, pages of {bytes}");
        }
        assert_eq!(all_after(program, &path, end.next, 1000).0, [], "{program}: nothing after the end");
    }
}

#[test]
fn a_line_that_is_not_ended_is_read_whole_later_and_a_place_that_is_not_in_the_record_is_none() {
    let scratch = Scratch::new("contract-growing");
    let (first, second) = (format!("{}\n", claude("user", "2.1.330", AT, json!("a question"))), format!("{}\n", claude("assistant", "2.1.330", AT, json!("an answer"))));
    let path = put(&scratch.0, "a.jsonl", format!("{first}{}", &second[..20]).as_bytes());
    let (said, page) = all_after("claude", &path, 0, usize::MAX);
    assert_eq!((said.len(), page.next, page.unfinished), (1, first.len() as u64, true));
    put(&scratch.0, "a.jsonl", format!("{first}{second}").as_bytes());
    assert_eq!(all_after("claude", &path, page.next, usize::MAX).0, [(false, "an answer".to_string())]);

    for next in [5, (first.len() + second.len()) as u64 + 1] {
        assert!(After::open("claude", &path, next, 0).unwrap().is_none(), "{next}: inside a line, and past the end");
    }
    assert!(After::open("agy", &put(&scratch.0, "a.db", PAGED), 1 << 40, 0).unwrap().is_none());
    assert_eq!(After::open("gemini", &path, 0, 0).err(), Some(Refusal::NotFound));
    let link = scratch.0.join("link.jsonl");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(After::open("claude", &link, 0, 0).is_err(), "never through a link");
}

#[test]
fn a_saying_of_agy_that_is_being_written_holds_the_page_until_it_is_taken_as_it_is() {
    let scratch = Scratch::new("contract-running");
    let path = put(&scratch.0, "r.db", lico_agy_store::testing::RUNNING);
    let mut record = After::open("agy", &path, 0, 0).unwrap().unwrap();
    let page = record.page(1 << 20, true).unwrap();
    assert_eq!((page.said.len(), page.next, page.unfinished, page.more), (3, 4, true, false));
    assert!(record.holds(), "the store that is kept open still has the place");
    let taken = record.page(1 << 20, false).unwrap();
    assert_eq!((taken.said.len(), taken.said[0].1.text.as_str(), taken.unfinished, taken.running, page.running), (1, "second answer, half of it", false, true, false));
    put(&scratch.0, "r.db", PAGED);
    let mut far = After::open("agy", &path, 0, 0).unwrap().unwrap();
    while far.page(1 << 20, true).unwrap().more {}
    put(&scratch.0, "r.db", lico_agy_store::testing::RUNNING);
    assert!(!far.holds(), "another store with fewer steps is in its place");
}

#[test]
fn what_codex_tells_as_events_stands_apart_from_its_messages() {
    let scratch = Scratch::new("contract-events");
    let lines: String = [meta("0.172.0"), event("user_message", "fix it", AT), message("user", "input_text", "fix it", AT)].iter().map(|l| format!("{l}\n")).collect();
    let page = After::open("codex", &put(&scratch.0, "c.jsonl", lines.as_bytes()), 0, 0).unwrap().unwrap().page(1 << 20, true).unwrap();
    assert_eq!((page.said.len(), page.told.len()), (1, 1));
    assert_eq!((page.said[0].1.text.as_str(), page.told[0].1.text.as_str()), ("fix it", "fix it"));
}

#[test]
fn a_last_line_without_its_end_is_taken_when_it_is_whole_and_the_place_after_it_is_none() {
    let scratch = Scratch::new("contract-unended");
    let (first, second) = (format!("{}\n", claude("user", "2.1.330", AT, json!("a question"))), claude("assistant", "2.1.330", AT, json!("an answer")));
    let page_of = |path: &std::path::Path, hold: bool| After::open("claude", path, 0, 0).unwrap().unwrap().page(usize::MAX, hold).unwrap();
    let path = put(&scratch.0, "a.jsonl", format!("{first}{second}").as_bytes());
    let held = page_of(&path, true);
    assert_eq!((held.said.len(), held.next, held.unfinished), (1, first.len() as u64, true));
    let taken = page_of(&path, false);
    assert_eq!((taken.said.len(), taken.said[1].0, taken.next, taken.unfinished, taken.more, taken.mark), (2, first.len() as u64, (first.len() + second.len()) as u64, false, false, 0));
    put(&scratch.0, "a.jsonl", format!("{first}{second}\n{first}").as_bytes());
    assert!(After::open("claude", &path, taken.next, 0).unwrap().is_none(), "the record went on: it is read from its start, where the line comes once");
    assert_eq!(page_of(&path, false).said.len(), 3);

    let cut = page_of(&put(&scratch.0, "b.jsonl", format!("{first}{}", &second[..20]).as_bytes()), false);
    assert_eq!((cut.said.len(), cut.next, cut.mark), (1, first.len() as u64, held.mark), "half a line says nothing, and its place is kept");
}

const THREAD: &str = "0f3a9c52-1111-4222-8333-aaaaaaaaaaaa";

#[test]
fn every_record_of_the_three_programs_is_named_once_and_no_link_nor_copy_nor_journal_is() {
    let scratch = Scratch::new("contract-every");
    let at = |rel: &str| put(&scratch.0, rel, b"");
    let main = |id: &str, path: std::path::PathBuf| Place { id: id.into(), path, sub: false, parent: None };
    let agent = |stem: &str, path: std::path::PathBuf| Place { id: format!("{ID}/{stem}"), path, sub: true, parent: Some(ID.into()) };
    // an old version of Claude put the record of a sub-agent beside the conversations, under a name that tells no conversation
    let beside = |stem: &str, path: std::path::PathBuf| Place { id: stem.into(), path, sub: true, parent: None };
    let claudes = [
        main(ID, at(&format!("projects/p/{ID}.jsonl"))),
        agent("agent-a1", at(&format!("projects/p/{ID}/subagents/agent-a1.jsonl"))),
        agent("agent-b2", at(&format!("projects/p/{ID}/subagents/workflows/wf_1/agent-b2.jsonl"))),
        main(THREAD, at(&format!("projects/q/{THREAD}.jsonl"))),
        beside("agent-c3", at("projects/p/agent-c3.jsonl")),
    ];
    for none in ["projects/p/agent-c3.jsonl.prev-1", "projects/top.jsonl", &format!("projects/p/{ID}.jsonl.prev-1"), &format!("projects/p/{ID}/subagents/workflows/wf_1/journal.jsonl"), &format!("projects/p/{ID}/subagents/agent-a1.meta.json"), &format!("projects/p/{ID}/tool-results/x.jsonl")] {
        at(none);
    }
    std::os::unix::fs::symlink(&claudes[0].path, scratch.0.join("projects/p/linked.jsonl")).unwrap();
    std::os::unix::fs::symlink(scratch.0.join("projects/q"), scratch.0.join("projects/r")).unwrap();
    assert_eq!(every("claude", &scratch.0), claudes);

    let rollout = |folder: &str, time: &str, id: &str, end: &str| at(&format!("{folder}/rollout-2026-11-{time}-{id}.jsonl{end}"));
    rollout("sessions/2026/11/01", "01T10-00-00", ID, "");
    rollout("sessions/2026/11/02", "02T10-00-00", ID, ".zst");
    let (newest, archived) = (rollout("sessions/2026/11/02", "02T10-00-00", ID, ""), rollout("archived_sessions", "01T09-00-00", THREAD, ".zst"));
    assert_eq!(every("codex", &scratch.0), [main(ID, newest), main(THREAD, archived)], "of two of one id the newest, and the plain one of that");

    let store = at(&format!("conversations/{ID}.db"));
    for none in [".db-wal", ".db.prev-1", ".db-wal.prev-1"] {
        at(&format!("conversations/{ID}{none}")); // (what the archive set aside is none either)
    }
    assert_eq!(every("agy", &scratch.0), [main(ID, store)]);
    assert_eq!((every("agy", &scratch.0.join("missing")), every("other", &scratch.0)), (vec![], vec![]));
}

#[test]
fn the_head_of_a_codex_record_tells_its_title_its_folder_and_the_thread_that_started_it() {
    let scratch = Scratch::new("contract-head-codex");
    let first = |source: serde_json::Value| json!({"type": "session_meta", "payload": {"id": ID, "cwd": "/work/proj", "source": source}}).to_string();
    let spawned = first(json!({"subagent": {"thread_spawn": {"parent_thread_id": THREAD, "depth": 1}}}));
    let talk = [message("user", "input_text", "<environment_context>x", AT), message("assistant", "output_text", "hello", AT), message("user", "input_text", "/model x\n fix   it \nnow", AT)];
    let is = |sub: bool, parent: Option<&str>| Head { sub, parent: parent.map(str::to_string), title: Some("fix it".into()), folder: Some("/work/proj".into()) };
    for (name, head_lines, want) in [
        ("cli", vec![first(json!("cli"))], is(false, None)),
        ("spawned", vec![spawned.clone()], is(true, Some(THREAD))),
        ("forked", vec![spawned.clone(), first(json!("cli"))], is(true, Some(THREAD))), // what the other thread said of itself comes with its history
        ("review", vec![first(json!({"subagent": "review"}))], is(true, None)),
        ("guard", vec![first(json!({"subagent": {"other": "guardian"}}))], is(true, None)),
    ] {
        let body: String = head_lines.iter().chain(&talk).map(|l| format!("{l}\n")).collect();
        assert_eq!(head("codex", &put(&scratch.0, &format!("{name}.jsonl"), body.as_bytes()), &title), Some(want.clone()), "{name}");
        assert_eq!(head("codex", &put(&scratch.0, &format!("{name}.jsonl.zst"), &lico_zstd::testing::raw_frame(body.as_bytes())), &title), Some(want), "{name}, compressed");
    }
    let named = first(json!({"subagent": {"thread_spawn": {"parent_thread_id": THREAD, "agent_path": "/root/count_the_plums"}}}));
    let body: String = [&named].into_iter().chain(&talk).map(|l| format!("{l}\n")).collect();
    assert_eq!(head("codex", &put(&scratch.0, "named.jsonl", body.as_bytes()), &title), Some(Head { title: Some("count the plums".into()), ..is(true, Some(THREAD)) }), "the name of its task comes before the words it has from another thread");
    let events = format!("{}\n{}\n", first(json!("cli")), event("user_message", "said as an event", AT));
    assert_eq!(head("codex", &put(&scratch.0, "events.jsonl", events.as_bytes()), &title).unwrap().title.as_deref(), Some("said as an event"));
    let silent = head("codex", &put(&scratch.0, "silent.jsonl", format!("{spawned}\n").as_bytes()), &title).unwrap();
    assert_eq!((silent.title, silent.sub), (None, true), "nothing was said yet");
}

#[test]
fn a_sub_agent_of_claude_is_read_whole_and_has_the_title_it_was_started_with() {
    let scratch = Scratch::new("contract-head-claude");
    let beside = |kind: &str, text: &str| {
        let mut line: serde_json::Value = serde_json::from_str(&claude(kind, "2.1.330", AT, json!(text))).unwrap();
        line["isSidechain"] = json!(true);
        format!("{line}\n")
    };
    let body = [beside("user", "look for it\nin all files"), beside("assistant", "found")].concat();
    let path = put(&scratch.0, &format!("projects/p/{ID}/subagents/workflows/wf_1/agent-a1.jsonl"), body.as_bytes());
    let is = |sub: bool, title: Option<&str>| Some(Head { sub, parent: sub.then(|| ID.to_string()), title: title.map(str::to_string), folder: Some("/work/proj".into()) });
    assert_eq!(head("claude", &path, &title), is(true, Some("look for it")));
    put(&scratch.0, &format!("projects/p/{ID}/subagents/workflows/wf_1/agent-a1.meta.json"), br#"{"agentType": "x", "description": "Search the files"}"#);
    assert_eq!(head("claude", &path, &title), is(true, Some("Search the files")));
    assert_eq!(all_after("claude", &path, 0, usize::MAX).0, [(true, "look for it\nin all files".to_string()), (false, "found".to_string())]);

    let main = put(&scratch.0, &format!("projects/p/{ID}.jsonl"), body.as_bytes());
    assert_eq!(head("claude", &main, &title), is(false, None));
    assert_eq!(all_after("claude", &main, 0, usize::MAX).0, [], "in the record of the conversation such a line is not said in it");
}

#[test]
fn the_record_of_a_sub_agent_beside_the_conversations_is_read_whole_and_its_first_line_tells_for_which_it_works() {
    let scratch = Scratch::new("contract-head-beside");
    let line = |session: serde_json::Value| {
        let mut line: serde_json::Value = serde_json::from_str(&claude("user", "2.0.14", AT, json!("count the plums"))).unwrap();
        (line["isSidechain"], line["sessionId"]) = (json!(true), session);
        format!("{line}\n")
    };
    for (name, session, parent) in [("agent-1f", json!(THREAD), Some(THREAD)), ("agent-2f", json!("../x"), None), ("agent-3f", json!("agent-3f"), None), ("agent-4f", json!(null), None)] {
        // only the first line is asked
        let path = put(&scratch.0, &format!("projects/p/{name}.jsonl"), [line(session), line(json!(ID))].concat().as_bytes());
        let want = Head { sub: true, parent: parent.map(str::to_string), title: Some("count the plums".into()), folder: Some("/work/proj".into()) };
        assert_eq!(head("claude", &path, &title), Some(want), "{name}");
        assert_eq!(all_after("claude", &path, 0, usize::MAX).0.len(), 2, "{name}: what stands in it is what the sub-agent said");
    }
}

/// The page of a record from `next` on, or None when the place with that mark is not in it.
fn page_at(program: &str, path: &std::path::Path, next: u64, mark: u64) -> Option<Page> {
    After::open(program, path, next, mark).unwrap().map(|mut record| record.page(usize::MAX, true).unwrap())
}

#[test]
fn a_record_that_is_another_one_as_long_or_longer_has_the_place_but_not_the_mark_and_is_none() {
    let scratch = Scratch::new("contract-mark");
    let lines = |word: &str, count: usize| -> String { (0..count).map(|n| format!("{}\n", message("user", "input_text", &format!("{word} {n} {}", "x".repeat(400)), AT))).collect() };
    for packed in [false, true] {
        let name = if packed { "c.jsonl.zst" } else { "c.jsonl" };
        let write = |text: String| if packed { put(&scratch.0, name, &lico_zstd::testing::raw_frame(text.as_bytes())) } else { put(&scratch.0, name, text.as_bytes()) };
        let path = write(lines("one", 3));
        let read = page_at("codex", &path, 0, 0).unwrap();
        assert_ne!(read.mark, 0);
        write(lines("one", 5));
        assert_eq!(page_at("codex", &path, read.next, read.mark).unwrap().said.len(), 2, "{name}: the same record that went on");
        // the last line is of the same length and says something else within the bytes that are looked at
        write(lines("one", 5).replace(&format!("one 2 {}", "x".repeat(400)), &format!("one 2 {}y", "x".repeat(399))));
        assert!(page_at("codex", &path, read.next, read.mark).is_none(), "{name}: written anew");
        assert_eq!(page_at("codex", &path, read.next, 0).unwrap().said.len(), 2, "{name}: without a mark only the place is asked");
    }

    let store = |word: &str, steps: usize| lico_agy_store::testing::store(&(0..steps).map(|n| (if n % 2 == 0 { 14 } else { 15 }, 3, word)).collect::<Vec<_>>());
    let path = put(&scratch.0, "a.db", &store("one", 4));
    let mut record = After::open("agy", &path, 0, 0).unwrap().unwrap();
    let read = record.page(1 << 20, true).unwrap();
    assert!(read.mark != 0 && record.holds());
    put(&scratch.0, "a.db", &store("one", 6));
    assert!(record.holds());
    assert_eq!(page_at("agy", &path, read.next, read.mark).unwrap().said.len(), 2);
    put(&scratch.0, "a.db", &store("two", 6));
    assert!(!record.holds(), "a store that is kept open is asked for the same");
    assert!(page_at("agy", &path, read.next, read.mark).is_none());
    assert_eq!(page_at("agy", &path, read.next, 0).unwrap().said.len(), 2);
}

#[test]
fn the_end_of_a_plain_record_is_read_however_long_it_is() {
    let scratch = Scratch::new("contract-long");
    let path = put(&scratch.0, "a.jsonl", b"");
    let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    // a hole, which takes no room on the disk
    file.seek(SeekFrom::Start(MAX_RECORD + 100)).unwrap();
    file.write_all(format!("\n{}\n", claude("user", "2.1.330", AT, json!("the newest"))).as_bytes()).unwrap();
    assert_eq!(all_after("claude", &path, MAX_RECORD + 101, usize::MAX).0, [(true, "the newest".to_string())]);
}

#[test]
fn a_line_too_long_to_be_kept_that_is_not_ended_yet_keeps_the_place_at_its_start() {
    let scratch = Scratch::new("contract-long-unended");
    let first = format!("{}\n", claude("user", "2.1.330", AT, json!("a question")));
    // many strings, each too short to be cut
    let long = claude("assistant", "2.1.330", AT, json!((0..1300).map(|_| json!({"type": "tool_use", "input": "x".repeat(4000)})).collect::<Vec<_>>()));
    for (program, packed, last) in [("claude", false, claude("assistant", "2.1.330", AT, json!("an answer"))), ("codex", true, message("assistant", "output_text", "an answer", AT))] {
        let name = if packed { "a.jsonl.zst" } else { "a.jsonl" };
        let write = |text: &str| if packed { put(&scratch.0, name, &lico_zstd::testing::raw_frame(text.as_bytes())) } else { put(&scratch.0, name, text.as_bytes()) };
        let whole = write(&first);
        let mark = page_at(program, &whole, 0, 0).unwrap().mark;
        let path = write(&format!("{first}{long}"));
        for hold in [true, false] {
            let page = After::open(program, &path, 0, 0).unwrap().unwrap().page(usize::MAX, hold).unwrap();
            assert_eq!((page.next, page.mark, page.unfinished, page.cut, page.more), (first.len() as u64, mark, hold, !hold, false), "{name}, held: {hold}");
        }
        write(&format!("{first}{long}\n{last}\n"));
        let page = page_at(program, &path, first.len() as u64, mark).expect("the record went on from there");
        assert_eq!((page.next, page.unfinished, page.cut), ((first.len() + long.len() + last.len() + 2) as u64, false, true), "{name}: its end says that it is left out");
        assert_eq!(page.said.iter().map(|(_, one)| one.text.as_str()).collect::<Vec<_>>(), ["an answer"], "{name}: what comes after it is read");
    }
}

/// A compressed record of one line of `blocks` times 128 KiB, and `last` after it: a small file however long that is.
fn packed_long(blocks: u32, last: &str) -> Vec<u8> {
    let head = |ends: bool, kind: u32, size: u32| (size << 3 | kind << 1 | u32::from(ends)).to_le_bytes();
    let mut bytes = vec![0x28, 0xb5, 0x2f, 0xfd, 0, 0x50]; // a window of 1 MiB, and no size told
    for _ in 0..blocks {
        bytes.extend(&head(false, 1, 128 << 10)[..3]); // one byte that is repeated
        bytes.push(b'x');
    }
    bytes.extend(&head(true, 0, last.len() as u32)[..3]);
    bytes.extend(last.as_bytes());
    bytes
}

#[test]
fn a_compressed_record_is_read_on_past_the_bound_of_the_other_readers() {
    let scratch = Scratch::new("contract-long-packed");
    let last = format!("\n{}\n", message("user", "input_text", "the newest", AT));
    let path = put(&scratch.0, "c.jsonl.zst", &packed_long(16_385, &last));
    let at = 16_385 * (128 << 10) + 1;
    assert!(at > MAX_RECORD);
    let page = page_at("codex", &path, at, 0).unwrap();
    assert_eq!((page.said.len(), page.said[0].1.text.as_str(), page.next), (1, "the newest", at + last.len() as u64 - 1));
}

#[test]
fn a_long_saying_is_whole_and_a_page_says_when_a_bound_took_something_of_it() {
    let scratch = Scratch::new("contract-cut");
    let of = |bytes: usize| {
        let words = "word ".repeat(bytes / 5);
        let store = put(&scratch.0, "a.db", &lico_agy_store::testing::store(&[(14, 3, "why"), (15, 3, &words)]));
        let lines = put(&scratch.0, "a.jsonl", format!("{}\n{}\n", claude("user", "2.1.330", AT, json!("why")), claude("assistant", "2.1.330", AT, json!([{"type": "text", "text": words}]))).as_bytes());
        [("agy", store), ("claude", lines)].map(|(program, path)| {
            let page = page_at(program, &path, 0, 0).unwrap();
            (page.said.len(), page.said.get(1).is_some_and(|(_, one)| one.text.trim_end() == words.trim_end()), page.cut)
        })
    };
    assert_eq!(of(900_000), [(2, true, false); 2], "longer than the window shows of a step");
    let [agy, claude] = of(17 << 20);
    assert_eq!((agy.1, agy.2), (false, true));
    assert_eq!((claude.1, claude.2), (false, true));
}

#[test]
fn a_store_of_agy_with_very_many_steps_is_read_to_its_end() {
    let scratch = Scratch::new("contract-many");
    let path = put(&scratch.0, "a.db", &lico_agy_store::testing::store(&[(14, 3, "again"); 20_500]));
    let (said, end) = all_after("agy", &path, 0, usize::MAX);
    assert_eq!((said.len(), end.next), (20_500, 20_500));
}

#[test]
fn an_old_saying_of_agy_that_was_never_finished_holds_nothing_back() {
    let scratch = Scratch::new("contract-left");
    let store = |status: i64, words: &str| put(&scratch.0, "a.db", &lico_agy_store::testing::store(&[(14, 3, "one"), (15, status, words), (14, 3, "two"), (15, 3, "answer")]));
    let path = store(1, "half");
    let page = page_at("agy", &path, 0, 0).unwrap();
    assert_eq!((page.said.len(), page.next, page.unfinished, page.running), (4, 4, false, false));
    assert!(page_at("agy", &path, page.next, page.mark).is_some(), "as long as it is so");
    store(3, "half and the rest");
    assert!(page_at("agy", &path, page.next, page.mark).is_none(), "finished after all: read once more from the start");
}

#[test]
fn a_record_that_cannot_be_read_or_has_no_line_yet_and_a_store_of_agy_have_no_head() {
    let scratch = Scratch::new("contract-headless");
    assert_eq!(head("claude", &scratch.0.join("missing.jsonl"), &title), None);
    assert_eq!(head("claude", &put(&scratch.0, "empty.jsonl", b""), &title), None);
    assert_eq!(head("codex", &put(&scratch.0, "bad.jsonl.zst", b"not compressed"), &title), None);
    assert_eq!(head("agy", &put(&scratch.0, "a.db", PAGED), &title), None);
}
