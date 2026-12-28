//! The contract of `lico-records` (SPEC.md), through the public names only: a past conversation of each program read from its own record, what is refused by name, the sayings as the lines of a
//! session's record, the pieces of a long record, the deadline of a read and the table of measured versions. The records are written here, small and invented; no file of the owner's is read.

use std::time::{Duration, Instant};

use lico_agy_store::testing::{LAYOUT, MEASURED};
use lico_records::testing::{claude, message, meta, put, said, Scratch, ID};
use lico_records::{piece, pieces, read, read_codex_bounded, to_records, until, versions, Found, Refusal, Said, MAX_RECORD, PIECE_BYTES, PROGRAMS};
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
    std::os::unix::fs::symlink(&real, linked.0.join(format!("projects/-work-proj/{ID}.jsonl"))).unwrap();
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
