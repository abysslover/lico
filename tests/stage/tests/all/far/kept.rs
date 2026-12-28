//! A chat with a model whose work is done on another computer is kept in the home there, for every Lico of the person: read from there, gone on with, held by one at a time, and deleted there.

use super::{drawn, has_line, line_files, mode, models, picks, tabs, text, Models, BOX, FIRST, REPLY};
use lico_stage::{centre, host, registered, wait_for, wait_until, Conn, Desk, Folder, Start, Window};
use serde_json::{json, Value};

fn turn(conn: &mut Conn, models: &Models, made: &Value, id: &str, text: &str) {
    let (before, session) = (models.server.bodies().len(), made["session"].as_str().unwrap());
    conn.ok(json!({"op": "input", "session": session, "generation": made["generation"], "request_id": id, "text": text}));
    wait_until(|| models.server.bodies().len() == before + 1 && conn.session(session)["activity"] == "idle");
}

/// The last lines of a session, as the host tells them.
fn told(conn: &mut Conn, session: &str) -> Vec<String> {
    let before = conn.session(session)["seq"].as_i64().unwrap() + 1;
    let said = conn.ok(json!({"op": "history", "session": session, "before": before, "limit": 50}));
    said["lines"].as_array().unwrap().iter().map(|line| line[1].as_str().unwrap().to_string()).collect()
}

fn times(lines: &[String], words: &str) -> usize {
    lines.iter().filter(|line| line.contains(words)).count()
}

fn generation(conn: &mut Conn, session: &str) -> i64 {
    conn.session(session)["generation"].as_i64().unwrap()
}

/// The owner's answer of 2026-12-22: the work is done there, so the record lives there; and of 2026-12-23: no file of this computer holds a line of it either.
#[test]
fn a_chat_is_kept_there_and_shown_from_there_and_a_record_an_earlier_lico_kept_here_moves_when_it_goes_on() {
    let desk = Desk::new();
    let models = models(&desk.folder);
    desk.host(0, &models.args);
    let mut conn = desk.conn();
    let near = conn.ok(models.chat(false));
    turn(&mut conn, &models, &near, "r0", "a chat of this computer");
    assert!(line_files(&desk, near["session"].as_str().unwrap()).iter().any(|name| name.ends_with(".seg")), "a chat of this computer keeps its lines here");
    conn.ok(json!({"op": "session.purge", "session": near["session"], "generation": near["generation"]}));

    let (first, second) = (conn.ok(models.chat(true)), conn.ok(models.chat(true)));
    turn(&mut conn, &models, &first, "r1", FIRST);
    turn(&mut conn, &models, &second, "r1", "remember the word tulip");
    let (first, second) = (first["session"].as_str().unwrap(), second["session"].as_str().unwrap());
    wait_until(|| models.said(first).contains(REPLY) && models.said(second).contains(REPLY));
    let here = desk.state().join(format!("registry/local/{first}.jsonl"));
    assert!(models.said(first).contains(FIRST) && !here.exists() && line_files(&desk, first).is_empty());
    assert_eq!((mode(&models.record(first)), mode(&models.kept)), (0o600, 0o700));

    // the host ends as in a crash, and the first record is put where the Lico before this one kept it, by a session that was never told the name of a record there
    let registry = desk.state().join("registry/sessions.json");
    let listed = || serde_json::from_slice::<Value>(&std::fs::read(&registry).unwrap_or_default()).unwrap_or_default();
    wait_until(|| listed()["sessions"].as_array().is_some_and(|all| all.iter().map(|s| &s["auto_title"]).eq([FIRST, "remember the word tulip"])));
    drop(conn);
    desk.stop_host();
    let mut was = listed();
    assert_eq!((&was["sessions"][0]["provider_session"], &was["sessions"][1]["provider_session"]), (&json!(first), &json!(second)));
    was["sessions"][0]["provider_session"] = Value::Null;
    std::fs::write(&registry, was.to_string()).unwrap();
    lico_stage::seeds::private_folder(here.parent().unwrap());
    std::fs::write(&here, std::fs::read(models.record(first)).unwrap()).unwrap();
    std::fs::remove_file(models.record(first)).unwrap();
    let earlier = std::fs::read(&here).unwrap();
    desk.host(0, &models.args);
    let window = desk.open();
    let mut conn = desk.conn();

    // a look at the tab shows what was said, read from there: nothing is started, asked or changed
    let whole = std::fs::read(models.record(second)).unwrap();
    window.click(window.tab_body(second));
    window.until(|u| u["selected"] == second && has_line(u, "remember the word tulip") && has_line(u, REPLY));
    let lines = told(&mut conn, second);
    assert_eq!(lines[0], "[this conversation is kept on gpu-box: what was said is read from there when this tab is opened]");
    assert_eq!(times(&lines, "remember the word tulip"), 1, "{lines:?}");
    assert_eq!((conn.session(second)["state"].as_str(), std::fs::read(models.record(second)).unwrap() == whole, line_files(&desk, second)), (Some("disconnected"), true, vec![]));
    window.click(window.tab_body(first));
    window.until(|u| u["selected"] == first && has_line(u, FIRST) && has_line(u, REPLY));
    assert_eq!((conn.session(first)["state"].as_str(), std::fs::read(&here).unwrap() == earlier, models.record(first).exists()), (Some("disconnected"), true, false), "a look moves nothing");
    assert_eq!(models.server.bodies().len(), 3);

    // it goes on: the record moves there whole, and nothing is shown a second time
    window.key("ctrl+r");
    wait_until(|| conn.session(first)["state"] == "running");
    assert!(std::fs::read(models.record(first)).unwrap() == earlier && !here.exists());
    window.until(|u| has_line(u, "was moved to gpu-box, where its work is done") && has_line(u, FIRST) && has_line(u, REPLY));
    let lines = told(&mut conn, first);
    let place = |words: &str| lines.iter().position(|line| line.contains(words));
    assert!(times(&lines, FIRST) == 1 && place(FIRST) < place(REPLY), "{lines:?}");
    window.type_text("which number was it");
    window.key("Return");
    wait_until(|| models.server.bodies().len() == 4 && conn.session(first)["activity"] == "idle");
    let asked = models.server.bodies()[3]["messages"].to_string();
    assert!(asked.contains(FIRST) && asked.contains("which number was it"), "{asked}");
    wait_until(|| models.said(first).contains("which number was it"));
    assert!(line_files(&desk, first).is_empty());
}

#[test]
fn a_second_lico_is_refused_the_chat_the_first_has_open_and_may_have_the_one_that_is_only_looked_at() {
    let (folder, elsewhere) = (Folder::new(), Folder::new());
    let models = models(&folder);
    let start = || Start::default().args(models.args.clone());
    let one = host(&folder, start());
    let mut conn = one.conn();
    let (held, free) = (conn.ok(models.chat(true)), conn.ok(models.chat(true)));
    turn(&mut conn, &models, &held, "r1", FIRST);
    turn(&mut conn, &models, &free, "r1", "remember the word tulip");
    let (held, free) = (held["session"].as_str().unwrap(), free["session"].as_str().unwrap());
    let ends = json!({"op": "session.close", "session": free, "generation": generation(&mut conn, free)});
    conn.ok(ends);
    wait_until(|| conn.session(free)["state"] == "disconnected");
    wait_until(|| [held, free].iter().all(|name| registered(&folder, name).is_some_and(|s| s["provider_session"] == *name)));

    let registry = elsewhere.folder("registry");
    std::fs::set_permissions(&registry, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    std::fs::write(registry.join("sessions.json"), std::fs::read(folder.join("registry/sessions.json")).unwrap()).unwrap();
    let two = host(&elsewhere, start());
    let mut other = two.conn();
    let whole = models.said(held);
    let goes_on = json!({"op": "session.resume", "session": held, "generation": generation(&mut other, held)});
    assert_eq!(other.refused(goes_on), "record_held");
    assert_eq!(times(&told(&mut other, held), "cannot be opened: another Lico has this conversation open"), 1);
    assert_eq!(models.said(held), whole);
    // a program that follows the lines of the other reads what was said there, and then it can be opened
    other.ok(json!({"op": "subscribe", "session": free, "after": -1}));
    wait_until(|| times(&told(&mut other, free), "remember the word tulip") == 1);
    let goes_on = json!({"op": "session.resume", "session": free, "generation": generation(&mut other, free)});
    other.ok(goes_on);

    let deletes = json!({"op": "session.purge", "session": held, "generation": generation(&mut conn, held)});
    conn.ok(deletes);
    wait_until(|| !models.record(held).exists());
}

/// Picks `gpu-box` on the left and opens the card of the chat kept there: the session of this Lico that holds it.
#[track_caller]
fn opened_from_its_card(window: &Window, name: &str) -> String {
    if window.ui()["sidebar"]["ssh_host"] != BOX {
        picks(window, BOX);
    }
    window.click(centre(&window.ui()["sidebar"]["chats_tab_rect"]));
    let card = window.when(|u| drawn(&u["sidebar"]["chats_entries"], |e| e["provider_session"] == name && e["open_session"].is_null()));
    assert!(card["provider"] == "local" && card["icon"] == "local" && card["title"].as_str().unwrap().contains(FIRST), "{card}");
    // the tab of a session that was deleted a moment ago may still be drawn
    let before: Vec<String> = tabs(&window.ui()).into_iter().map(str::to_string).collect();
    window.click(centre(&card["rect"]));
    let session = window.when(|u| tabs(u).into_iter().find(|tab| !before.iter().any(|b| b == tab)).map(str::to_string));
    window.until(|u| u["selected"] == session.as_str() && has_line(u, FIRST) && has_line(u, REPLY));
    session
}

#[test]
fn a_chat_another_lico_kept_there_is_a_card_of_its_folder_and_goes_on_in_the_same_record() {
    let (desk, elsewhere) = (Desk::new(), Folder::new());
    let models = models(&desk.folder);
    let name = models.chat_of_another_lico(&elsewhere);
    desk.host(0, &models.args);
    let window = desk.open();
    let mut conn = desk.conn();
    let note: Value = serde_json::from_slice(&std::fs::read(models.kept.join(format!("{name}.about"))).unwrap()).unwrap();
    assert_eq!((&note["endpoint"], &note["model"], &note["cwd"]), (&json!(format!("127.0.0.1:{}", models.server.port)), &json!("remote-llama"), &json!(models.home)));
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"], json!([]));
    let side = picks(&window, BOX);
    assert_eq!(side["cwd"], text(&models.home));
    let listed = conn.ok(json!({"op": "session.chats", "ssh_host": BOX, "cwd": models.home}));
    assert_eq!(listed["items"].as_array().unwrap().iter().filter(|i| i["provider"] == "local").map(|i| i["provider_session"].as_str().unwrap()).collect::<Vec<_>>(), [&name]);

    let session = opened_from_its_card(&window, &name);
    wait_until(|| conn.session(&session)["state"] == "running");
    assert_ne!(session, name);
    window.type_text("which number was it");
    window.key("Return");
    wait_until(|| models.server.bodies().len() == 2 && conn.session(&session)["activity"] == "idle");
    let asked = models.server.bodies()[1]["messages"].to_string();
    assert!(asked.contains(FIRST) && asked.contains("which number was it"), "{asked}");
    wait_until(|| models.said(&name).contains("which number was it"));
    let mut there: Vec<_> = std::fs::read_dir(&models.kept).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    there.sort();
    assert_eq!(there, [format!("{name}.about"), format!("{name}.jsonl")], "one record and its note, none of this Lico's own");
    assert!(!desk.state().join("registry/local").exists(), "no record on this computer");

    // the card names the tab now, and leads back to it
    window.click(centre(&window.ui()["sidebar"]["chats_tab_rect"]));
    let card = window.when(|u| drawn(&u["sidebar"]["chats_entries"], |e| e["provider_session"] == name.as_str() && e["open_session"] == session.as_str()));
    window.click(centre(&card["rect"]));
    window.until(|u| u["selected"] == session.as_str());
    assert_eq!(tabs(&window.settled()), [&session]);

    let deletes = json!({"op": "session.purge", "session": session, "generation": generation(&mut conn, &session)});
    conn.ok(deletes);
    wait_until(|| !models.record(&name).exists());
    assert_eq!(conn.refused(json!({"op": "session.create", "kind": "local", "ssh_host": BOX, "resume_id": name})), "record_not_found");
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"], json!([]));
}

fn says(panel: &Value, line: &str) -> bool {
    panel["body"].as_array().is_some_and(|all| all.iter().any(|l| l == line))
}

#[test]
fn a_chat_another_lico_has_open_is_not_deleted_and_the_question_says_where_it_is_kept() {
    let (desk, elsewhere) = (Desk::new(), Folder::new());
    let models = models(&desk.folder);
    let name = models.chat_of_another_lico(&elsewhere);
    desk.host(0, &models.args);
    let window = desk.open();
    let mut conn = desk.conn();
    let session = opened_from_its_card(&window, &name);
    wait_until(|| conn.session(&session)["state"] == "running");
    window.key("ctrl+Delete");
    let asked = window.when(|u| Some(u["panel"].clone()).filter(Value::is_object));
    assert!(asked["title"] == "Delete session" && says(&asked, "Its conversation is kept on gpu-box. It is removed there, for every computer that opened it."), "{asked}");
    window.key("n");
    window.until(|u| u["panel"].is_null());
    assert!(conn.session(&session)["state"] == "running" && models.record(&name).exists());

    // this Lico closes it and the other one opens it: it is refused in words, and everything is as it was
    let closes = json!({"op": "session.close", "session": session, "generation": generation(&mut conn, &session)});
    conn.ok(closes);
    let other = models.another_lico(&elsewhere);
    let mut theirs = other.conn();
    let resumed = wait_for(|| {
        let goes_on = json!({"op": "session.resume", "session": name, "generation": generation(&mut theirs, &name)});
        Some(theirs.call(goes_on)).filter(|r| r["ok"] == 1)
    });
    let before = models.said(&name);
    window.keys(&["ctrl+Delete", "y"]);
    window.until(|u| says(&u["panel"], "Not done: another Lico has this conversation open right now; close it there, or try again in a minute."));
    window.key("n");
    window.until(|u| u["panel"].is_null() && u["selected"] == session.as_str());
    assert_eq!((conn.session(&session)["state"].as_str(), models.said(&name) == before), (Some("disconnected"), true));
    theirs.ok(json!({"op": "input", "session": name, "generation": resumed["generation"], "request_id": "r2", "text": "still here"}));
    wait_until(|| models.said(&name).contains("still here") && models.said(&name).matches(REPLY).count() == 2);
    drop((theirs, other));

    // that computer is switched off: the session goes here, and the window says that the conversation stays there
    let whole = models.said(&name);
    let (on, off) = (models.home.parent().unwrap().to_path_buf(), models.home.parent().unwrap().with_file_name("gpu-box.off"));
    std::fs::rename(&on, &off).unwrap();
    window.keys(&["ctrl+Delete", "y"]);
    let u = window.until(|u| u["panel"].is_null() && u["header"].to_string().contains("Session deleted here."));
    assert!(u["header"].to_string().contains("Session deleted here. Its conversation stays on gpu-box: that computer did not answer."), "{}", u["header"]);
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"], json!([]));
    window.until(|u| u["sidebar"]["chats_entries"].as_array().is_some_and(|all| all.len() == 1 && all[0]["provider_session"] == name.as_str() && all[0]["open_session"].is_null()));
    std::fs::rename(&off, &on).unwrap();

    let again = opened_from_its_card(&window, &name);
    assert!(again != session && models.said(&name) == whole);
    let closes = json!({"op": "session.close", "session": again, "generation": generation(&mut conn, &again)});
    conn.ok(closes);
    std::fs::rename(&on, &off).unwrap();
    let deletes = json!({"op": "session.purge", "session": again, "generation": generation(&mut conn, &again)});
    assert_eq!(conn.ok(deletes)["kept_there"], json!({"ssh_host": BOX, "error": "ssh_unreachable"}));
    std::fs::rename(&off, &on).unwrap();
    assert!(models.said(&name) == whole && models.kept.join(format!("{name}.about")).exists(), "nothing was removed there behind what the person was told");
}
