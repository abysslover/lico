//! What a program says and the lines the host makes of it: the reference of the stage (`lico_stage::reference`), which is written apart from the host, held to the tables written by hand, and the host
//! held to the reference.

use lico_stage::flows::says;
use lico_stage::reference::{agent_record, agy, claude, codex, Mapped, MAX_PROMPT, MAX_RECORD, MAX_SAID};
use lico_stage::{host, lines, new_session, repo, texts_of, wait_for, Folder, Programs, Start};
use serde_json::{json, Value};

const TABLE: &str = include_str!("../../../../fixtures/provider_text.json");

fn whole(text: &Value) -> String {
    let made = || text["prefix"].as_str().unwrap().to_string() + &text["unit"].as_str().unwrap().repeat(text["times"].as_u64().unwrap() as usize);
    text.as_str().map_or_else(made, str::to_string)
}

/// The lines of the table and the record of each.
fn table(part: &str) -> (Vec<String>, Vec<String>) {
    let table: Value = serde_json::from_str(TABLE).unwrap();
    table[part].as_array().unwrap().iter().map(|row| (whole(&row["line"]), whole(&row["record"]))).unzip()
}

fn recorded(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(repo().join("tests/fixtures").join(name)).unwrap()).unwrap()
}

fn steps(name: &str) -> Vec<Value> {
    recorded(name).as_array().unwrap().clone()
}

fn server(method: &str, params: Value) -> Value {
    json!({"dir": "server", "msg": {"method": method, "params": params}})
}

/// The lines of an item of Codex that comes in these pieces.
fn of_codex(pieces: &[String], command: bool) -> Vec<String> {
    let (kind, method) = if command { ("commandExecution", "item/commandExecution/outputDelta") } else { ("agentMessage", "item/agentMessage/delta") };
    let mut all: Vec<Value> = pieces.iter().map(|piece| server(method, json!({"itemId": "i1", "delta": piece}))).collect();
    all.push(server("item/completed", json!({"item": {"id": "i1", "type": kind, "exitCode": 0}})));
    codex::map(&all).records
}

fn of_claude(texts: &[String]) -> Vec<String> {
    let blocks: Vec<Value> = texts.iter().map(|text| json!({"type": "text", "text": text})).collect();
    claude::map(&[json!({"type": "assistant", "message": {"content": blocks}})]).records
}

fn of_agy(pieces: &[String]) -> Vec<String> {
    let step = |text: &String| said_by_agy(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}));
    agy::map(&pieces.iter().map(step).collect::<Vec<_>>()).records
}

fn by_agy(message: Value) -> Value {
    json!({"dir": "agent", "msg": message})
}

fn said_by_agy(update: Value) -> Value {
    by_agy(json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s", "update": update}}))
}

fn asked_of_agy(id: u64, method: &str) -> Value {
    json!({"dir": "host", "msg": {"id": id, "method": method}})
}

#[test]
fn the_table_of_lines_is_ascii_and_has_every_kind_of_line_and_character_it_is_there_for() {
    assert!(TABLE.is_ascii(), "the characters are written as escapes");
    let (said, records) = table("rows");
    let tagged: Vec<&String> = said.iter().zip(&records).filter(|(line, record)| record.starts_with("[agent] ") && !line.starts_with("[agent] ")).map(|(line, _)| line).collect();
    assert!(tagged.len() >= 40, "{}", tagged.len());
    assert!(tagged.iter().any(|line| line.contains("[log recovered:")) && tagged.iter().any(|line| *line == "> > x") && said.iter().any(|line| line == "a>> x"));
    assert!(['\u{200c}', '\u{200d}'].iter().all(|c| records.iter().any(|record| record.contains(*c))), "the two stay in a record");
    for c in "\0\u{7f}\u{85}\u{61c}\u{200b}\u{200e}\u{2028}\u{202e}\u{2060}\u{2064}\u{2066}\u{2069}\u{feff}\u{e0041}\u{1b}".chars() {
        assert!(said.iter().any(|line| line.contains(c)), "no line with {c:?}");
    }
}

#[test]
fn the_reference_makes_the_records_of_the_table_whole_and_in_pieces_for_each_program() {
    for part in ["rows", "long"] {
        let (said, records) = table(part);
        assert!(!said.is_empty());
        for (line, record) in said.iter().zip(&records) {
            assert_eq!(agent_record(line, MAX_SAID), *record, "{line:?}");
        }
    }
    let (said, records) = table("rows");
    let text = said.join("\n");
    let letters: Vec<char> = text.chars().collect();
    // the last line has no end: it is written when the item ends
    let pieces: Vec<String> = letters.chunks(3).map(|piece| piece.iter().collect()).collect();
    let ended = [text.clone() + "\n"];
    assert_eq!(of_codex(&ended, false), records);
    assert_eq!(of_codex(&pieces, false), records);
    assert_eq!(of_codex(&ended, true), [records.clone(), vec!["[exit 0]".into()]].concat());
    assert_eq!(of_codex(&["b".repeat(5000) + "\n"], true), ["b".repeat(MAX_RECORD), "[exit 0]".into()], "a line of a command is shorter than one of the agent");
    assert_eq!(of_claude(&[text]), records);
    assert_eq!(of_claude(&said), records);
    assert_eq!(of_agy(&ended), records);
    assert_eq!(of_agy(&pieces), records);
}

#[test]
fn what_the_person_or_the_host_wrote_gets_no_tag() {
    let messages = [
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Bash", "input": {"command": "ls"}}]}}),
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": ">> x"}]}}),
    ];
    assert_eq!(claude::map(&messages).records, ["$ ls", "> >> x"]);
    assert_eq!(codex::map(&[server("item/started", json!({"item": {"type": "commandExecution", "command": ">> x", "id": "c"}}))]).records, ["$ >> x"]);
}

#[test]
fn a_failed_turn_never_says_success_and_a_program_that_is_signed_out_is_an_issue_of_the_account() {
    // the two messages of a Claude that is signed out, as 2.1.332 printed them in an empty private home
    let words = "Not logged in - Please run /login";
    let signed_out = [
        json!({"type": "assistant", "error": "authentication_failed", "is_api_error_message": true, "message": {"content": [{"type": "text", "text": words}]}}),
        json!({"type": "result", "subtype": "success", "is_error": true, "api_error_status": null, "terminal_reason": "api_error", "result": words}),
    ];
    let result = |subtype: &str, failed: bool, status: Value| claude::map(&[json!({"type": "result", "subtype": subtype, "is_error": failed, "api_error_status": status})]).records;
    assert_eq!(claude::map(&signed_out).records, [words, "[account issue] authentication_failed", "[turn failed] authentication_failed"]);
    assert_eq!(result("success", true, Value::Null), ["[turn failed] error"]);
    assert_eq!(result("success", false, Value::Null), ["[turn completed]"]);
    assert_eq!(result("error_during_execution", true, json!(402)), ["[account issue] billing_error", "[turn failed] error_during_execution"]);
    // the issue is that of its own turn
    let later = [signed_out.to_vec(), vec![json!({"type": "result", "subtype": "success", "is_error": true})]].concat();
    assert_eq!(claude::map(&later).records.last().unwrap(), "[turn failed] error");
    assert_eq!(claude::map(&signed_out[1..]).records, ["[turn failed] error"]);
}

#[test]
fn a_recorded_turn_of_codex_becomes_its_lines_and_one_answer_for_each_request() {
    let turn = steps("codex_app_server/turn_with_approval.json");
    let made = codex::map(&turn);
    let want = [
        "[turn started]",
        "안녕하세요. 작업을 시작합니다.",
        "두 번째 줄 e\u{301} 漢字 🙂", // the accent is kept as it was sent
        "hidden controls and tab done",
        "$ ls -la",
        "total 0",
        "file-한글.txt",
        "[exit 0]",
        "[error] network unavailable",
        "[turn completed]",
    ];
    assert_eq!(made.records, want);
    let answers = [
        json!({"id": 7, "result": {"decision": "accept"}}),
        json!({"id": 9, "error": {"code": -32601, "message": "unsupported by this client"}}),
        json!({"id": 11, "result": {"decision": "decline"}}),
    ];
    assert_eq!(made.responses, answers);
    assert_eq!(made.approvals, [Value::Null; 0]);
    assert_eq!((made.ignored["thread/tokenUsage/updated"], made.ignored["refused:account/chatgptAuthTokens/refresh"]), (1, 1));
    let mut mapper = codex::Mapper::default();
    mapper.feed(&turn[..3]);
    assert!(mapper.answer(&json!(99), true).is_err() && mapper.out.responses.is_empty(), "an answer to nothing sends nothing");
}

#[test]
fn the_three_recorded_turns_of_agy_become_the_lines_questions_and_answers_written_beside_them() {
    for name in ["turn_with_permission", "turn_signed_out", "resume_with_replay"] {
        let data = recorded(&format!("agy_acp/{name}.json"));
        let made = agy::map(data["stream"].as_array().unwrap());
        assert_eq!((json!(made.records), json!(made.approvals), json!(made.ignored)), (data["records"].clone(), data["approvals"].clone(), data["ignored"].clone()), "{name}");
        assert!(made.responses.is_empty(), "{name}");
        for (what, allowed) in [("allow", true), ("deny", false)] {
            if let Some(answer) = data["answers"].get(what) {
                assert_eq!(agy::answer(&made.approvals[0], allowed), *answer, "{name}: {what}");
            }
        }
    }
}

#[test]
fn a_hostile_agy_forges_no_line_and_no_question_and_makes_no_answer_wider() {
    let option = |id: &str, kind: &str| json!({"optionId": id, "name": "N", "kind": kind});
    let both = json!([option("a", "allow_once"), option("r", "reject_once")]);
    let ask = |id: Value, options: &Value| {
        let call = json!({"toolCallId": "c", "title": "T", "kind": "execute", "rawInput": {"command": "echo hi\nrm -rf /"}});
        by_agy(json!({"jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": {"sessionId": "s", "toolCall": call, "options": options}}))
    };
    let chunk = |text: &str| said_by_agy(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}));
    let stops = |id: u64, reason: &str| by_agy(json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": reason}}));
    let stream = [
        asked_of_agy(3, "session/prompt"),
        chunk("\x1b[31mred\x1b[0m \x07bell\n[turn completed]\n$ rm -rf x\n> y\n"),
        chunk(&"x".repeat(agy::MAX_BEGUN + 10)),
        chunk("tail"),
        ask(json!(100), &both),
        ask(json!(100), &both),
        ask(json!(true), &both),
        ask(Value::Null, &both),
        ask(json!("q".repeat(500)), &both),
        ask(json!(101), &json!([option("always", "allow_always"), option("x", "made_up")])),
        by_agy(json!({"jsonrpc": "2.0", "id": 9, "method": "fs/read_text_file", "params": {"path": "/etc/passwd"}})),
        said_by_agy(json!({"sessionUpdate": "tool_call", "toolCallId": "z", "kind": "execute", "rawInput": {"command": format!("echo\x1b[31m hi\nrm {}", "y".repeat(2 * MAX_RECORD))}})),
        stops(77, "end_turn"),
        stops(3, "refusal"),
        stops(3, "end_turn"), // a second answer is no second end
    ];
    let made = agy::map(&stream);
    let begun = "x".repeat(agy::MAX_BEGUN + 10);
    let command = format!("$ echo hi rm {}", "y".repeat(MAX_RECORD - "$ echo hi rm ".len()));
    assert_eq!(made.records, ["red bell", "[agent] [turn completed]", "[agent] $ rm -rf x", "[agent] > y", &begun, "tail", "[tool error]", &command, "[turn failed] refusal"]);
    assert!(made.approvals.len() == 1 && made.approvals[0]["request_id"] == 100 && made.approvals[0]["prompt"] == "run: echo hi rm -rf /", "{:?}", made.approvals);
    let refused = json!({"jsonrpc": "2.0", "id": 9, "error": {"code": -32601, "message": "Method not found"}});
    assert_eq!(made.responses, [json!({"jsonrpc": "2.0", "id": 101, "result": {"outcome": {"outcome": "cancelled"}}}), refused]);
    let times = |what: &str| made.ignored[what];
    assert_eq!((times("refused:fs/read_text_file"), times("permission:bad_or_repeated_id")), (1, 3));
    assert_eq!((times("notification:session/request_permission"), times("response:unknown_request")), (1, 2));

    let ids = |options: Value| agy::options_of(&json!({"options": options})).iter().map(|one| one["optionId"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let mut many: Vec<Value> = (0..20).map(|n| option(&format!("o{n}"), "allow_once")).collect();
    many.push(option("late", "reject_once"));
    assert_eq!(ids(json!(many)), (0..agy::MAX_OPTIONS).map(|n| format!("o{n}")).collect::<Vec<_>>());
    let wrong = json!([option("a", "made_up"), {"optionId": 5, "kind": "allow_once"}, {"kind": "allow_once"}, option("", "allow_once"), option(&"q".repeat(200), "allow_once"), "x", null]);
    assert_eq!(ids(wrong), [""; 0]);
    let long = agy::prompt(&json!({"title": "t".repeat(5000)}));
    assert!(long.chars().count() == MAX_PROMPT && long.ends_with('…'), "{long}");
    assert_eq!((agy::prompt(&json!({"kind": "edit"})), agy::prompt(&Value::Null)), ("edit".into(), "tool".into()));
    let always = json!({"request_id": 5, "options": [option("al", "allow_always"), option("ra", "reject_always"), option("ro", "reject_once")]});
    assert_eq!(agy::answer(&always, true)["result"]["outcome"], json!({"outcome": "cancelled"}));
    assert_eq!(agy::answer(&always, false)["result"]["outcome"], json!({"outcome": "selected", "optionId": "ro"}));

    let tool = |n: usize| said_by_agy(json!({"sessionUpdate": "tool_call", "toolCallId": format!("t{n}"), "title": "x"}));
    let crowd = agy::map(&(0..agy::MAX_PENDING + 3).map(|n| ask(json!(n), &both)).chain((0..agy::MAX_TOOLS + 5).map(tool)).collect::<Vec<_>>());
    assert_eq!((crowd.approvals.len(), crowd.responses.len(), crowd.ignored["tool_call:too_many"]), (agy::MAX_PENDING, 3, 5));
}

#[test]
fn agy_says_that_nobody_is_signed_in_only_for_an_error_of_the_sign_in() {
    let failed = |code: i64, message: &str| agy::map(&[asked_of_agy(3, "session/prompt"), by_agy(json!({"id": 3, "error": {"code": code, "message": message}}))]).records;
    assert_eq!(failed(agy::AUTH_REQUIRED, "x"), ["[turn failed]", "[error] x", agy::SIGN_IN]);
    assert_eq!(failed(-32603, "Please Sign-In first").last().unwrap(), agy::SIGN_IN);
    assert_eq!(failed(-32603, "boom"), ["[turn failed]", "[error] boom"]);
    assert_eq!(failed(-32603, ""), ["[turn failed]", "[error] no message"]);
}

#[test]
fn every_reason_for_which_a_turn_of_agy_stops_is_said_as_its_record_says() {
    let ended = |result: Value| agy::map(&[asked_of_agy(3, "session/prompt"), by_agy(json!({"id": 3, "result": result}))]).records;
    let record: Value = serde_json::from_slice(&std::fs::read(repo().join("src/host/adapters/agy/capabilities.json")).unwrap()).unwrap();
    let reasons = record["stop_reasons"].as_object().unwrap();
    assert!(reasons.len() >= 5);
    for (reason, said) in reasons {
        assert_eq!(ended(json!({"stopReason": reason})), [said.as_str().unwrap().trim_matches('`')], "{reason}");
    }
    assert_eq!(ended(json!({"stopReason": format!("x\x1b[31m{}", "y".repeat(500))})), [format!("[turn failed] x{}", "y".repeat(agy::MAX_NAME - 1))]);
    assert_eq!(ended(json!({})), ["[turn failed] no stop reason"]);
}

/// The numbers from 1 on, a line each, and the first twenty as the record shows them.
fn too_many_lines() -> (String, Vec<String>) {
    ((1..=21).map(|n| n.to_string()).collect::<Vec<_>>().join("\n"), (1..=20).map(|n| format!("> {n}")).collect())
}

fn lines_of(parts: &[&[&str]]) -> Vec<String> {
    parts.concat().iter().map(|line| line.to_string()).collect()
}

#[test]
fn a_tool_call_of_codex_is_named_with_what_it_sends_and_the_first_line_of_its_answer() {
    let tool = |id: &str, server: &str, tool: &str, text: &str| json!({"item": {"type": "mcpToolCall", "id": id, "server": server, "tool": tool, "arguments": {"to": "abcdefghij", "text": text}}});
    let ask = |id: u64, method: &str, params: Value| json!({"dir": "server", "msg": {"id": id, "method": method, "params": params}});
    let made = codex::map(&[
        server("item/started", tool("m", "lico", "send", "\n  \nfirst\nsecond")),
        server("item/completed", json!({"item": {"type": "mcpToolCall", "id": "m", "result": {"content": [{"type": "text", "text": "sent\nnow"}]}}})),
        server("item/started", tool("n", "other", "look", "b")),
        server("item/completed", json!({"item": {"type": "mcpToolCall", "id": "n", "error": {"message": "broken"}}})),
        server("item/started", json!({"item": {"type": "fileChange", "id": "f", "changes": [{}, {}]}})),
        server("item/completed", json!({"item": {"type": "commandExecution", "id": "c"}})),
        ask(5, "item/fileChange/requestApproval", json!({"reason": "notes"})),
        ask(6, "item/commandExecution/requestApproval", json!({"command": "ls"})),
        server("serverRequest/resolved", json!({"requestId": 5})),
    ]);
    assert_eq!(made.records, ["[tool] mcp__lico__send", "> [to abcdefg] first", "> sent now", "[tool] mcp__other__look", "[tool error]", "> broken", "[patch] 2 change(s)", "[exit unknown]"]);
    assert_eq!(made.approvals, [json!({"request_id": 6, "method": "item/commandExecution/requestApproval", "prompt": "run: ls"})], "the other was answered elsewhere");
}

#[test]
fn claude_says_a_word_before_a_tool_and_its_thinking_and_what_is_too_long_are_not_shown() {
    let (text, shown) = too_many_lines();
    let made = claude::map(&[
        json!({"type": "system", "subtype": "api_retry", "error": "rate_limit"}),
        json!({"type": "system", "subtype": "api_retry", "error": "overloaded"}),
        json!({"type": "assistant", "thinking_display": "updates", "message": {"content": [{"type": "thinking", "thinking": " a word first "}, {"type": "tool_use", "name": "mcp__lico__send", "input": {"to": "peer", "text": "hello\nmore"}}]}}),
        json!({"type": "assistant", "message": {"content": [{"type": "thinking", "thinking": "not shown"}, {"type": "tool_use", "name": "Read", "input": {"file_path": "x"}}]}}),
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "is_error": true, "content": [{"type": "text", "text": text}]}]}}),
        json!({"type": "control_request", "request_id": "q", "request": {"subtype": "can_use_tool", "tool_name": "Write", "input": {"b": "2", "a": "1"}}}),
        json!({"type": "control_request", "request_id": "r", "request": {"subtype": "other"}}),
        json!({"type": "result", "subtype": "error_max_turns", "is_error": false, "errors": ["too long"]}),
    ]);
    let before = ["[account issue] rate_limit", "a word first", "[tool] mcp__lico__send", "> [to peer] hello", "[tool] Read", "[tool error]"];
    assert_eq!(made.records, [lines_of(&[&before]), shown, lines_of(&[&["[turn failed] error_max_turns", "[error] too long"]])].concat());
    assert_eq!(made.approvals, [json!({"request_id": "q", "prompt": "Write: {\"a\":\"1\",\"b\":\"2\"}"})]);
    assert_eq!(json!(made.ignored), json!({"control_request:other": 1}));
}

#[test]
fn a_tool_call_of_agy_ends_once_and_shows_twenty_lines_and_eight_changes() {
    let (text, shown) = too_many_lines();
    let mut content = vec![json!({"type": "content", "content": {"type": "text", "text": text}})];
    content.extend((0..9).map(|_| json!({"type": "diff", "path": "a.txt"})));
    let updates = [
        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "begun"}}),
        json!({"sessionUpdate": "tool_call", "toolCallId": "t", "title": "Edit notes", "kind": "edit"}),
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "in_progress"}),
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "failed", "content": content}),
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "completed", "content": content}),
        json!({"sessionUpdate": "tool_call", "toolCallId": "u", "title": " ", "kind": "fetch"}),
        json!({"sessionUpdate": "plan"}),
        json!({"sessionUpdate": "new_thing"}),
        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "image"}}),
    ];
    let made = agy::map(&updates.map(said_by_agy));
    assert_eq!(made.records, [lines_of(&[&["begun", "[tool] Edit notes", "[tool error]"]]), shown, lines_of(&[&["[patch] a.txt"; 8], &["[tool] fetch"]])].concat());
    assert_eq!(json!(made.ignored), json!({"agent_message_chunk:not_text": 1, "plan": 1, "update:new_thing": 1}));
}

/// The lines the host writes for the recorded turn of `kind`, when the person answers every question with what is given; what was asked must be what the reference says.
#[track_caller]
fn by_the_host(kind: &str, asked: &[Value], answers: &[&str]) -> Vec<String> {
    let folder = Folder::new();
    let host = host(&folder, Start::default().args(Programs::new().with(&folder, kind, &[]).args(&folder)));
    let mut conn = host.conn();
    let (session, generation) = new_session(&mut conn, kind, json!({"mode": "default"}));
    says(&mut conn, &session, generation, "fixture");
    let mut before = Value::Null;
    for (question, what) in asked.iter().zip(answers) {
        let one = wait_for(|| conn.session(&session)["approvals"].as_array().and_then(|all| all.iter().find(|a| a["approval_id"] != before).cloned()));
        assert_eq!(one["prompt"], question["prompt"]);
        conn.ok(json!({"op": "approval.answer", "session": session, "generation": generation, "approval_id": one["approval_id"], "answer": what}));
        before = one["approval_id"].clone();
    }
    texts_of(&host.log, &session, "[turn completed]");
    lines(&host.log, &session).into_iter().filter(|line| line != "[person]" && line != ">> fixture").collect()
}

/// What a sequence asks, also what is answered later in it.
fn questions(turn: &[Value], map: impl Fn(&[Value]) -> Mapped) -> Vec<Value> {
    turn.iter().flat_map(|step| map(std::slice::from_ref(step)).approvals).collect()
}

#[test]
fn the_host_writes_the_lines_and_asks_the_questions_of_the_reference_for_the_recorded_turn_of_each_program() {
    let turn = steps("codex_app_server/turn_with_approval.json");
    let asked = questions(&turn, |step| if step[0]["dir"] == "server" { codex::map(step) } else { Mapped::default() });
    assert_eq!(asked.len(), 2);
    let said = by_the_host("codex", &asked, &["allow", "deny"]);
    let from = said.iter().position(|line| line == "[turn started]").unwrap();
    assert_eq!(said[from..], codex::map(&turn).records);

    let messages: Vec<Value> = steps("claude_stream/turn_with_permission.json").into_iter().filter(|step| step["dir"] == "server").map(|step| step["msg"].clone()).collect();
    let made = claude::map(&messages);
    assert!(made.approvals.len() == 2 && made.ignored.is_empty(), "{made:?}");
    assert_eq!(by_the_host("claude", &made.approvals, &["allow", "allow"]), made.records);

    let turn = recorded("agy_acp/turn_with_permission.json")["stream"].as_array().unwrap().clone();
    let made = agy::map(&turn);
    assert_eq!(made.approvals.len(), 1);
    let said = by_the_host("agy", &made.approvals, &["allow"]);
    // the words may come before the line of the start
    let in_order = |all: &[String]| { let mut all = all.to_vec(); all.sort(); all };
    assert_eq!(in_order(&said), in_order(&made.records));
    assert_eq!(said.iter().filter(|line| **line != made.records[0]).collect::<Vec<_>>(), made.records[1..].iter().collect::<Vec<_>>());
}

#[test]
fn codex_reference_falls_back_to_aggregated_output_and_deduplicates_streamed_deltas() {
    let started = server("item/started", json!({"item": {"id": "c1", "type": "commandExecution", "command": "echo hi"}}));
    let agg_only = server("item/completed", json!({"item": {"id": "c1", "type": "commandExecution", "exitCode": 0, "aggregatedOutput": "line1\r\n[turn completed]\n"}}));
    assert_eq!(codex::map(&[started.clone(), agg_only]).records, ["$ echo hi", "line1", "[agent] [turn completed]", "[exit 0]"]);

    let agg_no_nl = server("item/completed", json!({"item": {"id": "c1", "type": "commandExecution", "exitCode": 2, "aggregatedOutput": "alpha\nbeta"}}));
    assert_eq!(codex::map(&[started.clone(), agg_no_nl]).records, ["$ echo hi", "alpha", "beta", "[exit 2]"]);

    let streamed = server("item/commandExecution/outputDelta", json!({"itemId": "c1", "delta": "only once\n"}));
    let done = server("item/completed", json!({"item": {"id": "c1", "type": "commandExecution", "exitCode": 0, "aggregatedOutput": "only once\n"}}));
    assert_eq!(codex::map(&[started.clone(), streamed, done.clone()]).records, ["$ echo hi", "only once", "[exit 0]"]);

    let empty_delta = server("item/commandExecution/outputDelta", json!({"itemId": "c1", "delta": ""}));
    assert_eq!(codex::map(&[started, empty_delta, done]).records, ["$ echo hi", "only once", "[exit 0]"]);
}
