//! A conversation that another program has open is read only here: nothing reaches its program, the window says who holds it, and all is open again when that program is gone.

use lico_stage::{new_session, wait_for, Conn, Desk, Folder, Proc};
use serde_json::{json, Value};

use super::{keeps_open, noticed, NOTICED};
use crate::talks::common::{host_of, input, known, own_number, place, tells, text, valid};

/// Another program that keeps the store of a conversation of agy open: a file of the same name in another place.
#[track_caller]
fn holds(folder: &Folder, conversation: &str) -> Proc {
    let store = folder.join(&format!("elsewhere/conversations/{conversation}.db"));
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, "x").unwrap();
    keeps_open(&store)
}

fn holder(conn: &mut Conn, session: &str) -> Value {
    conn.session(session)["held_by"].take()
}

/// The numbers of the permissions that wait.
fn waiting(conn: &mut Conn, session: &str) -> Vec<Value> {
    conn.session(session)["approvals"].as_array().into_iter().flatten().map(|one| one["approval_id"].clone()).collect()
}

#[test]
fn a_conversation_another_program_holds_takes_no_word_no_answer_and_no_choice_until_that_program_is_gone() {
    let folder = Folder::new();
    let run = host_of(&folder, "agy");
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, "agy", json!({"cwd": place(&folder, "work"), "mode": "default"}));
    valid(&mut conn, input(&session, generation, "fx", "fixture"));
    let asked = wait_for(|| waiting(&mut conn, &session).first().cloned());
    let conversation = known(&folder, &session);
    assert_eq!(holder(&mut conn, &session), Value::Null);

    let other = holds(&folder, &conversation);
    let mark = lico_stage::wait_upto(NOTICED, || Some(holder(&mut conn, &session)).filter(|mark| !mark.is_null()));
    assert_eq!(mark, json!({"name": "sleep", "pid": other.pid()}));
    valid(&mut conn, json!({"op": "status"})); // the mark is a part of the protocol
    let answer = json!({"op": "approval.answer", "session": session, "generation": generation, "approval_id": asked, "answer": "allow"});
    for request in [
        input(&session, generation, "b", "blocked"),
        answer.clone(),
        json!({"op": "session.mode", "session": session, "generation": generation, "mode": "auto"}),
        json!({"op": "session.choose", "session": session, "generation": generation, "model": "default"}),
    ] {
        assert_eq!(conn.refused(request.clone()), "read_only", "{request}");
    }
    assert_eq!(conn.session(&session)["mode"], "default");
    assert_eq!(waiting(&mut conn, &session), [asked], "the permission waits for the one who holds the conversation, or for the person later");

    drop(other);
    noticed(|| holder(&mut conn, &session).is_null());
    valid(&mut conn, answer);
}

#[test]
fn a_program_with_another_conversation_open_changes_nothing() {
    let folder = Folder::new();
    let run = host_of(&folder, "agy");
    let another = own_number("8c1d0e47-2a9b-4f63-b5d8");
    let _other = holds(&folder, &another);
    let mut conn = run.conn();
    let (session, _) = new_session(&mut conn, "agy", json!({"cwd": place(&folder, "work")}));
    tells(&mut conn, &session, "hello");
    assert_ne!(known(&folder, &session), another);
    for word in ["one", "two", "three"] {
        assert_eq!(holder(&mut conn, &session), Value::Null);
        tells(&mut conn, &session, word);
    }
}

#[test]
fn the_window_of_a_held_conversation_says_who_holds_it_and_takes_no_key_and_its_box_comes_back_by_itself() {
    let folder = Folder::new();
    let run = host_of(&folder, "agy");
    let mut conn = run.conn();
    let (session, _) = new_session(&mut conn, "agy", json!({"cwd": place(&folder, "work")}));
    tells(&mut conn, &session, "hello");
    let conversation = known(&folder, &session);
    let desk = Desk::beside(&run);
    let window = desk.candidate(&["--ui", "--menu"]);
    window.show(&session, 0);
    window.focus();
    window.until(|u| u["selected"] == session && !u["editor"]["rect"].is_null());
    window.type_text("free");
    let open = window.until(|u| u["editor"]["text"] == "free");
    let read_only = |u: &Value| text(&u["header"]).contains("읽기 전용");
    assert!(!read_only(&open), "{}", open["header"]);

    let other = holds(&folder, &conversation);
    let held = window.until_upto(NOTICED, read_only);
    assert!(text(&held["header"]).contains("(sleep)"), "{}", held["header"]);
    let before = lico_stage::echoes(&run.log, &session);
    window.type_text("more");
    window.keys(&["BackSpace", "Delete", "Left", "ctrl+z", "Return"]); // none of them changes the draft or sends it
    assert_eq!(window.ui()["editor"]["text"], "free");
    assert_eq!(waiting(&mut conn, &session), [Value::Null; 0]);
    assert_eq!(lico_stage::echoes(&run.log, &session), before, "nothing was sent");

    drop(other);
    window.until_upto(NOTICED, |u| !read_only(u));
    window.type_text(" again");
    window.until(|u| u["editor"]["text"] == "free again");
}
