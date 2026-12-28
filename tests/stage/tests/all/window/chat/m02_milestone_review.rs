//! M02-P07: memory pass (`MB-02`, `MB-06`) and full-milestone review (`R1`..`R5`) regression checks.

use lico_stage::accounts::account;
use lico_stage::pictures::make_png;
use lico_stage::{claude_args, lines, new_session, wait_until, Desk, Owners};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn rss_anon_kib(pid: i32) -> u64 {
    let text = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    text.lines()
        .find_map(|l| l.strip_prefix("RssAnon:")?.split_whitespace().next()?.parse::<u64>().ok())
        .unwrap_or(0)
}

fn init_git_repo(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path).unwrap();
    let run = |args: &[&str]| {
        let st = Command::new("git").args(args).current_dir(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap();
        assert!(st.success(), "git {args:?}");
    };
    run(&["init", "-q", "-b", "main"]);
    run(&["config", "user.email", "test@example.com"]);
    run(&["config", "user.name", "Test"]);
    std::fs::write(path.join("README.md"), "# repo\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-q", "-m", "init"]);
    path.to_path_buf()
}

#[test]
fn m02_milestone_review_labels_search_cause_and_heap_trim() {
    let png = make_png(960, 800, true).0;
    assert!((2_100_000..=2_900_000).contains(&png.len()), "{}", png.len());

    let desk = Desk::new();
    let root = desk.folder.path().canonicalize().unwrap();
    let repo = init_git_repo(&root.join("myrepo"));
    let log_dir = root.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let wt_reply = conn.ok(json!({"op": "session.create", "kind": "claude", "account": &acc, "cwd": &repo, "worktree_branch": "feat/wt-unnamed"}));
    let sid_wt = wt_reply["session"].as_str().unwrap().to_string();
    let (sid_peer, _) = new_session(&mut conn, "claude", json!({"account": &acc, "mode": "auto", "name": "peer"}));

    let w = desk.open();
    let mut owners = Owners::new(&desk.display);

    // R3 (before prompt): GUI list row shows 'myrepo' (and '(wt)'), never the raw session id prefix
    w.send("load");
    let ui_pre = w.until(|u| u["rows"].as_array().is_some_and(|rs| rs.len() == 2));
    let list_pre = ui_pre["list_text"].as_str().unwrap_or("");
    assert!(list_pre.contains("myrepo") && list_pre.contains("(wt)") && !list_pre.contains(&sid_wt[..7]), "{list_pre}");

    conn.ok(json!({"op": "input", "session": &sid_wt, "generation": 1, "request_id": "seed-wt", "text": "worktree_unique_needle"}));
    wait_until(|| {
        let s = conn.session(&sid_wt);
        s["activity"] == "idle" && s["seq"].as_i64().unwrap_or(0) >= 2
    });

    // R3: session.search and transfer.send both call the unnamed worktree session 'myrepo', not its raw worktree directory id
    let sr = conn.ok(json!({"op": "session.search", "query": "worktree_unique_needle"}));
    assert!(sr["total"].as_u64().unwrap_or(0) >= 1, "{sr}");
    assert!(sr["matches"].as_array().unwrap().iter().filter(|m| m["session"] == sid_wt).all(|m| m["name"] == "myrepo"), "{sr}");

    conn.ok(json!({"op": "transfer.send", "from": &sid_wt, "to": &sid_peer, "kind": "text", "text": "hello from unnamed wt"}));
    wait_until(|| lines(&log_dir, &sid_peer).iter().any(|ln| ln.contains("[from session 'myrepo'")));

    w.send("load");
    let ui0 = w.until(|u| u["rows"].as_array().is_some_and(|rs| rs.iter().any(|r| r["session"] == sid_wt && r["auto_title"] == "worktree_unique_needle")));
    let list0 = ui0["list_text"].as_str().unwrap_or("");
    assert!(list0.contains("worktree\u{2026}") && list0.contains("(wt)") && !list0.contains(&sid_wt[..7]), "{list0}");

    // Select peer session
    w.click(w.tab_body(&sid_peer));
    w.until(|u| u["selected"] == sid_peer);
    let causes_before = w.ui()["frame"]["causes"].clone();
    assert!(causes_before.get("search").is_some() && causes_before["selection"].is_u64(), "{causes_before}");

    // R1: opening and closing Ctrl+F attributes full repaint to Cause::Search, not Cause::Selection
    w.key("ctrl+f");
    let ui_search = w.until(|u| !u["search"].is_null());
    assert!(ui_search["frame"]["causes"]["search"].as_u64() > causes_before["search"].as_u64(), "{}", ui_search["frame"]["causes"]);
    assert_eq!(ui_search["frame"]["causes"]["selection"], causes_before["selection"], "{}", ui_search["frame"]["causes"]);
    w.key("Escape");
    w.until(|u| u["search"].is_null());

    // R5: selecting conversation lines and pressing plain Ctrl+C copies them to CLIPBOARD and Ctrl+V pastes them
    let screen_lines: Value = w.when(|u| Some(u["layout"]["lines"].clone()).filter(|ls| ls.as_array().is_some_and(|a| a.len() >= 2)));
    let y0 = (screen_lines[0][0].as_f64().unwrap() + screen_lines[0][1].as_f64().unwrap()) / 2.0;
    let y1 = (screen_lines[1][0].as_f64().unwrap() + screen_lines[1][1].as_f64().unwrap()) / 2.0;
    w.drag((500.0, y0), (500.0, y1), 1);
    let sel_text = w.when(|u| u["selection"].as_str().filter(|s| !s.is_empty()).map(str::to_string));
    let copied_before = w.ui()["copied"].as_u64().unwrap_or(0);
    w.key("ctrl+c");
    w.until(|u| u["copied"].as_u64().unwrap_or(0) > copied_before);
    let clip_out = desk.display.selection_text("CLIPBOARD").unwrap_or_default();
    let header = w.ui()["header"].as_str().unwrap_or("").to_string();
    assert!(clip_out == sel_text && header.contains("Copied "), "{clip_out:?} vs {sel_text:?}, header={header:?}");
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"] == sel_text);
    w.key("ctrl+u");
    w.until(|u| u["editor"]["text"] == "");
    w.key("Escape");
    w.until(|u| u["selection"].is_null());

    // R4 / MB-06: pasting a ~2.3 MiB PNG chip increases GUI RssAnon, and Escape reclaims it immediately via malloc_trim(0)
    let anon_before = rss_anon_kib(w.pid());
    owners.png(&png);
    w.key("ctrl+v");
    w.until(|u| !u["editor"]["picture"].is_null());
    owners.nothing();
    let anon_peak = rss_anon_kib(w.pid());
    assert!(anon_peak.saturating_sub(anon_before) >= 1800, "before={anon_before} peak={anon_peak}");

    w.display.keys(&["Escape"], std::time::Duration::from_millis(12)); // looked at as soon as the picture is gone
    w.until(|u| u["editor"]["picture"].is_null());
    let anon_after = rss_anon_kib(w.pid());
    assert!(anon_peak.saturating_sub(anon_after) >= 1500, "before={anon_before} peak={anon_peak} after={anon_after}");

    // MB-02: Escape with empty box hides/detaches the view cleanly
    w.key("Escape");
    w.until(|u| u["selected"].as_str().is_none_or(str::is_empty));
}
