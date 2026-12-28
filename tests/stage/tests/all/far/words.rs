//! The magnifier while the left side is on another computer: it looks in the chats kept there, says so, and a hit opens from its record there.

use super::{has_line, holds, models, picks, presses, tabs, text, BOX, FIRST, REPLY};
use lico_stage::{wait_until, Desk, Folder, Window};
use serde_json::{json, Value};

/// A conversation Claude wrote on the other computer.
const THEIRS: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

/// Opens the screen: what it says.
#[track_caller]
fn opens(window: &Window) -> Value {
    presses(window, "words");
    window.when(|u| Some(u["panel"].clone()).filter(|p| p["title"] == "Search words" && p["text_entry"] == true))
}

/// Types the words and asks; the screen once the host has answered.
#[track_caller]
fn finds(window: &Window, words: &str) -> Value {
    window.type_text(words);
    window.until(|u| u["panel"]["input"] == words);
    window.key("Return");
    window.when(|u| Some(u["panel"].clone()).filter(|p| p["words"]["asked"] == words && p["words"]["pending"] == false))
}

fn handles(found: &Value) -> Vec<&str> {
    super::all(&found["hits"], "handle")
}

#[test]
fn the_magnifier_looks_on_the_computer_of_the_left_side_and_a_hit_opens_from_its_record_there() {
    let (desk, elsewhere) = (Desk::new(), Folder::new());
    let models = models(&desk.folder);
    let name = models.chat_of_another_lico(&elsewhere);
    let handle = format!("local:{name}");
    desk.host(0, &models.args);
    let window = desk.open();
    let mut conn = desk.conn();
    window.send("load");

    let here = opens(&window);
    assert!(here["words"]["there"].is_null() && !holds(&here["body"], "kept on"), "{here}");
    assert_eq!(finds(&window, "reply ssh")["words"]["hits"], json!([]), "a search of this computer does not reach the other");
    window.key("Escape");
    window.until(|u| u["panel"].is_null());

    picks(&window, BOX);
    let there = opens(&window);
    let body: Vec<_> = there["body"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect();
    assert!(there["words"]["there"] == BOX && body.join(" ").contains("the chats kept on gpu-box (Local LLM, Claude, Codex)"), "{there}");

    // by what the model said
    let found = finds(&window, "reply ssh");
    let (words, hit) = (&found["words"], &found["words"]["hits"][0]);
    assert_eq!((handles(words), &words["matched"], &hit["program"], &hit["ssh_host"], &hit["open"]), (vec![handle.as_str()], &json!(1), &json!("local"), &json!(BOX), &json!(null)));
    assert!(hit["said"].as_str().unwrap().contains(REPLY) && hit["folder"] == text(&models.home) && hit["title"].as_str().unwrap().contains(FIRST), "{hit}");
    assert!(found["body"].as_array().unwrap().iter().any(|line| line.as_str().is_some_and(|l| l.contains("Local LLM") && l.contains(FIRST))), "{found}");
    let folder: String = text(&models.home).chars().rev().take(77).collect::<Vec<_>>().into_iter().rev().collect(); // of a longer one the window shows the end
    assert!([folder.as_str(), REPLY, "in the chats kept on gpu-box"].iter().all(|said| holds(&found["body"], said)), "{found}");
    let answer = conn.ok(json!({"op": "find.words", "query": "reply ssh", "ssh_host": BOX}));
    assert_eq!((&answer["ssh_host"], handles(&answer), &answer["next"]), (&json!(BOX), vec![handle.as_str()], &json!(null)));
    let printed = desk.cli(&["find", "reply", "ssh", "--ssh-host", BOX]);
    let said = String::from_utf8_lossy(&printed.stdout);
    assert!(printed.status.success() && said.contains(&handle) && said.contains("in the chats kept on gpu-box"), "{printed:?}");
    let refused = desk.cli(&["find", "reply", "--ssh-host", "no-such-box"]);
    assert_eq!((refused.status.code(), serde_json::from_slice::<Value>(&refused.stdout).unwrap()["ok"].as_i64()), (Some(2), Some(0)));

    // by the title, and by words nothing there has
    let titled = finds(&window, "number remember");
    assert!(handles(&titled["words"]) == [&handle] && titled["words"]["hits"][0]["said"].is_null(), "{titled}");
    let nothing = finds(&window, "reply lighthouse");
    assert_eq!(nothing["words"]["hits"], json!([]));
    assert!(nothing["body"].as_array().unwrap().iter().any(|line| line.as_str().is_some_and(|l| l.contains("Nothing has all of") && l.contains("in the chats kept on gpu-box"))), "{nothing}");

    // what Claude wrote under an account of that computer; one of an account this Lico does not know is not read
    let account = super::account_there(&mut conn, "claude", "Cluster", BOX);
    for owner in [account.as_str(), "a-stranger"] {
        let home = models.home.join(".local/state/lico/accounts").join(owner).join("claude");
        lico_stage::seeds::claude(&home, "-srv-work", THEIRS, "/srv/work", "where is the boat", "the keeper of the lighthouse left at dawn", 1_700_000_000);
    }
    let found = finds(&window, "lighthouse keeper");
    let (hit, whole) = (&found["words"]["hits"][0], format!("claude:{THEIRS}@{account}"));
    assert_eq!((handles(&found["words"]), &hit["program"], &hit["folder"], &hit["ssh_host"]), (vec![whole.as_str()], &json!("claude"), &json!("/srv/work"), &json!(BOX)));
    assert!(hit["said"].as_str().unwrap().contains("the keeper of the lighthouse left at dawn") && holds(&found["body"], "where is the boat") && holds(&found["body"], "/srv/work"), "{found}");
    let answer = conn.ok(json!({"op": "find.words", "query": "lighthouse keeper", "ssh_host": BOX}));
    assert_eq!((handles(&answer), answer["hits"][0]["account"].as_str()), (vec![whole.as_str()], Some(account.as_str())));

    // a hit opens from its record, and the model is asked nothing
    finds(&window, "reply ssh");
    window.keys(&["Down", "Return"]);
    let session = window.when(|u| tabs(u).first().filter(|_| u["panel"].is_null()).map(|s| s.to_string()));
    window.until(|u| u["selected"] == session.as_str() && has_line(u, FIRST) && has_line(u, REPLY));
    wait_until(|| conn.session(&session)["state"] == "running");
    let registry = desk.state().join("registry/sessions.json");
    wait_until(|| serde_json::from_slice::<Value>(&std::fs::read(&registry).unwrap_or_default()).is_ok_and(|all| all["sessions"].as_array().unwrap().iter().map(|s| &s["provider_session"]).eq([&name])));
    assert_eq!(models.server.bodies().len(), 1);
    // a later search names the open session, and leads back to its tab
    opens(&window);
    let again = finds(&window, "reply ssh");
    assert_eq!((handles(&again["words"]), again["words"]["hits"][0]["open"].as_str()), (vec![handle.as_str()], Some(session.as_str())));
    window.keys(&["Down", "Return"]);
    window.until(|u| u["panel"].is_null() && u["selected"] == session.as_str());
    assert_eq!(tabs(&window.settled()), [&session]);
}
