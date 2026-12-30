use super::*;

#[test]
fn a_code_is_what_was_typed_without_its_ends_and_nothing_typed_is_no_code() {
    assert_eq!(code_of("abc123\n").as_deref(), Some("abc123"));
    assert_eq!(code_of("  abc#def  \r\n").as_deref(), Some("abc#def"));
    for none in ["", "\n", "   \r\n", "a\u{1b}[31mb", "a\tb", "a\u{0}b"] {
        assert_eq!(code_of(none), None, "{none:?}");
    }
}

#[test]
fn an_earlier_attempt_is_cancelled_first_and_the_wait_ends_when_it_has_ended() {
    let mut asked: Vec<String> = Vec::new();
    let mut states = vec!["code", "waiting", "cancelled"].into_iter();
    end_earlier("acc", |request| {
        asked.push(request["op"].as_str().unwrap().to_string());
        if request["op"] == "account.login.status" {
            json!({"ok": 1, "state": states.next().unwrap()})
        } else {
            json!({"ok": 1})
        }
    });
    assert_eq!(asked, ["account.login.cancel", "account.login.status", "account.login.status", "account.login.status"]);
    let mut none = Vec::new();
    end_earlier("acc", |request| {
        none.push(request["op"].as_str().unwrap().to_string());
        json!({"ok": 0, "error": "no_login", "state": null})
    });
    assert_eq!(none, ["account.login.cancel", "account.login.status"], "no attempt at all: one look and on");
}
