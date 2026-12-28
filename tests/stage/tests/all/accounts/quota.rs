//! What an account may still use this week and in five hours: nothing is said until its program said it, and then the header, the list of sessions and the accounts say the same (M04-P03).

use lico_stage::accounts::{account, accounts};
use lico_stage::menus::FILE;
use lico_stage::{body, new_session, protocol, wait_for, Conn, Desk, Programs};
use serde_json::{json, Value};

fn usage(conn: &mut Conn, who: &str) -> Value {
    accounts(conn)[who]["usage"].clone()
}

#[test]
fn what_is_left_of_the_week_is_said_only_after_the_program_said_it_and_then_everywhere_the_same() {
    let desk = Desk::new();
    desk.set("LANG", "C.UTF-8");
    desk.host(0, &Programs::new().with(&desk.folder, "claude", &[]).with(&desk.folder, "codex", &[]).args(&desk.folder));
    let project = desk.folder.folder("quota-workbench");
    let mut conn = desk.conn();
    // a kind, its account, what is told, and what is left of the week and of five hours
    let all = [("claude", "WorkClaude", "ClaudeTask", "ratelimit:0.32:0.09", 68, 91), ("codex", "WorkCodex", "CodexTask", "ratelimit:86:20", 14, 80)].map(|(kind, label, name, told, week, five)| {
        let who = account(&mut conn, kind, label);
        assert!(usage(&mut conn, &who).is_null(), "nothing is made up before the program says it");
        let (sid, generation) = new_session(&mut conn, kind, json!({"account": who, "mode": "auto", "cwd": project, "name": name}));
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": format!("q-{kind}"), "text": told}));
        (sid, who, week, five)
    });
    for (sid, who, week, five) in &all {
        let left = wait_for(|| Some(usage(&mut conn, who)).filter(|u| u["short_remaining_pct"].is_number() && conn.session(sid)["activity"] == "idle"));
        assert!(left["weekly_remaining_pct"] == *week && left["short_remaining_pct"] == *five, "{left}");
        assert_eq!(conn.session(sid)["account_usage"]["weekly_remaining_pct"], *week);
    }
    for op in ["account.list", "status"] {
        assert_eq!(protocol::reply(op, &conn.ok(json!({"op": op}))), [""; 0]);
    }

    let window = desk.open();
    window.send("load");
    window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 2) && u["rows"].as_array().is_some_and(|rows| rows.iter().all(|r| r["weekly_remaining_pct"].is_number())));
    for ((sid, ..), name, header, listed) in [(&all[0], "ClaudeTask", "7d 68% left", "claude / WorkClaude  7d 68%"), (&all[1], "CodexTask", "7d LOW 14% left", "codex / WorkCodex  7d 14%!")] {
        window.to_front(sid);
        let u = window.until(|u| u["header"].as_str().is_some_and(|h| h.contains(header)));
        let shown = u["header"].as_str().unwrap();
        assert!(shown.contains(&format!("dir: {}", project.display())) && shown.contains(name), "{shown}");
        assert!(u["list_text"].to_string().contains(listed), "{}", u["list_text"]);
    }
    window.menu_click(FILE, "Accounts");
    let list = body(&window.titled("Accounts"));
    assert!(list.contains("7d 68% left / 5h 91% left") && list.contains("7d LOW 14% left / 5h 80% left"), "{list}");
    window.key("1");
    let one = window.panel(|p| p["title"].as_str().is_some_and(|t| t.starts_with("Account:")));
    assert!(body(&one).lines().any(|line| line.starts_with("quota: ")), "{one}");
}
