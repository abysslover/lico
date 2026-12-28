//! A conversation that began outside Lico goes on in a new session of another program, from the files its own program left in the home of the person.

use lico_stage::flows::{host_of_three, verdict};
use lico_stage::{http, seeds, Folder};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use crate::talks::common::{code_in, mode, path, place, printed, read_the_file, refused_at_both_doors, text, three_with_http, valid};

const CLAUDE: &str = "4e1b7d2a-0000-4000-8000-00000000c1a0";
const CODEX: &str = "5f2c8e3b-0000-4000-8000-00000000c0de";
const AGY: &str = "6a3d9f4c-0000-4000-8000-0000000000a9";
const PACKED: &str = "8b5e1a6d-0000-4000-8000-00000000pack";
const REAL: &str = "0f3a9c52-1111-4222-8333-444455556666";
const NEEDS_WORDS: &str = "7a4e0a5d-0000-4000-8000-00000000zst0";
/// A frame of zstd whose header asks for a dictionary (7).
const WITH_A_DICTIONARY: [u8; 10] = [0x28, 0xB5, 0x2F, 0xFD, 0x21, 0x07, 0x00, 0x01, 0x00, 0x00];
const AT: u64 = 1_793_527_200;

/// A file that the product's own parts are measured with.
fn fixture(part: &str) -> Vec<u8> {
    let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components").join(part);
    std::fs::read(&at).unwrap_or_else(|cause| panic!("{}: {cause}", at.display()))
}

fn of_claude(cwd: &Path, version: &str) -> [Value; 3] {
    [
        json!({"type": "user", "version": version, "timestamp": "2026-11-01T10:00:00Z", "cwd": cwd, "sessionId": CLAUDE, "message": {"role": "user", "content": "fix the old build"}}),
        json!({"type": "assistant", "version": version, "timestamp": "2026-11-01T10:00:05Z",
            "message": {"role": "assistant", "content": [{"type": "text", "text": "I looked at the old build."}]}}),
        json!({"type": "ai-title", "aiTitle": "Old build talk"}),
    ]
}

fn of_codex(cwd: &Path, id: &str) -> [Value; 3] {
    let said = |second: u32, role: &str, kind: &str, text: &str| {
        json!({"timestamp": format!("2026-11-01T10:00:{second:02}Z"), "type": "response_item",
            "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}})
    };
    [
        json!({"timestamp": "2026-11-01T10:00:00Z", "type": "session_meta", "payload": {"id": id, "cli_version": "0.167.0", "cwd": cwd, "originator": "codex-tui"}}),
        said(1, "user", "input_text", "fix the old build"),
        said(9, "assistant", "output_text", "I looked at the old build."),
    ]
}

/// Where Codex puts a record it has compressed.
fn packed_place(home: &Path, day: &str, id: &str) -> PathBuf {
    seeds::codex_place(&home.join(".codex"), day, id).with_extension("jsonl.zst")
}

/// What the three programs left in the home of the person, all of it in one folder of theirs, which is returned.
fn left_behind(folder: &Folder) -> PathBuf {
    let (cwd, home) = (place(folder, "work"), folder.join("home"));
    let claude = |id: &str| seeds::claude_place(&home.join(".claude"), "-work-old", id);
    seeds::record(&claude(CLAUDE), &of_claude(&cwd, "2.1.330"), AT);
    seeds::record(&claude("aaaa-version"), &of_claude(&cwd, "2.1.999"), AT);
    seeds::record(&claude("aaaa-silent"), &[json!({"type": "ai-title", "aiTitle": "nothing said"})], AT);
    seeds::record(&seeds::codex_place(&home.join(".codex"), "2026-11-01", CODEX), &of_codex(&cwd, CODEX), AT);
    seeds::file(&packed_place(&home, "2026-11-01", NEEDS_WORDS), &WITH_A_DICTIONARY, AT);
    let packed: String = of_codex(&cwd, PACKED).iter().map(|line| format!("{line}\n")).collect();
    seeds::file(&packed_place(&home, "2026-09-01", PACKED), &seeds::zstd_frames(packed.as_bytes(), 200), AT);
    seeds::file(&packed_place(&home, "2026-11-01", REAL), &fixture("zstd/fixtures/codex_400.zst"), AT);
    seeds::file(&seeds::agy_place(&home, AGY), &fixture("agy-store/fixtures/measured.db"), AT);
    cwd
}

fn goes_on(program: &str, id: &str, kind: &str) -> Value {
    json!({"op": "session.continue", "conversation": {"program": program, "id": id}, "kind": kind})
}

#[test]
fn a_conversation_of_each_program_goes_on_in_each_other_program_with_its_name_its_folder_and_all_that_was_said() {
    let folder = Folder::new();
    let cwd = left_behind(&folder);
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    for (source, number, name, asked, answered) in [
        ("claude", CLAUDE, "Old build talk", ">> fix the old build", "I looked at the old build."),
        ("codex", CODEX, "fix the old build", ">> fix the old build", "I looked at the old build."),
        ("agy", AGY, "first question", ">> first question", "second answer"),
    ] {
        for target in ["claude", "codex", "agy"].into_iter().filter(|kind| *kind != source) {
            let reply = valid(&mut conn, goes_on(source, number, target));
            let said = json!([reply["outside"], reply["from"], reply["kind"], reply["pending"], reply["again"], reply["left_out"]]);
            assert_eq!(said, json!([true, number, target, true, false, 0]), "{source} in {target}");
            assert!(reply["records"].as_i64().unwrap() >= 2, "{reply}");
            let file = Path::new(text(&reply["path"]));
            assert!(file.is_file() && mode(file) == 0o600 && file.starts_with(folder.path()), "{}", file.display());
            let whole = std::fs::read_to_string(file).unwrap();
            assert!(whole.starts_with("# Conversation record, read by Lico from the program's own files\n"), "{whole}");
            for part in [name, asked, answered] {
                assert!(whole.contains(part), "{source}: {part} in {whole}");
            }
            let new = text(&reply["session"]);
            read_the_file(&run.log, new, &code_in(&whole), &["This is a continuation of the conversation", "held outside Lico"]);
            let entry = conn.session(new);
            assert_eq!((&entry["provider"], &entry["name"]), (&json!(target), &json!(name)));
            if source != "agy" {
                assert_eq!(entry["cwd"], path(&cwd), "{source} in {target}"); // agy writes no folder in its store
            }
        }
    }
}

#[test]
fn a_record_that_codex_compressed_goes_on_whole_whoever_made_its_frames() {
    let folder = Folder::new();
    left_behind(&folder);
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    let mut whole = |id: &str| {
        let reply = valid(&mut conn, goes_on("codex", id, "claude"));
        assert!(reply["outside"] == true && reply["records"].as_i64().unwrap() >= 2 && reply["left_out"] == 0, "{reply}");
        assert_eq!(verdict(&run.log, text(&reply["session"])), ["[continued yes]"]);
        std::fs::read_to_string(text(&reply["path"])).unwrap()
    };
    let small = whole(PACKED);
    assert!(small.contains(">> fix the old build") && small.contains("I looked at the old build."), "{small}");
    // 800 sayings that the real program compressed, with the checksum
    let large = whole(REAL);
    assert!(large.contains(">> question number 0 about the old build") && large.contains("answer number 399 about the old build"));
    assert_eq!(large.matches(">> question number ").count(), 400);
}

#[test]
fn a_conversation_that_cannot_be_read_is_refused_by_name_at_every_door_and_no_session_is_made() {
    let folder = Folder::new();
    left_behind(&folder);
    let (run, token) = three_with_http(&folder);
    let mut conn = run.conn();
    for (program, id, kind, more, word) in [
        ("claude", "aaaa-9", "codex", json!({}), "record_not_found"),
        ("claude", "aaaa-version", "codex", json!({}), "unknown_record_version"),
        ("claude", "aaaa-silent", "codex", json!({}), "no_conversation_yet"),
        ("codex", NEEDS_WORDS, "claude", json!({}), "record_compressed"),
        ("claude", CLAUDE, "claude", json!({}), "bad_request"), // its own program
        ("claude", CLAUDE, "codex", json!({"conversation": {"account": "anobody"}}), "unknown_account"),
        ("claude", "../x", "codex", json!({}), "bad_request"),
        ("claude", CLAUDE, "codex", json!({"conversation": {"folder": "work"}}), "bad_request"),
        ("claude", CLAUDE, "codex", json!({"session": "s0000000000000000"}), "bad_request"),
        ("claude", CLAUDE, "codex", json!({"again": "s0000000000000000"}), "bad_request"),
    ] {
        let mut request = goes_on(program, id, kind);
        for (key, value) in more.as_object().unwrap() {
            match value.as_object() {
                Some(inner) => request[key].as_object_mut().unwrap().extend(inner.clone()),
                None => request[key] = value.clone(),
            }
        }
        refused_at_both_doors(&mut conn, &run, &token, &request, word);
    }
    refused_at_both_doors(&mut conn, &run, &token, &json!({"op": "session.continue", "kind": "codex"}), "bad_request");
    assert_eq!(conn.ok(json!({"op": "session.list"}))["sessions"], json!([]), "a refused request makes no session");
    let refused = run.cli(&["session", "continue", "--conversation", "claude:aaaa-version", "codex"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stdout).contains("unknown_record_version"), "{refused:?}");
    for unknown in [&["--conversation"][..], &["--conversation", "claude:x"], &["--conversation", "claude", "codex"], &["--conversation", "claude:x", "codex", "--again", "s1"]] {
        assert_eq!(run.cli(&[&["session", "continue"], unknown].concat()).status.code(), Some(1), "{unknown:?}");
    }
    let (status, made) = http::api(run.http_port.unwrap(), &token, "POST", "/v1", Some(goes_on("codex", CODEX, "agy")));
    assert_eq!(json!([status, made["ok"], made["outside"], made["from"], made["kind"]]), json!([200, 1, true, CODEX, "agy"]));
    let made = printed(&run, &["session", "continue", "--conversation", &format!("claude:{CLAUDE}"), "agy", "--name", "Chosen name"]);
    assert_eq!(json!([made["ok"], made["outside"], made["kind"]]), json!([1, true, "agy"]));
    assert_eq!(conn.session(text(&made["session"]))["name"], "Chosen name");
}
