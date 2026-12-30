//! Unit tests for `ipc::reports`: automatic-since reset rule, Daily/Weekly/Monthly/Total decision bucketing, `자세히 보기` drill-down, `said.sqlite` conversation reports, and `automatic_json`.

use super::*;
use lico_board::auto::{self, AUTO};
use lico_board::cards::Ask;
use lico_board::{boards_for, project};
use lico_said::{About, Line, Reached, Store};
use serde_json::json;

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("lico-ipc-reports-{tag}-{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn ask(b: &mut lico_board::Board, title: &str, asker: &str) -> i64 {
    let req = format!("req-{}", title.replace(' ', "_"));
    b.ask(&Ask {
        title,
        body: "details",
        options: r#"[{"id":"A","text":"go","pro":"fast","con":"risk"},{"id":"B","text":"stop","pro":"safe","con":"slow"}]"#,
        recommendation: "A. fast",
        if_undecided: "waits",
        not_approved: "nothing",
        asker,
        req: &req,
    })
    .unwrap()
    .0
    .id
}

#[test]
fn reports_read_tracks_automatic_since_resets_on_attended_and_serves_drilldown_and_said() {
    let state = scratch("full");
    let proj_dir = state.join("proj_alpha");
    std::fs::create_dir_all(&proj_dir).unwrap();
    let proj = project::for_folder(&state, &proj_dir).unwrap();
    let boards = boards_for(&state);

    // 1. Record an earlier automatic decision before turning automatic mode ON again.
    let c1 = boards.with(&proj.id, |b| Ok(ask(b, "earlier auto", "s-1"))).unwrap();
    boards.with(&proj.id, |b| b.answer(c1, "A", "", AUTO)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));

    // Turn automatic mode ON now.
    let on_at = lico_board::now_ms();
    auto::set(&state, true, on_at).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));

    // Record 1 manual and 1 automatic decision after `on_at`.
    let c2 = boards.with(&proj.id, |b| Ok(ask(b, "manual choice", "s-2"))).unwrap();
    boards.with(&proj.id, |b| b.answer(c2, "B", "safe", "window")).unwrap();
    let c3 = boards.with(&proj.id, |b| Ok(ask(b, "new auto", "s-3"))).unwrap();
    boards.with(&proj.id, |b| b.answer(c3, "A", "", AUTO)).unwrap();

    // Seed `said.sqlite` with 2 indexed conversations.
    let now = now_secs();
    let said_dir = lico_said::folder(&state);
    let store = Store::open(&said_dir).unwrap();
    let seed_talk = |h: &str, title: &str, at: i64, sayings: i64| {
        store
            .add(h, &Reached { next: 5, note: format!("{sayings} -p 1 10 {at}") }, &[Line { seq: 1, saying: 1, at, person: true, between: false, text: "hi".into() }])
            .unwrap();
        store
            .tell(h, &About { sub: false, parent: String::new(), title: title.into(), folder: proj_dir.to_string_lossy().into_owned(), at, gone: false, begun: false })
            .unwrap();
    };
    seed_talk("agy:conv-1", "Today Talk", now as i64, 14);
    seed_talk("claude:conv-2", "Old Talk", (now as i64) - 40 * 86_400, 6);
    drop(store);

    // Query with automatic ON: auto_since_count MUST count ONLY c3 (not c1 from before `on_at`)!
    let req = json!({"op": "reports.read", "period": "day", "by": "all", "limit": 10}).as_object().unwrap().clone();
    let rep = read_at(&state, &req, now).unwrap();
    let dec = &rep["decisions"];
    assert_eq!(dec["auto_on"], json!(true));
    assert_eq!(dec["auto_since"], json!(on_at));
    assert_eq!(dec["auto_since_count"], json!(1), "only automatic decisions after auto_since count");
    assert_eq!(dec["today"], json!({"manual": 1, "automatic": 2}));
    assert_eq!(dec["total"], json!({"manual": 1, "automatic": 2}));
    assert_eq!(dec["period_total"], json!(3));
    assert_eq!(dec["items"].as_array().unwrap().len(), 3);
    assert_eq!(dec["items"][0]["title"], json!("new auto"));

    // Filter drill-down to manual only.
    let req_m = json!({"op": "reports.read", "period": "day", "by": "manual"}).as_object().unwrap().clone();
    let rep_m = read_at(&state, &req_m, now).unwrap();
    assert_eq!(rep_m["decisions"]["period_total"], json!(1));
    assert_eq!(rep_m["decisions"]["items"][0]["title"], json!("manual choice"));

    // Verify indexed conversation report (day vs all).
    let conv = &rep["conversations"];
    assert_eq!(conv["ready"], json!(true));
    assert_eq!(conv["total_indexed"], json!(2));
    assert_eq!(conv["counts"]["day"], json!(1));
    assert_eq!(conv["counts"]["all"], json!(2));
    assert_eq!(conv["period_total"], json!(1));
    assert_eq!(conv["period_sayings"], json!(14));
    assert_eq!(conv["by_provider"]["agy"], json!(1));
    assert_eq!(conv["items"][0]["title"], json!("Today Talk"));

    // Switch automatic -> attended: auto_since MUST become null and auto_since_count MUST reset to 0!
    auto::set(&state, false, lico_board::now_ms()).unwrap();
    let rep_off = read_at(&state, &req, now).unwrap();
    assert_eq!(rep_off["decisions"]["auto_on"], json!(false));
    assert_eq!(rep_off["decisions"]["auto_since"], Value::Null);
    assert_eq!(rep_off["decisions"]["auto_since_count"], json!(0), "switching to attended must reset auto_since_count to 0");
    // Historical totals remain intact.
    assert_eq!(rep_off["decisions"]["total"], json!({"manual": 1, "automatic": 2}));

    // Verify `decision_tick::automatic_json` reflects live `since` and `decided_since` reset.
    let shared = crate::test_shared::shared(&state);
    let auto_off_json = crate::ipc::automatic_json(&shared);
    assert_eq!((auto_off_json["on"].as_bool(), auto_off_json["since"].is_null(), auto_off_json["decided_since"].as_u64()), (Some(false), true, Some(0)));

    let _ = std::fs::remove_dir_all(&state);
}
