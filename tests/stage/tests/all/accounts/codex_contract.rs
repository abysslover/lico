//! The record of Codex, the schema its pinned version generated and the recorded messages agree with each other and with what the host does. The installed Codex is not asked: it updates itself.

use lico_stage::flows::says;
use lico_stage::provider_record::{json_of, message_errors, problems, record_of, recorded_schema, Offered};
use lico_stage::{host, lines, new_session, repo, sent, texts_of, wait_for, wait_until, Folder, Programs, Start};
use serde_json::{json, Value};

/// The version the record and the recorded schema describe.
const PINNED: &str = "0.177.3";

fn recorded(name: &str) -> Vec<Value> {
    json_of(&repo().join("tests/fixtures/codex_app_server").join(name)).as_array().unwrap().clone()
}

#[test]
fn the_record_of_codex_and_the_recorded_schema_are_of_one_version_and_agree() {
    let (record, offered) = (record_of("codex"), Offered::of(&recorded_schema()));
    assert_eq!(problems(&record, PINNED, &offered), [""; 0]);
    assert!(record["version"]["pinned"] == true && record["version"]["cli"] == PINNED);
    let counted = &record["protocol_schema"];
    assert_eq!(counted["server_requests"], json!(offered.server_requests));
    assert_eq!([&counted["client_requests"], &counted["server_notifications"]], [&json!(offered.client_requests.len()), &json!(offered.notifications.len())]);
    let decided: Vec<&String> = record["server_requests"].as_object().unwrap().keys().collect();
    assert_eq!(decided.len(), offered.server_requests.len());
    assert!(offered.server_requests.iter().all(|method| decided.contains(&method)), "{decided:?}");
    assert!(!record["unverified"].as_array().unwrap().is_empty());
    assert!(record["unsupported"].as_array().unwrap().iter().all(|one| one["reason"].as_str().is_some_and(|reason| !reason.is_empty())));
    let handshake = recorded("handshake_unauthenticated.json");
    let account = &handshake.iter().find(|step| step["dir"] == "server" && step["msg"]["id"] == 2).unwrap()["msg"]["result"];
    let seen = &record["observed_without_credentials"]["account/read"]["requiresOpenaiAuth"];
    assert!(account.get("account").is_some_and(Value::is_null) && seen.is_boolean() && account["requiresOpenaiAuth"] == *seen, "{account}");
}

#[test]
fn a_record_that_went_stale_or_hides_a_gap_is_told() {
    let (record, offered) = (record_of("codex"), Offered::of(&recorded_schema()));
    let told = |change: &dyn Fn(&mut Value), word: &str| {
        let mut other = record.clone();
        change(&mut other);
        let found = problems(&other, PINNED, &offered);
        assert!(found.len() == 1 && found[0].contains(word), "{word}: {found:?}");
    };
    told(&|r| r["version"]["cli"] = json!("0.0.1"), "not the pinned");
    told(&|r| r["version"]["pinned"] = json!(false), "not pinned");
    told(&|r| drop(r["server_requests"].as_object_mut().unwrap().remove("item/tool/call")), "item/tool/call");
    told(&|r| r["client_requests"]["mapped"].as_array_mut().unwrap().push(json!("thread/invented")), "thread/invented");
    told(&|r| r["notifications"]["mapped"].as_array_mut().unwrap().push(json!("turn/invented")), "turn/invented");
    told(&|r| r["unverified"] = json!([]), "unverified");
    told(&|r| r["unsupported"][0]["reason"] = json!(""), "no reason");
    told(&|r| r["protocol_schema"]["sha256"]["ClientRequest.json"] = json!("0".repeat(64)), "schema differs");
    let of_another = problems(&record, "9.9.9", &offered);
    assert!(of_another.len() == 1 && of_another[0].contains("9.9.9 is not the pinned"), "{of_another:?}");
}

#[test]
fn a_recorded_turn_of_codex_is_valid_and_becomes_its_lines_and_one_answer_for_each_request() {
    let schema = recorded_schema();
    let mut seen = 0;
    for step in recorded("turn_with_approval.json").iter().filter(|step| step["dir"] == "server") {
        assert_eq!(message_errors(&schema, &step["msg"]), [""; 0], "{}", step["msg"]);
        seen += 1;
    }
    assert!(seen > 10);
    // and what is not valid is told
    let refused = |message: Value, word: &str| assert!(message_errors(&schema, &message).iter().any(|e| e.contains(word)), "{message}");
    refused(json!({"method": "item/agentMessage/delta", "params": {"threadId": "t", "turnId": "u", "itemId": "i"}}), "delta: missing");
    refused(json!({"method": "item/agentMessage/delta", "params": {"threadId": "t", "turnId": "u", "itemId": "i", "delta": 5}}), "delta: expected");
    refused(json!({"method": "turn/invented", "params": {}}), "not in");

    let folder = Folder::new();
    let host = host(&folder, Start::default().args(Programs::new().with(&folder, "codex", &[]).args(&folder)));
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "codex", json!({"mode": "default"}));
    says(&mut conn, &sid, generation, "fixture");
    let given = || sent(&folder, "codex").into_iter().filter(|m| m.get("method").is_none()).collect::<Vec<_>>();
    let mut before = Value::Null;
    for (prompt, what, answered) in [("run: ls -la", "allow", 0), ("write notes", "deny", 2)] {
        let mut waiting = || conn.session(&sid)["approvals"].as_array().cloned().unwrap_or_default();
        let one = wait_for(|| waiting().into_iter().find(|a| a["approval_id"] != before));
        assert_eq!(waiting().len(), 1);
        assert!(one["prompt"].as_str().unwrap().contains(prompt), "{one}");
        wait_until(|| given().len() == answered); // the program writes an answer down after the host has shown what comes next
        let sent_before = given();
        let mut answer = |number: Value| conn.call(json!({"op": "approval.answer", "session": sid, "generation": generation, "approval_id": number, "answer": what}));
        assert_eq!(answer(json!(one["approval_id"].as_i64().unwrap() + 99))["error"], "unknown_approval");
        assert_eq!(given(), sent_before, "a number that is made up sends nothing");
        assert_eq!(answer(one["approval_id"].clone())["ok"], 1);
        before = one["approval_id"].clone();
    }
    texts_of(&host.log, &sid, "[turn completed]");
    let said: Vec<String> = lines(&host.log, &sid).into_iter().skip_while(|line| line != "[turn started]").collect();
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
    assert_eq!(said, want);
    let answers = [
        json!({"id": 7, "result": {"decision": "accept"}}),
        json!({"id": 9, "error": {"code": -32601, "message": "unsupported by this client"}}),
        json!({"id": 11, "result": {"decision": "decline"}}),
    ];
    assert_eq!(given(), answers);
}
