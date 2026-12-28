//! Every earlier chat of this computer in one list, whatever its folder: the newest first, the same at every door.

use lico_stage::accounts::account;
use lico_stage::{argv, http, seeds, wait_until, Folder};
use serde_json::{json, Value};
use std::collections::BTreeSet;

use crate::talks::common::{card, chats, chats_with_http, home_of, ids, own, path, place, printed};

const CODEX: &str = "019a1111-2222-7000-8000-000000000001";
const AT: u64 = 1_760_000_000;

#[test]
fn all_chats_of_every_folder_and_of_none_are_one_list_at_every_door_and_the_other_lists_hold_only_their_own() {
    let folder = Folder::new();
    let (alpha, beta) = (place(&folder, "proj-alpha"), place(&folder, "proj-beta"));
    let (run, token) = chats_with_http(&folder, vec![]);
    let mut conn = run.conn();
    let (claude, codex) = (account(&mut conn, "claude", "LocalClaude"), account(&mut conn, "codex", "LocalCodex"));
    let home = home_of(&folder, &claude, "claude");
    // chats without a folder are in one that Lico made
    let [first, second] = ["sanon1", "sanon2"].map(|name| {
        let at = folder.join("state/workspaces").join(name);
        seeds::private_folder(&at);
        at.canonicalize().unwrap()
    });
    let opened = &own("cl-a1")[..];
    seeds::claude(&home, "proj-alpha", opened, path(&alpha), "alpha first question", "answer", AT + 10);
    seeds::codex(&home_of(&folder, &codex, "codex"), CODEX, path(&alpha), "alpha codex question", "answer", AT + 30);
    seeds::claude(&home, "proj-beta", "cl-b1", path(&beta), "beta first question", "answer", AT + 20);
    seeds::claude(&home, "proj-beta", "cl-b2", path(&beta), "beta second question", "answer", AT + 40);
    seeds::claude(&home, "workspaces", "cl-g1", path(&first), "anon newest question", "answer", AT + 50);
    seeds::claude(&home, "workspaces", "cl-g2", path(&second), "anon tied question", "answer", AT + 20);
    // two of the same second are told apart by their numbers, so that no page repeats or loses one
    let expected = ["cl-g1", "cl-b2", CODEX, "cl-b1", "cl-g2", opened];

    let all = chats(&mut conn, json!({"all": true}));
    assert_eq!(json!([all["scope"], all["cwd"], all["total"], all["has_more"]]), json!(["all", null, 6, false]));
    assert!(ids(&all) == expected && all["truncated"] != true, "{all}");
    for (id, cwd) in [(opened, &alpha), (CODEX, &alpha), ("cl-b1", &beta), ("cl-b2", &beta)] {
        assert_eq!((&card(&all, id)["cwd"], &card(&all, id)["global"]), (&json!(cwd), &json!(false)), "{id}");
    }
    for id in ["cl-g1", "cl-g2"] {
        assert_eq!((&card(&all, id)["cwd"], &card(&all, id)["global"]), (&Value::Null, &json!(true)), "{id}");
    }
    let port = run.http_port.unwrap();
    let get = |path: &str| http::api(port, &token, "GET", &format!("/v1/sessions/chats?{path}"), None);
    assert_eq!(printed(&run, &["chat", "list", "--all"]), all);
    assert_eq!(get("all=1"), (200, all.clone()));
    assert_eq!(http::api(port, &token, "POST", "/v1", Some(json!({"op": "session.chats", "all": true}))), (200, all));

    let mut walked = Vec::new();
    for offset in [0, 2, 4] {
        let page = chats(&mut conn, json!({"all": true, "offset": offset, "limit": 2}));
        assert_eq!(json!([page["total"], page["has_more"]]), json!([6, offset < 4]));
        walked.extend(ids(&page).into_iter().map(str::to_string));
    }
    assert_eq!(walked, expected);
    assert_eq!(ids(&chats(&mut conn, json!({"all": true, "query": "beta"}))), ["cl-b2", "cl-b1"]);
    assert_eq!(ids(&chats(&mut conn, json!({"all": true, "account": codex}))), [CODEX]);

    for (key, value) in [("cwd", json!(alpha)), ("global", json!(true)), ("ssh_host", json!("gpu-box"))] {
        let mut request = json!({"op": "session.chats", "all": true});
        request[key] = value;
        assert_eq!(conn.refused(request), "bad_request", "one scope at a time: {key}");
    }
    assert_eq!(get(&format!("all=1&cwd={}", path(&alpha).replace('/', "%2F"))).0, 400);
    assert_eq!(get("all=maybe").0, 400);
    for (scope, word, total) in [(json!({"cwd": alpha}), "folder", 2), (json!({"global": true}), "global", 2)] {
        let page = chats(&mut conn, scope);
        assert_eq!((&page["scope"], &page["total"]), (&json!(word), &json!(total)));
        let keys: BTreeSet<_> = page.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, BTreeSet::from(["v", "ok", "scope", "cwd", "ssh_host", "total", "offset", "limit", "has_more", "items"]));
    }

    // a chat that is open in a tab is the same chat, once
    let made = printed(&run, &["session", "create", "--kind", "claude", "--account", &claude, "--cwd", path(&alpha), "--resume", opened]);
    assert_eq!(made["ok"], 1, "{made}");
    wait_until(|| argv(&folder, "claude").iter().any(|args| args.contains(&"--resume".into()) && args.contains(&opened.into())));
    let all = chats(&mut conn, json!({"all": true}));
    assert_eq!(json!([all["total"], card(&all, opened)["open_session"], card(&all, opened)["open_state"]]), json!([6, made["session"], "running"]));
}
