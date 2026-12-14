//! Public contract of `lico-calls`: transfer delivery, pending approvals, send/history tools, Call Rooms, mention routing, and continuation building.

use std::sync::Arc;

use lico_calls::call_room;
use lico_calls::calls;
use lico_calls::continuation::{build, Head, Times};
use lico_calls::history;
use lico_calls::input;
use lico_calls::mention::{parse_leading_mentions, resolve_agent_target};
use lico_calls::pending;
use lico_calls::test_support::{world, ONE, TWO};
use lico_calls::transfer::{send, By, INLINE_MAX};
use lico_calls::transfer_words::{header, id7, label};
use lico_core::session::Origin;
use serde_json::{json, Value};

#[test]
fn transfer_send_and_formatting_respect_inline_boundary_and_chain_depth() {
    assert_eq!(label(ONE, Some("writer"), None), "writer");
    assert_eq!(id7(ONE), "s012345");
    assert_eq!(header(Some(("writer", ONE)), "09:05", "text", "5 B"), "[from session 'writer' (s012345) | 09:05 | message | 5 B]");

    let w = world(&[ONE, TWO]);
    w.with(ONE, |s| s.settings.name = Some("writer".into()));
    let inline = send(&w.shared, Some(ONE), TWO, "text", "hello", By::Person).unwrap();
    assert_eq!(inline["delivery"], "inline");
    assert!(w.delivered(TWO).unwrap().ends_with("\nhello"));

    let big = "x".repeat(INLINE_MAX + 1);
    let file = send(&w.shared, Some(ONE), TWO, "lines", &big, By::Person).unwrap();
    assert_eq!(file["delivery"], "file");
    assert_eq!(w.files(TWO).len(), 1);
}

#[test]
fn calls_send_pending_approval_history_and_call_room_work_with_standalone_hooks() {
    let w = world(&[ONE, TWO]);
    w.with(ONE, |s| {
        s.provider = "claude";
        s.text_mode = true;
        s.settings.name = Some("Alpha".into());
    });
    w.with(TWO, |s| {
        s.provider = "codex";
        s.text_mode = true;
        s.settings.name = Some("Beta".into());
        s.append(b"line one".to_vec());
    });

    assert_eq!(resolve_agent_target(&w.shared, ONE, "@Beta").as_deref(), Ok(TWO));
    let (targets, body) = parse_leading_mentions(&w.shared, Some(ONE), "@Beta check status").unwrap();
    assert_eq!((targets, body), (vec![TWO.to_string()], "check status".to_string()));

    // Leading @mention routes through hooks::route_person_input and opens a Call Room.
    let gen = w.with(ONE, |s| s.generation as i64);
    let routed = input::send(&w.shared, ONE, Some(gen), "req-1", "@Beta check status", Origin::Person, None).unwrap();
    assert_eq!(routed["state"], "observed");
    assert!(w.delivered(TWO).unwrap().contains("OWNER-AUTHORIZED"));
    let list = call_room::op_list(&w.shared, false).unwrap();
    assert_eq!(list["calls"].as_array().unwrap().len(), 1);

    // Agent history tool queues a pending card and runs upon approval.
    let args = json!({"session": TWO, "last_n": 10}).as_object().unwrap().clone();
    let asked: Value = serde_json::from_str(&history::history(&w.shared, ONE, &args).unwrap()).unwrap();
    assert_eq!(asked["status"], "pending");
    let aid = asked["approval_id"].as_i64().unwrap();
    let ans = input::approval_answer(&Arc::clone(&w.shared), ONE, gen, aid, "allow", false).unwrap();
    assert_eq!(ans["outcome"], "done");
    assert!(w.delivered(ONE).unwrap().contains("line one"));
    assert_eq!(pending::kept(&w.shared, ONE, "history", TWO), false);

    // Agent send after call room authorization delivers directly.
    let sargs = json!({"to": TWO, "text": "ping"}).as_object().unwrap().clone();
    let sent: Value = serde_json::from_str(&calls::send(&w.shared, ONE, &sargs).unwrap()).unwrap();
    assert_eq!(sent["sent"], true);
}

#[test]
fn continuation_build_formats_durable_records() {
    let head = Head {
        id: ONE,
        label: "Alpha",
        provider: "claude",
        folder: Some("/work/demo"),
        oldest: 0,
        code: "c1234",
        offset: 0,
        outside: false,
    };
    let recs = [(0, b">> hello".to_vec()), (1, b"world".to_vec())];
    let built = build(&head, &recs, &Times { runs: &[(0, 1_795_000_000)], approx: &[] }, 64 * 1024);
    assert_eq!(built.shown, 2);
    assert!(built.text.contains("code: c1234"));
    assert!(built.text.contains("world"));
}
