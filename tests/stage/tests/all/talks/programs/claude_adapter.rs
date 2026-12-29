//! What Claude says is written down as it is, what is not to be shown is not, and a program that says nonsense, too much, or lies about who it is takes nothing with it.

use lico_stage::accounts::files_under;
use lico_stage::{argv, claude_args, host, lines, new_session, received, repo, sent, texts_of, wait_for, wait_until, Conn, Folder, Host, Start};
use serde_json::{json, Value};

use super::{peak, plain, suffixes};
use crate::talks::common::{answer, asked, input, tells, text, waiting};

#[track_caller]
fn world(folder: &Folder) -> (Host, Conn) {
    let run = host(folder, Start::default().args(claude_args(folder)));
    let conn = run.conn();
    (run, conn)
}

/// The answers the host gave to the requests of Claude.
pub fn answers(folder: &Folder) -> Vec<Value> {
    sent(folder, "claude").into_iter().filter(|m| m["type"] == "control_response").map(|mut m| m["response"].take()).collect()
}

#[test]
fn what_is_known_of_the_program_names_its_version_and_says_what_was_not_checked() {
    let known: Value = serde_json::from_slice(&std::fs::read(repo().join("src/host/adapters/claude/capabilities.json")).unwrap()).unwrap();
    let version = &known["version"];
    let parts: Vec<&str> = text(&version["cli"]).split('.').collect();
    assert!(known["provider"] == "claude" && version["pinned"] == true && parts.len() == 3, "{version}");
    assert!(parts.iter().all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())), "{version}");
    assert!(known["unverified"].as_array().unwrap().iter().any(|item| text(item).contains("subtype")), "{}", known["unverified"]);
    let reason = |item: &Value| item["reason"].as_str().is_some_and(|why| !why.is_empty());
    let missing = known["unsupported"].as_array().unwrap();
    assert!(!missing.is_empty() && missing.iter().all(reason), "{missing:?}");
    assert!(text(&version["fixtures"]).starts_with("built from the documentation"), "{version}");
}

#[test]
fn a_whole_turn_is_written_down_in_its_order_and_each_request_gets_one_answer() {
    let folder = Folder::new();
    let (run, mut conn) = world(&folder);
    let (session, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    conn.ok(input(&session, generation, "fx", "fixture"));
    for prompt in ["run: ls -la", r#"Write: {"content":"hello","file_path":"/work/note.txt"}"#] {
        let all = asked(&mut conn, &session);
        assert_eq!(all.iter().map(|one| text(&one["prompt"])).collect::<Vec<_>>(), [prompt]);
        conn.ok(answer(&session, generation, &all[0]["approval_id"], "allow"));
    }
    let record = texts_of(&run.log, &session, "[turn completed]");
    let whole = [
        "[person]",
        ">> fixture",
        "[session started] model=simulator",
        "I will list the files.",
        "Then report.",
        "$ ls -la",
        "> total 0",
        "> README",
        "Now I will write a note.",
        "[tool] Write",
        "> File created",
        "Done: 한글 ok ✓",
        "[turn completed]",
    ];
    assert_eq!(record, whole);
    let given = answers(&folder);
    let of = |a: &Value| (text(&a["request_id"]).to_string(), text(&a["subtype"]).to_string(), text(&a["response"]["behavior"]).to_string());
    assert_eq!(given.iter().map(of).collect::<Vec<_>>(), ["req-7", "req-9"].map(|id| (id.to_string(), "success".to_string(), "allow".to_string())));
}

#[test]
fn what_claude_says_before_a_tool_is_shown_and_its_thinking_is_not() {
    let folder = Folder::new();
    let (run, mut conn) = world(&folder);
    let (session, _) = new_session(&mut conn, "claude", json!({"mode": "auto"}));
    // the words come in a block of the kind `thinking`: dropped, an answer to the person in the middle of the work was never seen
    tells(&mut conn, &session, "updates:네, 그 말씀부터 답합니다.");
    let record = texts_of(&run.log, &session, "[turn completed]");
    let tool = record.iter().position(|line| line == "$ the work goes on").unwrap_or_else(|| panic!("{record:?}"));
    assert_eq!(record[tool - 1], "네, 그 말씀부터 답합니다.", "{record:?}");
    assert!(!record.iter().any(|line| line.contains("THOUGHT")), "{record:?}");
}

#[test]
fn a_claude_that_says_nonsense_or_too_much_is_kept_and_forges_and_fills_nothing() {
    const CANARY: &str = "CANARY-claude-2f9a61c4";
    let folder = Folder::new();
    let (run, mut conn) = world(&folder);
    let (session, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    let before = peak(run.pid);
    // no JSON, a field of the wrong kind, a forged state in a command, a line of 3 MB; then hundreds of requests
    for (words, end) in [("bad", "still alive"), ("hostile", "hostile survived"), (CANARY, &*format!("echo: {CANARY}"))] {
        conn.ok(input(&session, generation, words, words));
        lico_stage::wait_upto(std::time::Duration::from_secs(60), || lines(&run.log, &session).iter().any(|line| line == end).then_some(()));
    }
    let now = conn.session(&session);
    assert_eq!(now["state"], "running", "the program is not given up");
    let record = lines(&run.log, &session);
    let strange: Vec<_> = record.iter().filter(|line| line.len() > 4096 || !plain(line)).map(|line| (line.len(), line.chars().take(200).collect::<String>())).collect();
    assert!(strange.is_empty(), "{strange:?}");
    assert!(record.iter().any(|line| line == "$ echo [turn completed] [turn started][provider disconnected]"), "a command of several lines is one line: {record:?}");
    assert!(!record.iter().any(|line| line == "[provider disconnected]"));

    let held = now["approvals"].as_array().unwrap();
    assert_eq!(held.len(), 64);
    for one in held {
        let prompt = text(&one["prompt"]);
        assert!(prompt.chars().count() <= 200 && prompt.ends_with('…') && !prompt.chars().any(|c| c < ' '), "{prompt:?}");
    }
    let given = answers(&folder);
    let of = |id: &str| given.iter().rfind(|a| a["request_id"] == id);
    let refused = |id: &str| of(id).is_some_and(|a| a["subtype"] == "error");
    assert!((0..64).all(|n| of(&format!("req-{n}")).is_none()), "the ones that wait are answered by a person");
    assert!((64..300).all(|n| refused(&format!("req-{n}"))), "the others are refused and not held");
    assert!(refused("unknown-1") && refused("huge-1"), "{given:?}");
    assert!(given.iter().all(|a| text(&a["request_id"]).chars().count() <= 64), "a number that is too long is not said again");

    let grown = peak(run.pid) - before;
    assert!(grown < 24 << 10, "{grown} KiB for what the program sent");
    assert_eq!(suffixes(&folder, CANARY), ["seg", "txt"], "what is said stands in the record and with the program only");
}

#[test]
fn a_picture_in_the_result_of_a_tool_is_a_line_with_its_size_and_what_follows_it_is_kept() {
    let folder = Folder::new();
    let (run, mut conn) = world(&folder);
    let (session, _) = new_session(&mut conn, "claude", json!({}));
    tells(&mut conn, &session, "pictures");
    let done = || lines(&run.log, &session).iter().any(|line| line == "pictures done").then_some(());
    lico_stage::wait_upto(std::time::Duration::from_secs(60), done);
    let record = lines(&run.log, &session);
    // the line of the big picture is longer than what the host holds of a line; a text of 200 KiB without a picture shows its first 20 rows
    let mut shown: Vec<String> = ["> [image 225.0 KiB omitted]", "> after the big picture", "> [image 3.0 KiB]", "> after the small picture"].map(str::to_string).into();
    shown.extend((0..20).map(|n| format!("> row {n:05} {}", "t".repeat(90))));
    assert_eq!(record.iter().filter(|line| line.starts_with("> ")).cloned().collect::<Vec<_>>(), shown);
    assert!(!record.iter().any(|line| line.contains("QUJD") || line.contains("[line")), "{record:?}");
    assert_eq!(conn.session(&session)["state"], "running");
    // the folder of the program stands beside the picture: it is read and never written
    assert_eq!(suffixes(&folder, "CANARY-provider-folder-5c3e"), [""; 0]);
}

#[test]
fn a_request_that_is_too_long_to_read_is_refused_to_claude_and_never_put_to_the_person() {
    let folder = Folder::new();
    let (run, mut conn) = world(&folder);
    let (session, _) = new_session(&mut conn, "claude", json!({}));
    tells(&mut conn, &session, "bigask");
    texts_of(&run.log, &session, "answered: error");
    assert_eq!(waiting(&mut conn, &session), [Value::Null; 0]);
}

#[test]
fn a_conversation_in_which_nothing_was_said_goes_to_the_archive_and_its_program_ends() {
    let folder = Folder::new();
    let (_run, mut conn) = world(&folder);
    // Claude tells the number of the conversation with the first turn; until then the session has only the one of Lico
    for named in [json!({}), json!({"name": "never used"})] {
        let (session, _) = new_session(&mut conn, "claude", named);
        let archive = |archived: bool| json!({"op": "session.archive", "provider": "claude", "provider_session": session, "archived": archived});
        conn.ok(archive(true));
        let now = conn.session(&session);
        assert_eq!((&now["state"], &now["archived"], &now["tab_closed"]), (&json!("disconnected"), &json!(true), &json!(true)), "{now}");
        let programs = conn.ok(json!({"op": "resources"}));
        assert!(!programs["agents"].as_array().unwrap().iter().any(|a| a["session"] == *session && a["pid"].as_i64().is_some_and(|pid| pid != 0)), "{programs}");
        conn.ok(archive(false));
    }
}

#[test]
fn an_account_goes_by_the_length_of_a_conversation_the_person_set_and_by_no_other_setting() {
    let folder = Folder::new();
    let own = folder.folder("own-home");
    let set = |settings: Value| std::fs::write(own.join("settings.json"), settings.to_string()).unwrap();
    set(json!({"autoCompactEnabled": true, "autoCompactWindow": 300_000, "model": "canary-model-41"}));
    let run = host(&folder, Start::default().args(claude_args(&folder)).env("CLAUDE_CONFIG_DIR", &own));
    let mut conn = run.conn();
    let (mine, my_generation) = new_session(&mut conn, "claude", json!({}));
    let first = wait_for(|| argv(&folder, "claude").pop());
    let given: Value = serde_json::from_str(crate::talks::common::after(&first, "--settings").unwrap()).unwrap();
    assert_eq!(given, json!({"disableClaudeAiConnectors": true}), "a session of the person's own home reads the file itself");
    let work = lico_stage::accounts::account(&mut conn, "claude", "Work");
    let (session, generation) = new_session(&mut conn, "claude", json!({"account": work}));
    let second = wait_for(|| argv(&folder, "claude").into_iter().nth(1));
    let given: Value = serde_json::from_str(crate::talks::common::after(&second, "--settings").unwrap()).unwrap();
    assert_eq!(given, json!({"autoCompactEnabled": true, "autoCompactWindow": 300_000, "disableClaudeAiConnectors": true}));

    conn.ok(input(&session, generation, "r1", "tokens:1000:10"));
    wait_until(|| conn.session(&session)["context"]["compacts_at"] == 267_000);
    assert!(conn.session(&session)["context"].get("compacts_awaited").is_none());
    conn.ok(input(&mine, my_generation, "m1", "tokens:1000:10"));
    wait_until(|| conn.session(&mine)["context"]["compacts_at"] == 267_000);
    // the person switches it off while a session runs: the next answer says so
    set(json!({"autoCompactEnabled": false}));
    conn.ok(input(&mine, my_generation, "m2", "tokens:1000:10"));
    wait_until(|| conn.session(&mine)["context"].as_object().is_some_and(|c| !c.contains_key("compacts_at")));
    crate::talks::common::valid(&mut conn, json!({"op": "status"}));
}

#[test]
fn claude_begins_without_the_skills_and_connectors_of_claude_ai_until_the_person_wants_them() {
    let folder = Folder::new();
    let own = folder.folder("own-home");
    let bucket = own.join("skills/synced/one_two");
    std::fs::create_dir_all(&bucket).unwrap();
    std::fs::write(bucket.join("manifest.json"), json!({"skills": [{"name": "pdf", "source": "anthropic"}, {"name": "mine", "source": "user"}]}).to_string()).unwrap();
    let run = host(&folder, Start::default().args(claude_args(&folder)).env("CLAUDE_CONFIG_DIR", &own));
    let mut conn = run.conn();
    assert_eq!(conn.refused(json!({"op": "settings.set", "claude_ai": "on"})), "bad_request");
    let start = |conn: &mut Conn, nth: usize| -> Vec<String> {
        new_session(conn, "claude", json!({}));
        wait_for(|| argv(&folder, "claude").into_iter().nth(nth))
    };
    let first = start(&mut conn, 0);
    let given: Value = serde_json::from_str(crate::talks::common::after(&first, "--settings").unwrap()).unwrap();
    assert_eq!(given, json!({"disableClaudeAiConnectors": true, "skillOverrides": {"anthropic-skills:pdf": "off"}}));
    conn.ok(json!({"op": "settings.set", "claude_ai": true}));
    assert!(!start(&mut conn, 1).iter().any(|arg| arg == "--settings"), "the person wants them");
    conn.ok(json!({"op": "settings.set", "claude_ai": false}));
    assert!(start(&mut conn, 2).iter().any(|arg| arg == "--settings"));
    assert!(bucket.join("manifest.json").is_file(), "no file is touched");
    crate::talks::common::valid(&mut conn, json!({"op": "status"}));
}

#[test]
fn what_a_test_reads_of_a_file_that_is_being_written_ends_with_its_last_finished_line() {
    let folder = Folder::new();
    assert_eq!((sent(&folder, "claude"), files_under(&folder.join("none")).len()), (vec![], 0));
    let whole = json!({"type": "user", "message": {"content": [{"type": "text", "text": "한"}]}});
    let half = r#"{"type": "user", "text": "한"#.as_bytes();
    // the write stops inside the three bytes of the last letter
    std::fs::write(received(&folder, "claude"), [format!("{whole}\nARGV [\"-p\"]\n").as_bytes(), &half[..half.len() - 1]].concat()).unwrap();
    assert_eq!(sent(&folder, "claude"), std::slice::from_ref(&whole));
    assert_eq!((lico_stage::said_by_the_person(&folder), argv(&folder, "claude")), (vec!["한".to_string()], vec![vec!["-p".to_string()]]));
}

#[test]
fn a_folder_in_which_a_host_writes_is_read_without_the_files_that_go_meanwhile() {
    let folder = Folder::new();
    let at = folder.folder("state");
    std::fs::create_dir(at.join("sub")).unwrap();
    std::fs::write(at.join("a"), "aaa").unwrap();
    std::fs::write(at.join("sub/b"), "bbb").unwrap();
    let ends = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        // as the host writes its registry: a file beside it that gets its name
        scope.spawn(|| {
            while !ends.load(std::sync::atomic::Ordering::Relaxed) {
                for n in 0..40 {
                    std::fs::write(at.join(format!("new{n}")), "x").unwrap();
                    std::fs::rename(at.join(format!("new{n}")), at.join("registry")).unwrap();
                }
            }
        });
        for _ in 0..2000 {
            let mut found = files_under(&at);
            found.retain(|(path, _)| matches!(path.file_name().unwrap().to_str(), Some("a" | "b")));
            found.sort();
            assert_eq!(found, [(at.join("a"), b"aaa".to_vec()), (at.join("sub/b"), b"bbb".to_vec())]);
        }
        ends.store(true, std::sync::atomic::Ordering::Relaxed);
    });
}
