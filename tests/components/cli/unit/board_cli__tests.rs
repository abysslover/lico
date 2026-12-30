use super::*;

const AT: &str = "/work/repo";
const ID: &str = "0123456789ab";

fn board(args: &[&str]) -> Result<Value, &'static str> {
    board_request(args, Path::new(AT))
}

#[test]
fn a_project_command_names_the_folder_from_where_it_ran_unless_one_is_given() {
    let at = Path::new(AT);
    assert_eq!(project_request(&["show"], at).unwrap(), json!({"op": "project.show", "dir": AT}));
    assert_eq!(project_request(&["show", "sub"], at).unwrap(), json!({"op": "project.show", "dir": "/work/repo/sub"}));
    assert_eq!(project_request(&["move", ID, "/new/place"], at).unwrap(), json!({"op": "project.move", "project": ID, "dir": "/new/place"}));
    assert!(project_request(&["move", ID], at).is_err() && project_request(&[], at).is_err() && project_request(&["forget", ID], at).is_err());
}

#[test]
fn a_board_command_is_about_the_project_of_the_folder_or_the_one_named() {
    assert_eq!(board(&["show"]).unwrap(), json!({"op": "board.show", "dir": AT}));
    assert_eq!(board(&["check", "--project", ID]).unwrap(), json!({"op": "board.check", "project": ID}));
    assert_eq!(board(&["cards", "--state", "open", "--limit", "5", "--after", "2"]).unwrap(), json!({"op": "board.cards", "dir": AT, "state": "open", "limit": 5, "after": 2}));
    assert_eq!(board(&["search", "staging", "build", "--limit", "3"]).unwrap(), json!({"op": "board.search", "dir": AT, "query": "staging build", "limit": 3}));
    assert!(board(&["cards", "--state"]).is_err() && board(&["cards", "--limit", "x"]).is_err() && board(&["cards", "--limit", "1", "--limit", "2"]).is_err() && board(&["cards", "--weird", "1"]).is_err());
    assert!(board(&["show", "extra"]).is_err() && board(&["search"]).is_err() && board(&[]).is_err() && board(&["answer", "1"]).is_err());
}

#[test]
fn a_card_is_read_made_changed_and_withdrawn_and_a_note_is_read_and_replaced() {
    assert_eq!(board(&["card", "7"]).unwrap(), json!({"op": "board.card.get", "card": 7, "dir": AT}));
    assert_eq!(board(&["card", "put", "Which?", "--body", "b", "--options", "[\"A\",\"B\"]", "--asker", "s1"]).unwrap(), json!({"op": "board.card.put", "title": "Which?", "body": "b", "options": ["A", "B"], "asker": "s1", "dir": AT}));
    assert_eq!(board(&["card", "put", "T", "--card", "3", "--ver", "2", "--project", ID]).unwrap(), json!({"op": "board.card.put", "title": "T", "card": 3, "ver": 2, "project": ID}));
    assert_eq!(board(&["card", "withdraw", "3", "--ver", "4"]).unwrap(), json!({"op": "board.card.withdraw", "card": 3, "ver": 4, "dir": AT}));
    assert!(board(&["card", "withdraw", "3"]).is_err(), "a withdrawal names the version it read");
    assert!(board(&["card", "put", "T", "--options", "not json"]).is_err() && board(&["card", "put"]).is_err() && board(&["card", "x"]).is_err());
    assert_eq!(board(&["note", "plan"]).unwrap(), json!({"op": "board.note.get", "key": "plan", "dir": AT}));
    assert_eq!(board(&["note", "put", "plan", "text", "--ver", "2"]).unwrap(), json!({"op": "board.note.put", "key": "plan", "text": "text", "ver": 2, "dir": AT}));
}

#[test]
fn a_purge_or_an_aside_is_built_only_when_the_person_typed_the_id_and_it_names_the_id_twice() {
    assert_eq!(confirmed_request("purge", &["--project", ID], ID).unwrap(), json!({"op": "board.purge", "project": ID, "confirm": ID}));
    assert_eq!(confirmed_request("purge", &["--project", ID], &format!("{ID}\n")).unwrap()["confirm"], json!(ID), "the line the person typed ends with a newline");
    assert_eq!(confirmed_request("purge", &["--project", ID], "yes"), Err("not_confirmed"));
    assert_eq!(confirmed_request("purge", &["--project", ID], ""), Err("not_confirmed"));
    assert_eq!(confirmed_request("purge", &[], ID), Err("usage"), "a purge names its project: the folder is never taken");
    assert_eq!(confirmed_request("aside", &["--project", ID], ID).unwrap(), json!({"op": "board.aside", "project": ID, "confirm": ID}));
    assert_eq!(purge_target(&["--project", ID]), Some(ID));
}
