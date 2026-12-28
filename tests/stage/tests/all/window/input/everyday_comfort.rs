//! Everyday comfort (M02-P06, M31-P07x, M33-P20): git worktree sessions (`WT-01`, `WT-02`, `SF-07`),
//! background attention marks and desktop notifications (`NT-01`, `NT-02`), notification clicks, and conversation search (`SR-01`, `SR-02`).

use lico_stage::accounts::account;
use lico_stage::menus::VIEW;
use lico_stage::{centre, claude_args, folders_of, host, new_session, protocol, received, wait_for, wait_until, Desk, Folder, Start};
use serde_json::{json, Value};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn init_git_repo(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(path)
            .args(args)
            .env_clear()
            .envs([
                ("PATH", "/usr/bin:/bin"),
                ("LANG", "C.UTF-8"),
                ("GIT_AUTHOR_NAME", "t"),
                ("GIT_AUTHOR_EMAIL", "t@e"),
                ("GIT_COMMITTER_NAME", "t"),
                ("GIT_COMMITTER_EMAIL", "t@e"),
            ])
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    git(&["init", "-b", "main"]);
    std::fs::write(path.join("README.txt"), "tracked\n").unwrap();
    git(&["add", "README.txt"]);
    git(&["commit", "-m", "init"]);
    path.canonicalize().unwrap()
}

/// The number shown before a session's name in `list_text`, which Alt+digit uses.
fn shown_number(list_text: &str, name: &str) -> usize {
    for line in list_text.lines() {
        let rest = line.strip_prefix(['\u{2022}', '>', ' ']).unwrap_or(line);
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            continue;
        }
        if let Some(tail) = rest[digits.len()..].strip_prefix(&format!(" {name}")) {
            if tail.is_empty() || tail.chars().next().is_some_and(|c| !c.is_alphanumeric() && c != '_') {
                return digits.parse().unwrap();
            }
        }
    }
    panic!("no numbered row for {name:?} in:\n{list_text}");
}

fn write_script(path: &Path, body: &str) -> PathBuf {
    lico_testkit::stand_in(path, body);
    path.to_path_buf()
}

fn clicked_notices_stub(dir: &Path) -> PathBuf {
    write_script(&dir.join("clicked.sh"), "#!/bin/sh\ncase \"$*\" in *\"'worker' finished\"*) echo default;; esac\n")
}

fn read_notifications(log: &Path) -> Vec<Vec<String>> {
    let Ok(text) = std::fs::read_to_string(log) else { return Vec::new() };
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').map(str::to_string).collect()).collect()
}

#[test]
fn worktree_lifecycle_cli_desktop_notifications_and_parent_repo_safety() {
    let folder = Folder::new();
    let root = folder.path().canonicalize().unwrap();
    let repo = init_git_repo(&root.join("repo"));
    let repo_s = repo.to_str().unwrap();
    std::fs::write(repo.join("parent_untracked.txt"), "keep-me\n").unwrap();
    let plain = root.join("plain_dir");
    std::fs::create_dir(&plain).unwrap();
    let notify_log = root.join("notify.log");
    let stub = write_script(&root.join("notify_stub.sh"), &format!("#!/bin/sh\nprintf '%s\\t%s\\t%s\\t%s\\n' \"$1\" \"$2\" \"$3\" \"$4\" >> '{}'\n", notify_log.display()));

    let host = host(&folder, Start::default().args(claude_args(&folder)).env("LICO_NOTIFY_BIN", &stub));
    let mut conn = host.conn();
    let acc = account(&mut conn, "claude", "Work");

    // Protocol v1 validation on folder.git
    let fg_yes = conn.call(json!({"op": "folder.git", "cwd": repo_s}));
    let fg_no = conn.call(json!({"op": "folder.git", "cwd": plain}));
    assert!(protocol::reply("folder.git", &fg_yes).is_empty() && fg_yes["is_git"] == true && fg_yes["repo"] == repo_s, "{fg_yes}");
    assert!(protocol::reply("folder.git", &fg_no).is_empty() && fg_no["is_git"] == false, "{fg_no}");

    // Refusals: non-git folder, existing branch, invalid branch
    assert_eq!(conn.call(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": plain, "worktree_branch": "feat/a"}))["error"], "not_git_repo");
    assert_eq!(conn.call(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": repo_s, "worktree_branch": "main"}))["error"], "branch_exists");
    assert_eq!(conn.call(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": repo_s, "worktree_branch": "-bad"}))["error"], "bad_request");

    // CLI worktree creation
    let created = host.cli(&["session", "create", "--kind", "claude", "--account", &acc, "--cwd", repo_s, "--worktree", "feat/cli-wt", "--name", "cli-wt"]);
    assert!(created.status.success(), "{}{}", String::from_utf8_lossy(&created.stdout), String::from_utf8_lossy(&created.stderr));
    let sid = serde_json::from_slice::<Value>(&created.stdout).unwrap()["session"].as_str().unwrap().to_string();
    let wt_dir = root.join("workspaces/worktrees").join(&sid);
    assert!(wt_dir.is_dir() && wt_dir.parent().unwrap().metadata().unwrap().mode() & 0o777 == 0o700);
    wait_until(|| folders_of(&folder, "claude").iter().any(|dir| dir == wt_dir.to_str().unwrap()));

    let st = conn.call(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st), Vec::<String>::new());
    let entry = st["sessions"].as_array().unwrap().iter().find(|s| s["session"] == sid.as_str()).unwrap();
    assert_eq!(entry["worktree"], json!({"repo": repo_s, "branch": "feat/cli-wt", "exists": true}));
    let opts = conn.call(json!({"op": "session.options"}));
    assert!(opts["recent"] == json!([repo_s]) && opts["last"]["cwd"] == repo_s, "{opts}");

    // A project folder names the first session opened there without a name (M33-P20)
    let seat = root.join("seat");
    std::fs::create_dir(&seat).unwrap();
    std::fs::write(seat.join("agent_project.json"), r#"{"version": 1, "code": "RTM", "role": "RTM-Critique", "title": "RTM-Critique"}"#).unwrap();
    let told = conn.call(json!({"op": "folder.git", "cwd": seat}));
    assert!(protocol::reply("folder.git", &told).is_empty() && told["project"] == "RTM-Critique" && fg_no.get("project").is_none(), "{told}");
    for expected in [Some("RTM-Critique"), None] {
        let sat = conn.ok(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": seat}));
        let sat_id = sat["session"].as_str().unwrap();
        assert_eq!(conn.session(sat_id).get("name").and_then(Value::as_str), expected, "first gets project name, second beside it gets none");
    }

    // First turn so session can be closed cleanly later
    conn.ok(json!({"op": "input", "session": sid, "generation": 1, "request_id": "r1", "text": "hello"}));
    wait_until(|| {
        let now = conn.session(&sid);
        now["activity"] == "idle" && now["finished_seq"].as_i64() >= Some(0)
    });

    // Dirty worktree refuses removal without --force-dirty, leaves process and files intact
    std::fs::write(wt_dir.join("dirty.txt"), "uncommitted\n").unwrap();
    let refused_close = host.cli(&["session", "close", &sid, "--remove-worktree"]);
    assert!(refused_close.status.code() == Some(2) && String::from_utf8_lossy(&refused_close.stdout).contains("worktree_dirty"));
    assert!(conn.session(&sid)["state"] == "running" && wt_dir.join("dirty.txt").exists());

    // Close keeping worktree succeeds and preserves dirty file
    let kept_close = host.cli(&["session", "close", &sid, "--keep-worktree"]);
    assert!(kept_close.status.success(), "{}{}", String::from_utf8_lossy(&kept_close.stdout), String::from_utf8_lossy(&kept_close.stderr));
    assert!(conn.session(&sid)["state"] == "disconnected" && wt_dir.join("dirty.txt").exists());

    // Delete without --force-dirty refuses; with --force-dirty removes worktree, keeps branch and parent repo untouched
    let refused_del = host.cli(&["session", "delete", &sid, "--remove-worktree"]);
    assert!(refused_del.status.code() == Some(2) && String::from_utf8_lossy(&refused_del.stdout).contains("worktree_dirty"));
    let forced_del = host.cli(&["session", "delete", &sid, "--remove-worktree", "--force-dirty"]);
    assert!(forced_del.status.success(), "{}{}", String::from_utf8_lossy(&forced_del.stdout), String::from_utf8_lossy(&forced_del.stderr));
    assert!(!wt_dir.exists());
    assert!(Command::new("git").args(["-C", repo_s, "rev-parse", "--verify", "refs/heads/feat/cli-wt"]).output().unwrap().status.success());
    let porcelain = String::from_utf8(Command::new("git").args(["-C", repo_s, "status", "--porcelain"]).output().unwrap().stdout).unwrap();
    assert!(std::fs::read_to_string(repo.join("parent_untracked.txt")).unwrap() == "keep-me\n" && porcelain.contains("?? parent_untracked.txt"));

    // Desktop notifications (no GUI attached) + CLI settings toggle (`NT-02`, `SF-02`, `SF-03`)
    let (nsid, ngen) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "default", "name": "worker-alpha"}));
    let canary = "SUPER_SECRET_CANARY_991";
    conn.ok(json!({"op": "input", "session": nsid, "generation": ngen, "request_id": "n1", "text": canary}));
    let notes = wait_for(|| {
        let matched: Vec<_> = read_notifications(&notify_log).into_iter().filter(|r| r.last().is_some_and(|s| s.contains("worker-alpha"))).collect();
        (!matched.is_empty()).then_some(matched)
    });
    let last = notes.last().unwrap();
    assert!(last.len() >= 2 && last[last.len() - 2] == "Lico" && last[last.len() - 1] == "'worker-alpha' finished", "{last:?}");
    assert!(!std::fs::read_to_string(&notify_log).unwrap().contains(canary));

    // Attaching a GUI view suppresses desktop notifications
    let att = conn.ok(json!({"op": "view.attach", "session": nsid, "kind": "gui"}));
    let before = read_notifications(&notify_log).len();
    conn.ok(json!({"op": "input", "session": nsid, "generation": ngen, "request_id": "n2", "text": "quiet-turn"}));
    wait_until(|| conn.session(&nsid)["finished_seq"].as_i64() >= Some(4));
    std::thread::sleep(Duration::from_millis(120)); // let hostd finish post-turn notification check before detaching
    assert_eq!(read_notifications(&notify_log).len(), before);
    conn.ok(json!({"op": "view.detach", "view": att["view"]}));

    // Turning notifications off via CLI persists 0600 settings.json and suppresses notifications even without GUI
    assert!(host.cli(&["settings", "--notifications", "off"]).status.success());
    let shown: Value = serde_json::from_slice(&host.cli(&["settings"]).stdout).unwrap();
    assert_eq!(shown["settings"]["notifications"], false);
    assert_eq!(root.join("settings.json").metadata().unwrap().mode() & 0o777, 0o600);
    conn.ok(json!({"op": "input", "session": nsid, "generation": ngen, "request_id": "n3", "text": "muted-turn"}));
    wait_until(|| conn.session(&nsid)["finished_seq"].as_i64() >= Some(6));
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(read_notifications(&notify_log).len(), before);

    // Re-enabling notifications fires on approval needed too
    assert!(host.cli(&["settings", "--notifications", "on"]).status.success());
    conn.ok(json!({"op": "input", "session": nsid, "generation": ngen, "request_id": "n4", "text": "fixture"}));
    let all = wait_for(|| {
        let rows = read_notifications(&notify_log);
        (rows.len() > before).then_some(rows)
    });
    let last = all.last().unwrap();
    assert!(last.len() >= 2 && last[last.len() - 2] == "Lico" && last[last.len() - 1] == "'worker-alpha' needs approval", "{last:?}");
}

#[test]
fn product_window_worktree_attention_marks_and_conversation_search() {
    let desk = Desk::new();
    let root = desk.folder.path().canonicalize().unwrap();
    let repo = init_git_repo(&root.join("repo"));
    let repo_s = repo.to_str().unwrap();
    std::fs::write(repo.join("keep_me.txt"), "untouched\n").unwrap();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let acct = account(&mut conn, "claude", "Work");
    let window = desk.open();

    // 1. GUI worktree start + dirty-worktree confirmation (`WT-01`, `WT-02`)
    window.open_form();
    window.type_text(repo_s);
    window.until(|u| u["input"] == repo_s);
    window.key("Tab");
    let form = window.when(|u| Some(u["panel"]["form"].clone()).filter(|f| f["is_git"] == true && f["focus"] == "Worktree"));
    assert_eq!(form["worktree"], false);
    window.keys(&["space", "Tab"]);
    window.until(|u| u["panel"]["form"]["worktree"] == true && u["panel"]["form"]["focus"] == "Branch");
    window.type_text("feat/gui-wt");
    window.until(|u| u["input"] == "feat/gui-wt");
    window.key("Tab");
    window.until(|u| u["panel"]["form"]["focus"] == "Name");
    window.type_text("gui-wt");
    window.until(|u| u["input"] == "gui-wt");
    window.key("Return");
    let ui = window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|r| r.len() == 1));
    let wt_sid = ui["selected"].as_str().unwrap().to_string();
    assert!(ui["list_text"].as_str().unwrap().contains("(wt)") && ui["rows"][0]["worktree"]["branch"] == "feat/gui-wt", "{ui}");
    let wt_dir = desk.state().join("workspaces/worktrees").join(&wt_sid);
    wait_until(|| wt_dir.is_dir());

    conn.ok(json!({"op": "input", "session": wt_sid, "generation": 1, "request_id": "w1", "text": "hi"}));
    wait_until(|| conn.session(&wt_sid)["activity"] == "idle");
    std::fs::write(wt_dir.join("uncommitted.txt"), "dirty\n").unwrap();
    window.key("ctrl+shift+w");
    assert_eq!(window.when(|u| Some(u["panel"].clone()).filter(Value::is_object))["title"], "Close worktree session");
    window.key("r");
    let dirty_panel = window.when(|u| Some(u["panel"].clone()).filter(|p| p["title"] == "Uncommitted changes in worktree"));
    assert!(dirty_panel["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.starts_with("D  "))), "{dirty_panel}");
    window.key("d");
    window.until(|u| u["panel"].is_null() && !wt_dir.exists());
    assert_eq!(std::fs::read_to_string(repo.join("keep_me.txt")).unwrap(), "untouched\n");
    assert!(Command::new("git").args(["-C", repo_s, "rev-parse", "--verify", "refs/heads/feat/gui-wt"]).output().unwrap().status.success());

    // 2. Background attention (`NT-01`) and View menu notification toggle (`NT-02`)
    let (s_front, g_front) = new_session(&mut conn, "claude", json!({"account": acct, "mode": "auto", "name": "front"}));
    let (s_back, g_back) = new_session(&mut conn, "claude", json!({"account": acct, "mode": "auto", "name": "back"}));
    window.send("load");
    let u_init = window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 3));
    let front_idx = shown_number(u_init["list_text"].as_str().unwrap(), "front");
    assert!(matches!(front_idx, 1 | 2), "running sessions sort ahead of closed gui-wt (#3): {front_idx}");
    window.key(&format!("alt+{front_idx}"));
    window.until(|u| u["selected"] == s_front.as_str());

    // `stall` writes output without finishing the turn -> must NOT mark unread.
    let end_stall = PathBuf::from(format!("{}.end", received(&desk.folder, "claude").display()));
    let _ = std::fs::remove_file(&end_stall);
    conn.ok(json!({"op": "input", "session": s_back, "generation": g_back, "request_id": "b1", "text": "stall"}));
    wait_until(|| {
        let now = conn.session(&s_back);
        now["seq"].as_i64() >= Some(1) && now["activity"] == "working"
    });
    window.send("load");
    let mid_ui = window.until(|u| u["rows"].as_array().is_some_and(|rows| rows.iter().any(|r| r["session"] == s_back.as_str() && r["activity"] == "working")));
    let back_row = mid_ui["rows"].as_array().unwrap().iter().find(|r| r["session"] == s_back.as_str()).unwrap();
    assert!(back_row["unread"] == false && !mid_ui["list_text"].as_str().unwrap().contains('\u{2022}') && !window.title().contains("[finished]"));

    // Finishing the turn shows unread dot `•` and `[finished]` X11 title.
    std::fs::write(&end_stall, "ok\n").unwrap();
    wait_until(|| conn.session(&s_back)["activity"] == "idle");
    window.send("load");
    let attn_ui = window.until(|u| u["rows"].as_array().is_some_and(|rows| rows.iter().any(|r| r["session"] == s_back.as_str() && r["unread"] == true)));
    let list_text = attn_ui["list_text"].as_str().unwrap();
    let back_idx = shown_number(list_text, "back");
    assert!(list_text.contains(&format!("\u{2022}{back_idx} back")), "{list_text}");
    let title_now = wait_for(|| Some(window.title()).filter(|t| t.ends_with(" [finished]")));
    assert!(title_now.starts_with("Lico "), "{title_now}");

    // Switching to s_back clears unread mark and restores base window title.
    window.key(&format!("alt+{back_idx}"));
    let cleared_ui = window.until(|u| {
        u["selected"] == s_back.as_str() && u["rows"].as_array().is_some_and(|rows| rows.iter().any(|r| r["session"] == s_back.as_str() && r["unread"] == false))
    });
    assert!(!cleared_ui["list_text"].as_str().unwrap().contains('\u{2022}'));
    wait_until(|| !window.title().ends_with(" [finished]"));

    // View/More menu toggles Desktop notifications off.
    window.menu_click(VIEW, "Desktop notifications: on");
    window.until(|u| u["settings"]["notifications"] == false);

    // 3. Conversation search (`Ctrl+F`) & cross-session search (`Ctrl+Shift+F`) (`SR-01`, `SR-02`)
    let mut many = vec!["ANCIENT_NEEDLE_42".to_string()];
    many.extend((0..55).map(|i| format!("padding line {i}")));
    conn.ok(json!({"op": "input", "session": s_front, "generation": g_front, "request_id": "f1", "text": format!("say:{}", json!(many))}));
    conn.ok(json!({"op": "input", "session": s_back, "generation": g_back, "request_id": "b2", "text": "CROSS_SESSION_77"}));
    wait_until(|| {
        let f = conn.session(&s_front);
        let b = conn.session(&s_back);
        f["seq"].as_i64() >= Some(56) && f["activity"] == "idle" && b["activity"] == "idle"
    });

    let sr = conn.call(json!({"op": "session.search", "query": "CROSS_SESSION_77"}));
    assert!(protocol::reply("session.search", &sr).is_empty() && sr["total"].as_u64() >= Some(1), "{sr}");
    let cli_sr = window.cli(&["search", "ANCIENT_NEEDLE_42"]);
    assert!(cli_sr.status.success() && String::from_utf8_lossy(&cli_sr.stdout).contains("ANCIENT_NEEDLE_42"));

    window.send("load");
    let front_idx2 = shown_number(window.ui()["list_text"].as_str().unwrap(), "front");
    window.key(&format!("alt+{front_idx2}"));
    window.until(|u| u["selected"] == s_front.as_str());
    window.type_text("keep my draft");
    window.until(|u| u["input"] == "keep my draft");
    window.key("ctrl+f");
    window.until(|u| u["search"]["scope"] == "session");
    window.type_text("ANCIENT_NEEDLE_42");
    let found_ui = window.until(|u| u["search"]["count"].as_u64() >= Some(1) && u["scroll"].as_u64() > Some(0));
    let shown: String = window.lines().into_iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>().join("\n");
    assert!(shown.contains("ANCIENT_NEEDLE_42") && found_ui["input"] == "keep my draft");
    window.key("Escape");
    window.until(|u| u["search"].is_null());
    assert_eq!(window.ui()["input"], "keep my draft");

    window.key("ctrl+shift+f");
    window.until(|u| u["search"]["scope"] == "all");
    window.type_text("CROSS_SESSION_77");
    let jumped = window.until(|u| u["selected"] == s_back.as_str() && u["search"]["count"].as_u64() >= Some(1));
    assert_eq!(jumped["search"]["current"]["session"], s_back.as_str());
    let shown: String = window.lines().into_iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>().join("\n");
    assert!(shown.contains("CROSS_SESSION_77"));
}

#[test]
fn a_click_on_the_notice_of_a_session_brings_the_window_to_that_session() {
    let desk = Desk::new();
    let stub = clicked_notices_stub(desk.folder.path());
    desk.set("LICO_NOTIFY_BIN", &stub);
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let (worker, generation) = new_session(&mut conn, "claude", json!({"name": "worker"}));
    let (front, _) = new_session(&mut conn, "claude", json!({"name": "front"}));
    let window = desk.open();

    window.click(centre(&window.tab(&front)["rect"]));
    window.until(|u| u["selected"] == front.as_str());
    conn.ok(json!({"op": "input", "session": worker, "generation": generation, "request_id": "r1", "text": "hello"}));
    window.until(|u| u["selected"] == worker.as_str());
    assert_eq!(conn.ok(json!({"op": "status"}))["opened"]["session"], worker.as_str());

    window.click(centre(&window.tab(&front)["rect"]));
    window.until(|u| u["selected"] == front.as_str());
    window.send("load");
    std::thread::sleep(Duration::from_millis(1500)); // prove one click opens it only once
    assert_eq!(window.ui()["selected"], front.as_str(), "one click opens it once");
}

#[test]
fn a_click_on_the_notice_starts_a_window_when_there_is_none() {
    let folder = Folder::new();
    let told = folder.join("window.txt");
    let window_stub = write_script(&folder.join("lico_stub.sh"), &format!("#!/bin/sh\nprintf '%s ' \"$@\" >> '{}'\n", told.display()));
    let clicked = clicked_notices_stub(folder.path());
    let host = host(
        &folder,
        Start::default()
            .args(claude_args(&folder))
            .args(["--job-bin", window_stub.to_str().unwrap()])
            .env("LICO_NOTIFY_BIN", &clicked),
    );
    let mut conn = host.conn();
    let (worker, generation) = new_session(&mut conn, "claude", json!({"name": "worker"}));
    conn.ok(json!({"op": "input", "session": worker, "generation": generation, "request_id": "r1", "text": "hello"}));
    let want = format!("gui --socket {} ", host.socket.display());
    wait_until(|| std::fs::read_to_string(&told).ok().as_deref() == Some(want.as_str()));
    assert_eq!(conn.ok(json!({"op": "status"}))["settings"]["last_session"], worker.as_str(), "the window opens on that session");
}
