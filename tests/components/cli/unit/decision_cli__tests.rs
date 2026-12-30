use super::*;

const AT: &str = "/work/repo";

fn list(args: &[&str]) -> Result<Value, &'static str> {
    request(args, Path::new(AT))
}

#[test]
fn a_list_or_a_get_is_about_the_project_of_the_folder_or_the_one_named() {
    assert_eq!(list(&["list"]).unwrap(), json!({"op": "decision.list", "dir": AT}));
    assert_eq!(list(&["list", "--state", "open", "--limit", "5", "--project", "ba9876543210"]).unwrap(), json!({"op": "decision.list", "state": "open", "limit": 5, "project": "ba9876543210"}));
    assert_eq!(list(&["list", "--tab", "recorded", "--cursor", "1700.42", "--limit", "20"]).unwrap(), json!({"op": "decision.list", "tab": "recorded", "cursor": "1700.42", "limit": 20, "dir": AT}));
    assert_eq!(list(&["get", "7"]).unwrap(), json!({"op": "decision.get", "card": 7, "dir": AT}));
    for bad in [&["list", "x"][..], &["list", "--limit", "x"], &["list", "--state"], &["get"], &["get", "x"], &["get", "1", "2"], &["answer", "1", "A"], &["list", "--state", "open", "--state", "done"], &[]] {
        assert_eq!(list(bad), Err("usage"), "{bad:?}");
    }
}

#[test]
fn an_answer_is_built_only_when_the_person_typed_the_card_number_again() {
    let answer = |args: &[&str], typed: &str| answer_request("answer", args, Path::new(AT), typed);
    assert_eq!(answer(&["3", "A"], "3\n").unwrap(), json!({"op": "decision.answer", "card": 3, "option": "A", "dir": AT}));
    assert_eq!(
        answer(&["3", "other", "--note", "do half", "--project", "ba9876543210"], " 3 ").unwrap(),
        json!({"op": "decision.answer", "card": 3, "option": "other", "note": "do half", "project": "ba9876543210"})
    );
    assert_eq!(answer(&["3", "A"], "4"), Err("not_confirmed"));
    assert_eq!(answer(&["3", "A"], ""), Err("not_confirmed"));
    assert_eq!(answer(&["3"], "3"), Err("usage"));
    assert_eq!(answer(&["3", "A", "B"], "3"), Err("usage"));
    assert_eq!(answer(&["x", "A"], "x"), Err("usage"), "a card is a number");
    assert_eq!(answer(&["3", "A", "--no-tell"], "3"), Err("usage"), "a first answer has no one to leave untold");
    assert_eq!((answer_target(&["3", "A", "--note", "x"]), answer_target(&["x", "A"]), answer_target(&[])), (Some(3), None, None));
}

#[test]
fn a_change_is_built_like_an_answer_and_says_untold_only_when_asked_to_and_by_typing_the_number_again() {
    let change = |args: &[&str], typed: &str| answer_request("change", args, Path::new(AT), typed);
    assert_eq!(change(&["3", "B"], "3").unwrap(), json!({"op": "decision.change", "card": 3, "option": "B", "dir": AT}), "told by default: the request says nothing");
    assert_eq!(change(&["3", "B", "--tell"], "3").unwrap(), json!({"op": "decision.change", "card": 3, "option": "B", "dir": AT}));
    assert_eq!(
        change(&["--no-tell", "3", "other", "--note", "told in the chat", "--project", "ba9876543210"], "3").unwrap(),
        json!({"op": "decision.change", "card": 3, "option": "other", "note": "told in the chat", "project": "ba9876543210", "tell": false})
    );
    assert_eq!(change(&["3", "B"], "4"), Err("not_confirmed"));
    assert_eq!(change(&["3"], "3"), Err("usage"));
    assert_eq!(answer_target(&["--no-tell", "3", "B"]), Some(3), "the flag takes no value and does not swallow the card");
}
