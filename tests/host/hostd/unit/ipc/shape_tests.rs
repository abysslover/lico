//! What a request may hold (`valid_request`): the shapes that are taken and those that are not.

use serde_json::{json, Map, Value};

#[test]
fn session_close_takes_who_closed_it_and_nothing_else_new() {
    let map = |v: Value| v.as_object().cloned().unwrap();
    let ok = |v: Value| crate::ipc::valid_request("session.close", &map(v));
    assert!(ok(json!({"op": "session.close", "session": "s1", "generation": 1})));
    assert!(ok(json!({"op": "session.close", "session": "s1", "generation": 1, "by": "guard"})));
    assert!(ok(json!({"op": "session.close", "session": "s1", "generation": 1, "by": "person", "hide_tab": true})));
    assert!(!ok(json!({"op": "session.close", "session": "s1", "generation": 1, "by": "robot"})));
    assert!(!ok(json!({"op": "session.close", "session": "s1", "generation": 1, "by": 1})));
    assert!(!crate::ipc::valid_request("session.resume", &map(json!({"op": "session.resume", "session": "s1", "generation": 1, "by": "guard"}))), "only close takes it");
}

#[test]
fn the_request_takes_a_theme_of_three_words_alone_or_with_another_setting() {
    let map = |v: Value| v.as_object().cloned().unwrap();
    let ok = |value: Value| crate::ipc::valid_request("settings.set", &map(value));
    for word in ["dark", "light", "system"] {
        assert!(ok(json!({"op": "settings.set", "theme": word})), "{word}");
    }
    assert!(ok(json!({"op": "settings.set", "theme": "light", "font_px": 16})), "with another setting");
    for bad in [json!("Dark"), json!(""), json!("auto"), json!(1), json!(true), json!(null), json!(["light"])] {
        assert!(!ok(json!({"op": "settings.set", "theme": bad})), "{bad}");
    }
    assert!(!ok(json!({"op": "settings.set"})), "a request that sets nothing is still refused");
    for word in ["en", "ko"] {
        assert!(ok(json!({"op": "settings.set", "language": word})), "{word}");
    }
    for bad in [json!("fr"), json!("KO"), json!(""), json!(1), json!(null)] {
        assert!(!ok(json!({"op": "settings.set", "language": bad})), "{bad}");
    }
    for word in ["chat", "detail"] {
        assert!(ok(json!({"op": "settings.set", "chat_verbosity": word})), "{word}");
    }
    assert!(!ok(json!({"op": "settings.set", "chat_verbosity": "verbose"})));
}

#[test]
fn the_member_attachment_is_valid_on_input_and_on_no_other_op() {
    const A: &str = "0123456789abcdef0123456789abcdef.png";
    let request = |op: &str, extra: Value| -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("op".into(), json!(op));
        for (k, v) in extra.as_object().unwrap() {
            m.insert(k.clone(), v.clone());
        }
        m
    };
    let input = json!({"session": "s", "generation": 1, "request_id": "r", "text": "t"});
    let with = |name: Value| {
        let mut m = input.as_object().unwrap().clone();
        m.insert("attachment".into(), name);
        request("input", Value::Object(m))
    };
    assert!(crate::ipc::valid_request("input", &with(json!(A))));
    for bad in [json!(""), json!(&A[..35]), json!(format!("{A}x")), json!(1), json!(null), json!(["x"]), json!(A.to_uppercase()), json!(format!("../{}", &A[3..]))] {
        assert!(!crate::ipc::valid_request("input", &with(bad.clone())), "{bad}");
    }
    let mut no_text = input.as_object().unwrap().clone();
    no_text.remove("text");
    no_text.insert("attachment".into(), json!(A));
    assert!(!crate::ipc::valid_request("input", &request("input", Value::Object(no_text))), "the text stays required");
    let mut empty = input.as_object().unwrap().clone();
    empty.insert("text".into(), json!(""));
    empty.insert("attachment".into(), json!(A));
    assert!(!crate::ipc::valid_request("input", &request("input", Value::Object(empty))), "and non-empty");
    let others = [
        ("transfer.send", json!({"to": "s", "kind": "text", "text": "t"})),
        ("transfer.send", json!({"to": "s", "kind": "conversation", "from": "s"})),
        ("clipboard.write", json!({"kind": "text", "text": "t"})),
        ("clipboard.write", json!({"kind": "image", "path": "/x.png"})),
        ("input.status", json!({"session": "s", "request_id": "r"})),
        ("snapshot", json!({"session": "s"})),
        ("session.create", json!({"kind": "claude"})),
        ("session.rename", json!({"session": "s", "name": "n"})),
        ("session.place", json!({"session": "s", "before": "t"})),
        ("session.archive", json!({"provider": "claude", "provider_session": "c-1", "archived": true})),
        ("account.login.input", json!({"account": "a", "code": "c"})),
        ("approval.answer", json!({"session": "s", "generation": 1, "approval_id": 1, "answer": "allow"})),
        ("hello", json!({})),
    ];
    for (op, body) in others {
        assert!(crate::ipc::valid_request(op, &request(op, body.clone())), "{op}: the request is valid without the member");
        let mut m = request(op, body);
        m.insert("attachment".into(), json!(A));
        assert!(!crate::ipc::valid_request(op, &m), "{op} takes no attachment");
    }
    assert!(crate::ipc::valid_request("picture.slot", &request("picture.slot", json!({}))));
    assert!(crate::ipc::valid_request("picture.slot", &request("picture.slot", json!({"id": "x", "v": 1}))));
    for extra in [json!({"name": "x"}), json!({"path": "/x"}), json!({"attachment": A}), json!({"session": "s"})] {
        assert!(!crate::ipc::valid_request("picture.slot", &request("picture.slot", extra.clone())), "{extra}");
    }
    let multi = json!({"session": "s", "generation": 1, "request_id": "r", "text": "t", "attachments": [A, A]});
    assert!(crate::ipc::valid_request("input", &request("input", multi)));
    let too_many = json!({"session": "s", "generation": 1, "request_id": "r", "text": "t", "attachments": [A, A, A, A, A]});
    assert!(!crate::ipc::valid_request("input", &request("input", too_many)));
    let both = json!({"session": "s", "generation": 1, "request_id": "r", "text": "t", "attachment": A, "attachments": [A]});
    assert!(!crate::ipc::valid_request("input", &request("input", both)));
}

#[test]
fn via_telemetry_tag_is_optional_allowlisted_on_resume_and_create_only() {
    let map = |v: Value| v.as_object().cloned().unwrap();
    for tag in ["gui:card", "gui:search", "gui:ctrl_r", "gui:menu", "gui:enter", "gui:auto", "cli", "http"] {
        assert!(crate::ipc::valid_request("session.resume", &map(json!({"op": "session.resume", "session": "s1", "generation": 1, "via": tag}))), "{tag}");
        assert!(crate::ipc::valid_request("session.create", &map(json!({"op": "session.create", "kind": "claude", "resume_id": "c1", "via": tag}))), "{tag}");
    }
    assert!(crate::ipc::valid_request("session.resume", &map(json!({"op": "session.resume", "session": "s1", "generation": 1}))), "backward-compatible without via");
    for bad in [json!(""), json!("gui:secret prompt text"), json!("unknown"), json!(123), json!(null)] {
        assert!(!crate::ipc::valid_request("session.resume", &map(json!({"op": "session.resume", "session": "s1", "generation": 1, "via": bad.clone()}))), "{bad}");
        assert!(!crate::ipc::valid_request("session.create", &map(json!({"op": "session.create", "kind": "claude", "via": bad.clone()}))), "{bad}");
    }
    assert!(!crate::ipc::valid_request("session.close", &map(json!({"op": "session.close", "session": "s1", "generation": 1, "via": "cli"}))), "other ops reject via");
}

#[test]
fn session_archive_takes_optional_boolean_force_and_other_ops_reject_it() {
    let map = |v: Value| v.as_object().cloned().unwrap();
    let ok = |v: Value| crate::ipc::valid_request("session.archive", &map(v));
    assert!(ok(json!({"op": "session.archive", "provider": "agy", "provider_session": "c-1", "archived": true})));
    assert!(ok(json!({"op": "session.archive", "provider": "agy", "provider_session": "c-1", "archived": true, "force": true})));
    assert!(ok(json!({"op": "session.archive", "provider": "claude", "provider_session": "c-1", "archived": false, "force": false})));
    for bad in [json!("true"), json!(1), json!(null), json!([])] {
        assert!(!ok(json!({"op": "session.archive", "provider": "agy", "provider_session": "c-1", "archived": true, "force": bad})), "non-bool force rejected");
    }
    assert!(ok(json!({"op": "session.archive", "session": "s1", "archived": true})));
    assert!(ok(json!({"op": "session.archive", "session": "s1", "archived": true, "force": true})));
    assert!(!ok(json!({"op": "session.archive", "session": "s1", "provider": "agy", "provider_session": "c-1", "archived": true})));
    assert!(!ok(json!({"op": "session.archive", "archived": true})));
    assert!(!crate::ipc::valid_request("session.rename", &map(json!({"op": "session.rename", "session": "s1", "name": "n", "force": true}))));
    assert!(crate::ipc::valid_request("session.focus", &map(json!({"op": "session.focus", "session": "s1"}))));
    assert!(!crate::ipc::valid_request("session.focus", &map(json!({"op": "session.focus"}))));
    assert!(!crate::ipc::valid_request("session.focus", &map(json!({"op": "session.focus", "session": "s1", "extra": 1}))));
    assert!(crate::ipc::valid_request("transfer.send", &map(json!({"op": "transfer.send", "to": "s1", "kind": "conversation", "from": "s2", "full": true}))));
    assert!(!crate::ipc::valid_request("transfer.send", &map(json!({"op": "transfer.send", "to": "s1", "kind": "text", "text": "hi", "full": true}))));
    assert!(crate::ipc::valid_request("transfer.broadcast", &map(json!({"op": "transfer.broadcast", "text": "hi all"}))));
    assert!(crate::ipc::valid_request("transfer.broadcast", &map(json!({"op": "transfer.broadcast", "text": "hi", "folder_prefix": "/work", "include_disconnected": true}))));
    assert!(!crate::ipc::valid_request("transfer.broadcast", &map(json!({"op": "transfer.broadcast"}))));
    assert!(!crate::ipc::valid_request("transfer.broadcast", &map(json!({"op": "transfer.broadcast", "text": "hi", "from": "s1"}))));
    assert!(!crate::ipc::valid_request("transfer.broadcast", &map(json!({"op": "transfer.broadcast", "text": "hi", "include_disconnected": "yes"}))));
    assert!(crate::ipc::valid_request("fleet.pause", &map(json!({"op": "fleet.pause", "folder_prefix": "/work", "reason": "sync"}))));
    assert!(crate::ipc::valid_request("fleet.renew", &map(json!({"op": "fleet.renew", "batch_size": 2, "gap_ms": 1000}))));
    assert!(!crate::ipc::valid_request("fleet.renew", &map(json!({"op": "fleet.renew", "batch_size": 9}))));
    assert!(crate::ipc::valid_request("fleet.continue_stopped", &map(json!({"op": "fleet.continue_stopped", "to": "auto", "from": "claude", "batch_size": 1}))));
    assert!(!crate::ipc::valid_request("fleet.continue_stopped", &map(json!({"op": "fleet.continue_stopped", "to": "bogus"}))));
    assert!(crate::ipc::valid_request("fleet.status", &map(json!({"op": "fleet.status"}))));
    assert!(crate::ipc::valid_request("fleet.cancel", &map(json!({"op": "fleet.cancel"}))));
    assert!(!crate::ipc::valid_request("fleet.status", &map(json!({"op": "fleet.status", "extra": 1}))));
}

#[test]
fn input_source_accepts_voice_and_person_and_rejects_other_values_or_ops() {
    let map = |v: Value| v.as_object().cloned().unwrap();
    let ok = |v: Value| crate::ipc::valid_request("input", &map(v));
    assert!(ok(json!({"op": "input", "session": "s1", "generation": 1, "request_id": "r1", "text": "hello"})));
    assert!(ok(json!({"op": "input", "session": "s1", "generation": 1, "request_id": "r1", "text": "hello", "source": "person"})));
    assert!(ok(json!({"op": "input", "session": "s1", "generation": 1, "request_id": "r1", "text": "hello", "source": "voice"})));
    for bad in [json!(""), json!("Voice"), json!("mic"), json!("host"), json!(1), json!(true), json!(null), json!(["voice"])] {
        assert!(!ok(json!({"op": "input", "session": "s1", "generation": 1, "request_id": "r1", "text": "hello", "source": bad.clone()})), "{bad}");
    }
    assert!(!crate::ipc::valid_request("session.close", &map(json!({"op": "session.close", "session": "s1", "generation": 1, "source": "voice"}))));
}
