//! End-to-end integration tests for `session.move` and `project.migrate` (IPC, CLI, protocol conformance, HTTP socket-only guard, handoffs + `read_handoff`, Decision Board, pinned Bots, settings, and workspace tags).

use super::common::{generation_of, host_that_goes_on, kept_of, known, mode, path, place, printed, three_with_http, until_idle, until_said, valid};
use lico_stage::http::{self, ToolDoor};
use lico_stage::{flows, lines, protocol, wait_until, Folder};
use serde_json::json;

#[test]
fn session_move_in_place_and_renew_across_providers_cli_and_refusals() {
    let folder = Folder::new();
    let alpha = place(&folder, "alpha");
    let beta = place(&folder, "beta");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();

    // 1. In-place move preserves conversation ID and moves cwd for claude, codex, and agy
    for kind in ["claude", "codex", "agy"] {
        let (sid, _) = flows::session_with_a_turn(&mut conn, &run.log, &alpha, kind, &format!("m-{kind}"));
        let conv_before = known(&folder, &sid);
        let gen_before = generation_of(&mut conn, &sid);

        let moved = valid(&mut conn, json!({"op": "session.move", "session": sid, "generation": gen_before, "dir": path(&beta), "mode": "auto"}));
        assert_eq!(moved["how"], "in_place", "{kind}: {moved}");
        assert_eq!(moved["from"], path(&alpha), "{kind}");
        assert_eq!(moved["dir"], path(&beta), "{kind}");
        assert!(moved["generation"].as_i64().unwrap() > gen_before, "{kind}: {moved}");

        let entry = conn.session(&sid);
        assert_eq!(entry["cwd"], path(&beta), "{kind}: {entry}");
        assert_eq!(entry["state"], "running", "{kind}: {entry}");
        assert_eq!(known(&folder, &sid), conv_before, "{kind}: conversation id preserved");
        assert!(lines(&run.log, &sid).iter().any(|l| l == &format!("[moved to {}]", path(&beta))), "{kind}");

        // Next turn succeeds in the new folder
        let gen_after = generation_of(&mut conn, &sid);
        flows::says(&mut conn, &sid, gen_after, &format!("after-move-{kind}"));
        until_said(&run.log, &sid, &format!("after-move-{kind}"));
        until_idle(&mut conn, &sid);

        // Moving to same folder is a no-op (`already`)
        let gen_same = generation_of(&mut conn, &sid);
        let same = valid(&mut conn, json!({"op": "session.move", "session": sid, "generation": gen_same, "dir": path(&beta)}));
        assert_eq!(same["how"], "already", "{kind}: {same}");
    }

    // 2. Explicit `mode: "renew"` creates a fresh conversation in `beta` with handoff under `beta/.lico/doc/handoffs/`
    let (rsid, _) = flows::session_with_a_turn(&mut conn, &run.log, &alpha, "codex", "renew-mover");
    let old_conv = known(&folder, &rsid);
    let rgen = generation_of(&mut conn, &rsid);
    let renewed = valid(&mut conn, json!({"op": "session.move", "session": rsid, "generation": rgen, "dir": path(&beta), "mode": "renew"}));
    assert_eq!(renewed["how"], "renewed", "{renewed}");
    assert_eq!(renewed["dir"], path(&beta));
    let handoff_path = renewed["path"].as_str().expect("renew reply includes handoff path");
    assert!(handoff_path.starts_with(path(&beta)) && std::path::Path::new(handoff_path).is_file(), "{handoff_path}");
    until_said(&run.log, &rsid, "Then wait for the person.");
    let renew_log = lines(&run.log, &rsid).join("\n");
    assert!(renew_log.contains(&format!("Folder: {}", path(&beta))), "handoff must name new folder: {renew_log}");
    assert!(!renew_log.contains(&format!("Folder: {}", path(&alpha))), "handoff must not name old folder: {renew_log}");
    wait_until(|| kept_of(&folder, &rsid).1.iter().any(|(_, c)| c == &old_conv));
    assert_eq!(conn.session(&rsid)["cwd"], path(&beta));

    // 3. Busy refusal leaves session untouched, and CLI `lico session move` moves it once idle
    let (bsid, _) = flows::session_with_a_turn(&mut conn, &run.log, &alpha, "claude", "busy-mover");
    let bgen = generation_of(&mut conn, &bsid);
    conn.ok(json!({"op": "input", "session": bsid, "generation": bgen, "request_id": "slow-move", "text": "slow:20"}));
    until_said(&run.log, &bsid, "tick 1");
    let busy_ref = conn.call(json!({"op": "session.move", "session": bsid, "generation": bgen, "dir": path(&beta)}));
    assert_eq!(protocol::refusal(&busy_ref), [""; 0]);
    assert_eq!(busy_ref["error"], "busy");
    assert_eq!(conn.session(&bsid)["cwd"], path(&alpha));
    until_said(&run.log, &bsid, "tick 19");
    until_idle(&mut conn, &bsid);

    let cli_moved = printed(&run, &["session", "move", "busy-mover", path(&beta), "--mode", "in-place"]);
    assert_eq!(protocol::reply("session.move", &cli_moved), [""; 0]);
    assert_eq!(cli_moved["how"], "in_place");
    assert_eq!(conn.session(&bsid)["cwd"], path(&beta));

    // 4. Pinned Bot refuses direct `session.move` with `bot_pinned`
    let bot = conn.ok(json!({"op": "bot.pin", "dir": path(&alpha), "kind": "claude"}));
    let bot_sid = bot["session"].as_str().unwrap();
    let bot_gen = generation_of(&mut conn, bot_sid);
    let bot_ref = conn.call(json!({"op": "session.move", "session": bot_sid, "generation": bot_gen, "dir": path(&beta)}));
    assert_eq!(protocol::refusal(&bot_ref), [""; 0]);
    assert_eq!(bot_ref["error"], "bot_pinned");
}

#[test]
fn project_migrate_moves_handoffs_board_bot_sessions_settings_tabs_and_survives_old_dir_deletion() {
    let folder = Folder::new();
    let projects = Folder::new();
    let old_dir = place(&projects, "old_proj");
    let new_dir = place(&projects, "new_proj");
    std::fs::create_dir_all(old_dir.join(".git")).unwrap();
    std::fs::create_dir_all(new_dir.join(".git")).unwrap();

    let (run, token) = three_with_http(&folder);
    let mut conn = run.conn();

    // 1. Seed Decision Board with a card
    let proj = conn.ok(json!({"op": "project.show", "dir": path(&old_dir)}));
    let pid = proj["project"].as_str().unwrap().to_string();
    let card = conn.ok(json!({"op": "board.card.put", "project": pid, "title": "Preserve board across migration", "body": "Must keep card #1"}));
    let card_id = card["card"].as_i64().unwrap();

    // 2. Seed pinned Bot + running codex session + disconnected claude session
    let bot = conn.ok(json!({"op": "bot.pin", "dir": path(&old_dir), "kind": "claude"}));
    let bot_id = bot["bot"].as_str().unwrap().to_string();
    let bot_sid = bot["session"].as_str().unwrap().to_string();
    let bot_gen = generation_of(&mut conn, &bot_sid);
    flows::says(&mut conn, &bot_sid, bot_gen, "bot hello");
    until_said(&run.log, &bot_sid, "bot hello");
    until_idle(&mut conn, &bot_sid);

    let (s_run, _) = flows::session_with_a_turn(&mut conn, &run.log, &old_dir, "claude", "active-claude");
    let (s_disc, _) = flows::session_with_a_turn(&mut conn, &run.log, &old_dir, "codex", "paused-codex");
    let disc_gen = generation_of(&mut conn, &s_disc);
    conn.ok(json!({"op": "session.close", "session": s_disc, "generation": disc_gen}));
    wait_until(|| conn.session(&s_disc)["state"] == "disconnected");

    // 3. Create a long transfer so a handoff file is created in `old_dir/.lico/doc/handoffs/` and recorded in `s_run`'s inbox (`given`)
    let long_payload = format!("MIGRATION_HANDOFF_TOKEN_987654 {}", "alpha ".repeat(1500));
    let sent = conn.ok(json!({"op": "transfer.send", "from": bot_sid, "to": s_run, "kind": "text", "text": long_payload}));
    assert_eq!(sent["delivery"], "file", "{sent}");
    until_idle(&mut conn, &s_run);

    // 4. Seed host settings + terminal tab tagged with `old_dir`
    conn.ok(json!({
        "op": "settings.set",
        "last_cwd": path(&old_dir),
        "dir_history": [{"cwd": path(&old_dir), "global": false, "page": 0}],
        "dir_history_idx": 0,
        "dir_bookmarks": [{"cwd": path(&old_dir), "global": false, "page": 0, "label": "MyProj"}]
    }));
    let term = conn.ok(json!({"op": "terminal.open", "cwd": path(&old_dir), "workspace": path(&old_dir)}));
    let tab_id = term["tab"].as_str().unwrap().to_string();

    // 5. HTTP `/v1` refuses both new socket-only operations
    for req in [
        json!({"op": "session.move", "session": s_run, "generation": 1, "dir": path(&new_dir)}),
        json!({"op": "project.migrate", "from": path(&old_dir), "dir": path(&new_dir)}),
    ] {
        let (st, body) = http::api(run.http_port.unwrap(), &token, "POST", "/v1", Some(req.clone()));
        assert!(st == 400 && body["error"] == "bad_request", "{req} -> {st} {body}");
    }

    // 6. Dry-run preview reports everything accurately and writes nothing
    let dry = valid(&mut conn, json!({"op": "project.migrate", "from": path(&old_dir), "dir": path(&new_dir), "dry_run": true, "archive": false}));
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["ready"], true);
    assert_eq!(dry["project"], pid);
    assert_eq!(dry["board_moved"], true);
    assert!(dry["handoffs"]["copied"].as_u64().unwrap() >= 1, "{dry}");
    assert!(dry["handoffs"]["entries_rewritten"].as_u64().unwrap() >= 1, "{dry}");
    assert_eq!(dry["bots"].as_array().unwrap().len(), 1, "{dry}");
    assert_eq!(dry["sessions"].as_array().unwrap().len(), 2, "{dry}");
    assert!(!new_dir.join(".lico/doc/handoffs").exists(), "dry_run must not write handoffs");

    // 7. Full migration via CLI (`lico project migrate`)
    let migrated = printed(&run, &["project", "migrate", path(&old_dir), path(&new_dir), "--no-archive"]);
    assert_eq!(protocol::reply("project.migrate", &migrated), [""; 0]);
    assert_eq!(migrated["dry_run"], false);
    assert_eq!(migrated["ready"], true);
    assert_eq!(migrated["project"], pid);
    assert_eq!(migrated["project_dir"], path(&new_dir));
    assert_eq!(migrated["board_moved"], true);
    assert!(migrated["handoffs"]["copied"].as_u64().unwrap() >= 1, "{migrated}");
    assert!(migrated["handoffs"]["inboxes_updated"].as_u64().unwrap() >= 1, "{migrated}");
    assert_eq!(migrated["bots"].as_array().unwrap().len(), 1);
    assert_eq!(migrated["sessions"].as_array().unwrap().len(), 2);
    assert_eq!(migrated["settings_updated"], true);
    assert_eq!(migrated["workspace_tabs_updated"], 1);
    assert_eq!(migrated["archive"], "skipped");

    // Verify handoff directory permissions & `.gitignore`
    let new_handoffs = new_dir.join(".lico/doc/handoffs");
    assert_eq!(mode(&new_handoffs), 0o700);
    assert!(std::fs::read_to_string(new_handoffs.join(".gitignore")).unwrap().lines().any(|l| l == "*"));

    // 8. Delete `old_dir` completely — everything must still work from `new_dir`!
    std::fs::remove_dir_all(&old_dir).unwrap();

    // Verify `read_handoff` via MCP ToolDoor on `s_run` reads the rewritten migrated handoff file
    let given_file = folder.join("handoff").join(&s_run).join("given");
    let rewritten_path = std::fs::read_to_string(&given_file).unwrap().lines().last().unwrap().to_string();
    assert!(rewritten_path.starts_with(path(&new_dir)), "{rewritten_path}");
    let result = ToolDoor::of(folder.path(), &s_run).tool("read_handoff", json!({"path": rewritten_path}));
    let text = result["content"][0]["text"].as_str().unwrap_or("");
    assert!(result["isError"] != true && text.contains("MIGRATION_HANDOFF_TOKEN_987654"), "{result}");

    // Verify Decision Board kept exact same project id and card #1 under `new_dir`
    let new_proj = conn.ok(json!({"op": "project.show", "dir": path(&new_dir)}));
    assert_eq!(new_proj["project"], pid);
    let cards = conn.ok(json!({"op": "board.cards", "dir": path(&new_dir)}));
    assert!(cards["cards"].as_array().unwrap().iter().any(|c| c["card"] == card_id && c["title"] == "Preserve board across migration"), "{cards}");

    // Verify Bot, sessions (disconnected stays disconnected!), settings, and terminal workspace tag
    let bot_row = conn.ok(json!({"op": "bot.list"}))["bots"].as_array().unwrap().iter().find(|b| b["bot"] == bot_id).cloned().unwrap();
    assert_eq!(bot_row["dir"], path(&new_dir));
    assert_eq!(bot_row["former"], json!([path(&old_dir)]));
    assert_eq!(conn.session(&s_run)["cwd"], path(&new_dir));
    assert_eq!(conn.session(&s_run)["state"], "running");
    assert_eq!(conn.session(&s_disc)["cwd"], path(&new_dir));
    assert_eq!(conn.session(&s_disc)["state"], "disconnected");

    let status = conn.ok(json!({"op": "status"}));
    assert_eq!(status["settings"]["last_cwd"], path(&new_dir));
    assert_eq!(status["settings"]["dir_history"][0]["cwd"], path(&new_dir));
    assert_eq!(status["settings"]["dir_bookmarks"][0]["cwd"], path(&new_dir));

    let terms = conn.ok(json!({"op": "terminal.list"}));
    let tab_row = terms["terminals"].as_array().unwrap().iter().find(|t| t["tab"] == tab_id).unwrap();
    assert_eq!(tab_row["workspace"], path(&new_dir));

    // 9. Idempotent second run changes nothing
    let again = valid(&mut conn, json!({"op": "project.migrate", "from": path(&old_dir), "dir": path(&new_dir), "archive": false}));
    assert_eq!(again["board_moved"], false);
    assert_eq!(again["bots"].as_array().unwrap().len(), 0);
    assert_eq!(again["sessions"].as_array().unwrap().len(), 0);
}

#[test]
fn project_migrate_refuses_collision_and_busy_and_recovers_after_manual_mv() {
    let folder = Folder::new();
    let dir_a = place(&folder, "proj_a");
    let dir_b = place(&folder, "proj_b");
    std::fs::create_dir_all(dir_a.join(".git")).unwrap();
    std::fs::create_dir_all(dir_b.join(".git")).unwrap();

    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();

    let pa = conn.ok(json!({"op": "project.show", "dir": path(&dir_a)}))["project"].as_str().unwrap().to_string();
    let _pb = conn.ok(json!({"op": "project.show", "dir": path(&dir_b)}));
    let (sid, _) = flows::session_with_a_turn(&mut conn, &run.log, &dir_a, "claude", "alpha-claude");

    // 1. Collision with existing board at `dir_b` refuses before any writes
    let coll = conn.call(json!({"op": "project.migrate", "from": path(&dir_a), "dir": path(&dir_b), "archive": false}));
    assert_eq!(protocol::refusal(&coll), [""; 0]);
    assert_eq!(coll["error"], "project_exists");
    assert_eq!(conn.session(&sid)["cwd"], path(&dir_a));

    // 2. Busy session reports `ready: false` in `dry_run` and refuses `busy` in real run with zero writes
    let dir_c = place(&folder, "proj_c");
    std::fs::create_dir_all(dir_c.join(".git")).unwrap();
    let sgen = generation_of(&mut conn, &sid);
    conn.ok(json!({"op": "input", "session": sid, "generation": sgen, "request_id": "slow-mig", "text": "slow:20"}));
    until_said(&run.log, &sid, "tick 1");

    let dry_busy = valid(&mut conn, json!({"op": "project.migrate", "from": path(&dir_a), "dir": path(&dir_c), "dry_run": true, "archive": false}));
    assert_eq!(dry_busy["ready"], false);
    assert_eq!(dry_busy["blocking"], json!([{"session": sid, "reason": "busy"}]));

    let busy_err = conn.call(json!({"op": "project.migrate", "from": path(&dir_a), "dir": path(&dir_c), "archive": false}));
    assert_eq!(protocol::refusal(&busy_err), [""; 0]);
    assert_eq!(busy_err["error"], "busy");
    assert_eq!(conn.session(&sid)["cwd"], path(&dir_a));

    until_said(&run.log, &sid, "tick 19");
    until_idle(&mut conn, &sid);

    // 3. Recovery path: user already ran `mv proj_a proj_moved` before calling `project.migrate`
    let moved_dir = folder.join("proj_moved");
    std::fs::rename(&dir_a, &moved_dir).unwrap();
    let moved_canon = moved_dir.canonicalize().unwrap();
    let rec = valid(&mut conn, json!({"op": "project.migrate", "from": path(&dir_a), "dir": path(&moved_canon), "archive": false}));
    assert_eq!(rec["project"], pa);
    assert_eq!(rec["board_moved"], true);
    assert_eq!(rec["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(conn.session(&sid)["cwd"], path(&moved_canon));
    assert_eq!(conn.ok(json!({"op": "project.show", "dir": path(&moved_canon)}))["project"], pa);
}
