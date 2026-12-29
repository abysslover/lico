//! Host replacement & in-place renewal (`M02-P01-S04`, `M31-P12`): a newer window replaces an older host (stop+resume or `host.renew` in place), waits for running turns/sign-ins,
//! cleans up old providers & helpers, handles half-line/old-host/handover edge cases, coordinates two windows racing, and follows a replacement started by another window.

use lico_stage::http::ToolDoor;
use lico_stage::{accounts, build, host, http, menus, new_session, proc, repo, sent, wait_for, wait_until, wait_upto, Conn, Desk, Folder, Programs, Start, Window};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

fn stand_in_bin() -> PathBuf {
    std::env::current_exe().unwrap().ancestors().skip(1).map(|p| p.join("lico-stand-in")).find(|p| p.exists()).expect("lico-stand-in built")
}

pub fn fnv(path: &Path) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in std::fs::read(path).unwrap() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn lico_bin() -> PathBuf {
    build().join("lico")
}

fn lico_build() -> String {
    static ONCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| fnv(&lico_bin())).clone()
}

pub fn older_build(folder: &Folder) -> PathBuf {
    let dir = folder.folder("older");
    let out = dir.join("lico");
    lico_testkit::copied(&lico_bin(), &out);
    lico_testkit::copied(&build().join("lico-synth-agent"), &dir.join("lico-synth-agent"));
    std::fs::OpenOptions::new().append(true).open(&out).unwrap().write_all(&[0]).unwrap();
    out
}

fn restarted(old: Option<&str>, n: Option<usize>) -> String {
    let was = old.filter(|o| !o.is_empty()).map_or("an older build", |o| &o[..8]);
    let head = format!("Restarted the host (new build {}, was {was})", &lico_build()[..8]);
    n.map_or(head.clone(), |n| format!("{head}; resumed {n} sessions."))
}

fn updated(old: &str, n: usize) -> String {
    format!("Updated the host (new build {}, was {}); {n} session{} on.", &lico_build()[..8], &old[..8], if n == 1 { " goes" } else { "s go" })
}

fn fake_provider(folder: &Folder, kind: &str, fixture: &str) -> PathBuf {
    let dir = folder.folder("bin");
    let body = format!(
        "#!/bin/sh\nexec '{}' {kind} --received '{}' --fixture '{}' \"$@\"\n",
        stand_in_bin().display(),
        folder.join(&format!("{kind}_received.txt")).display(),
        repo().join("tests/fixtures").join(fixture).display()
    );
    lico_testkit::stand_in(&dir.join(kind), &body);
    dir
}

fn fake_codex(folder: &Folder) -> PathBuf {
    fake_provider(folder, "codex", "codex_app_server/turn_with_approval.json")
}

fn fake_claude(folder: &Folder) -> PathBuf {
    fake_provider(folder, "claude", "claude_stream/turn_with_permission.json")
}

fn fake_old_host(folder: &Folder) -> PathBuf {
    let script = folder.folder("fake").join("host");
    lico_testkit::stand_in(&script, &format!("#!/bin/sh\nexec '{}' old-host \"$@\"\n", stand_in_bin().display()));
    script
}

pub fn try_status(socket: &Path) -> Option<Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    stream.write_all(b"{\"op\":\"status\"}\n").ok()?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).ok()?;
    let v: Value = serde_json::from_str(&line).ok()?;
    (v["ok"] == 1).then_some(v)
}

fn sessions_of(socket: &Path) -> HashMap<String, Value> {
    try_status(socket).and_then(|s| s["sessions"].as_array().cloned()).into_iter().flatten().map(|s| (s["session"].as_str().unwrap().to_string(), s)).collect()
}

/// One session as the host tells it now; null when the host is not there or does not know it (yet).
fn session_of(socket: &Path, id: &str) -> Value {
    sessions_of(socket).remove(id).unwrap_or_default()
}

fn registered_of(desk: &Desk) -> HashMap<String, Value> {
    let Ok(text) = std::fs::read_to_string(desk.state().join("registry/sessions.json")) else { return HashMap::new() };
    let Ok(val) = serde_json::from_str::<Value>(&text) else { return HashMap::new() };
    val["sessions"].as_array().into_iter().flatten().map(|e| (e["session"].as_str().unwrap().to_string(), e.clone())).collect()
}

fn alive(pid: i32) -> bool {
    !proc::ended(pid)
}

struct KillPids(Vec<i32>);
impl Drop for KillPids {
    fn drop(&mut self) {
        for &p in &self.0 {
            if alive(p) {
                proc::signal(p, libc::SIGKILL);
            }
        }
    }
}

fn children_of(parent: i32) -> Vec<i32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else { continue };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else { continue };
        if stat.rsplit_once(") ").and_then(|(_, r)| r.split_whitespace().nth(1)).and_then(|s| s.parse::<i32>().ok()) == Some(parent) {
            found.push(pid);
        }
    }
    found.sort();
    found
}

fn host_processes(socket: &Path) -> Vec<i32> {
    let needle = socket.to_string_lossy().into_owned();
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else { continue };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else { continue };
        if stat.rsplit_once(") ").and_then(|(_, r)| r.chars().next()) == Some('Z') {
            continue;
        }
        let Ok(cmd) = std::fs::read(entry.path().join("cmdline")) else { continue };
        let words: Vec<&[u8]> = cmd.split(|b| *b == 0).collect();
        if words.contains(&b"host".as_slice()) && words.contains(&needle.as_bytes()) {
            found.push(pid);
        }
    }
    found
}

fn lines_of(conn: &mut Conn, session: &str) -> Vec<String> {
    conn.ok(json!({"op": "snapshot", "session": session}))["lines"].as_array().unwrap().iter().filter_map(|l| l[1].as_str().map(str::to_string)).collect()
}

fn wait_header(w: &Window, needle: &str, secs: u64) {
    wait_upto(Duration::from_secs(secs), || w.ui()["header"].as_str().is_some_and(|h| h.contains(needle)).then_some(()));
}

fn wait_build(socket: &Path, old_pid: Option<i32>, want: &str, secs: u64) {
    wait_upto(Duration::from_secs(secs), || {
        let s = try_status(socket)?;
        (old_pid.is_none_or(|p| s["pid"].as_i64() != Some(i64::from(p))) && s["build"] == want).then_some(())
    });
}

fn wait_running(socket: &Path, ids: &[(String, i64)], secs: u64) {
    wait_upto(Duration::from_secs(secs), || {
        let cur = sessions_of(socket);
        ids.iter().all(|(id, _)| cur.get(id).is_some_and(|e| e["state"] == "running")).then_some(())
    });
}

fn make_sessions(desk: &Desk, count: usize, crashed: usize, mode: Option<&str>) -> (Vec<(String, i64)>, Vec<(String, i64)>) {
    let mut conn = desk.conn();
    let extra = mode.map_or_else(|| json!({}), |m| json!({"mode": m}));
    let made: Vec<_> = (0..count).map(|_| new_session(&mut conn, "codex", extra.clone())).collect();
    let gone: Vec<_> = (0..crashed).map(|_| new_session(&mut conn, "codex", extra.clone())).collect();
    for (sid, generation) in &gone {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "c-1", "text": "crash"}));
    }
    wait_upto(Duration::from_secs(15), || {
        let reg = registered_of(desk);
        made.iter().chain(&gone).all(|(s, _)| reg.get(s).and_then(|e| e["provider_session"].as_str()).is_some()).then_some(())
    });
    wait_upto(Duration::from_secs(15), || {
        let cur = sessions_of(&desk.socket);
        gone.iter().all(|(s, _)| cur.get(s).is_some_and(|e| e["state"] == "disconnected")).then_some(())
    });
    (made, gone)
}

fn renew(conn: &mut Conn, to: &Path, build_over: Option<&str>, to_over: Option<&str>) -> Value {
    let build = build_over.map(str::to_string).unwrap_or_else(|| conn.ok(json!({"op": "status"}))["build"].as_str().unwrap().to_string());
    let to_id = to_over.map(str::to_string).unwrap_or_else(|| fnv(to));
    conn.call(json!({"op": "host.renew", "build": build, "exe": to, "to": to_id}))
}

fn answers(socket: &Path, expected_build: &str) -> Option<Conn> {
    (try_status(socket)?["build"] == expected_build).then(|| Conn::new(socket))
}

fn stopped() -> Vec<OsString> {
    vec!["--no-renew".into()]
}

#[test]
fn a_window_of_a_newer_build_replaces_the_host_by_itself_and_resumes_the_sessions_that_were_alive() {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    let old_build = fnv(&old_bin);
    desk.path_first(&fake_codex(&desk.folder));
    desk.host_of(&old_bin, 0, &stopped());
    let old_pid = desk.host_pid().unwrap();
    let (made, crashed) = make_sessions(&desk, 2, 1, None);
    let providers_before = children_of(old_pid);
    assert!(providers_before.len() >= 2);

    let w = desk.open();
    wait_build(&desk.socket, Some(old_pid), &lico_build(), 30);
    assert!(!alive(old_pid));
    wait_running(&desk.socket, &made, 30);
    let found = sessions_of(&desk.socket);
    for (sid, generation) in &made {
        assert_eq!(found[sid]["generation"], generation + 1);
    }
    assert!(found[&crashed[0].0]["state"] == "disconnected" && found[&crashed[0].0]["generation"] == crashed[0].1);
    wait_header(&w, &restarted(Some(&old_build), Some(2)), 15);
    wait_until(|| providers_before.iter().all(|p| !alive(*p)));
    assert_eq!(children_of(try_status(&desk.socket).unwrap()["pid"].as_i64().unwrap() as i32).len(), 2);

    let mut conn = desk.conn();
    for (sid, generation) in &made {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation + 1, "request_id": "after", "text": "after the update"}));
    }
    wait_upto(Duration::from_secs(15), || made.iter().all(|(s, _)| lines_of(&mut conn, s).iter().any(|l| l.contains("echo: after the update"))).then_some(()));
}

#[test]
fn a_host_becomes_the_newer_build_in_place_and_every_program_goes_on_with_its_turn_and_its_approval() {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    let old_build = fnv(&old_bin);
    desk.path_first(&fake_codex(&desk.folder));
    desk.host_of(&old_bin, 0, &[]);
    let old_pid = desk.host_pid().unwrap();
    let (made, _) = make_sessions(&desk, 3, 0, Some("default"));
    let (slow, asks, idle) = (&made[0], &made[1], &made[2]);
    let mut conn = desk.conn();
    conn.ok(json!({"op": "input", "session": slow.0, "generation": slow.1, "request_id": "t-1", "text": "slow:40"}));
    conn.ok(json!({"op": "input", "session": asks.0, "generation": asks.1, "request_id": "t-2", "text": "fixture"}));
    wait_upto(Duration::from_secs(15), || {
        let cur = sessions_of(&desk.socket);
        (cur.get(&slow.0)?["activity"] == "working" && cur.get(&asks.0)?["approvals"].as_array().is_some_and(|a| !a.is_empty())).then_some(())
    });
    let programs = children_of(old_pid);
    assert_eq!(programs.len(), 3);

    let w = desk.open();
    wait_build(&desk.socket, None, &lico_build(), 30);
    wait_header(&w, &updated(&old_build, 3), 15);
    assert_eq!(try_status(&desk.socket).unwrap()["pid"].as_i64(), Some(i64::from(old_pid)));
    assert_eq!(children_of(old_pid), programs);
    let found = sessions_of(&desk.socket);
    assert!(made.iter().all(|(s, g)| found[s]["generation"] == *g && found[s]["state"] == "running"));
    assert_eq!(found[&slow.0]["activity"], "working");

    let mut conn = desk.conn();
    for prompt in ["run: ls -la", "change files"] {
        let aid = wait_upto(Duration::from_secs(15), || {
            session_of(&desk.socket, &asks.0)["approvals"].as_array()?.iter().find(|a| a["prompt"].as_str().is_some_and(|p| p.starts_with(prompt)))?["approval_id"].as_i64()
        });
        conn.ok(json!({"op": "approval.answer", "session": asks.0, "generation": asks.1, "approval_id": aid, "answer": "allow"}));
    }
    wait_upto(Duration::from_secs(20), || {
        let cur = sessions_of(&desk.socket);
        made.iter().all(|(s, _)| cur[s]["activity"] == "idle").then_some(())
    });
    assert_eq!(conn.ok(json!({"op": "input", "session": slow.0, "generation": slow.1, "request_id": "t-1", "text": "slow:40"}))["duplicate"], true);
    conn.ok(json!({"op": "input", "session": idle.0, "generation": idle.1, "request_id": "after", "text": "after the update"}));
    wait_upto(Duration::from_secs(15), || lines_of(&mut conn, &idle.0).iter().any(|l| l.contains("echo: after the update")).then_some(()));
    for (sid, _) in &made {
        assert!(!lines_of(&mut conn, sid).iter().any(|l| l.contains("provider disconnected") || l.contains("| restart]")));
    }
}

#[test]
fn a_program_that_stops_in_the_middle_of_a_line_is_started_again_and_the_others_go_on() {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    let old_build = fnv(&old_bin);
    let half = desk.folder.join("half");
    std::fs::write(&half, "").unwrap();
    let dir = desk.folder.folder("bin");
    let body = format!(
        "#!/bin/sh\nif rm '{h}' 2>/dev/null; then ( while [ ! -e '{h}.now' ]; do sleep 0.05; done; printf '{{\"half\":' ) & fi\nexec '{}' codex --received '{}' --fixture '{}' \"$@\"\n",
        stand_in_bin().display(),
        desk.folder.join("codex_received.txt").display(),
        repo().join("tests/fixtures/codex_app_server/turn_with_approval.json").display(),
        h = half.display()
    );
    lico_testkit::stand_in(&dir.join("codex"), &body);
    desk.path_first(&dir);
    desk.host_of(&old_bin, 0, &[]);
    let old_pid = desk.host_pid().unwrap();
    let (made, _) = make_sessions(&desk, 2, 0, None);
    std::fs::write(format!("{}.now", half.display()), "").unwrap();
    std::thread::sleep(Duration::from_millis(300));

    let w = desk.open();
    let base = updated(&old_build, 1);
    wait_header(&w, &format!("{}; 1 session started again.", &base[..base.len() - 1]), 30);
    let found = sessions_of(&desk.socket);
    assert_eq!(try_status(&desk.socket).unwrap()["pid"].as_i64(), Some(i64::from(old_pid)));
    assert!(made.iter().all(|(s, _)| found[s]["state"] == "running"));
    assert_eq!((&found[&made[0].0]["generation"], &found[&made[1].0]["generation"]), (&json!(made[0].1 + 1), &json!(made[1].1)));
    assert_eq!(children_of(old_pid).len(), 2);
}

#[test]
fn a_terminal_and_the_tool_connection_and_the_loopback_door_are_the_same_after_the_change() {
    let folder = Folder::new();
    let token_file = folder.join("token");
    let other = older_build(&folder);
    let other_build = fnv(&other);
    let programs = Programs::new().with(&folder, "claude", &[]).with(&folder, "agy", &[]).args(&folder);
    let run = host(&folder, Start { sessions: 1, history: 0, ..Start::default() }.args(programs).args(["--http-port", "auto", "--http-token-file"]).arg(&token_file));
    let mut conn = run.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"name": "lead"}));
    let (agy, first) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    conn.ok(json!({"op": "input", "session": agy, "generation": first, "request_id": "a-0", "text": "alpha"}));
    wait_upto(Duration::from_secs(15), || lines_of(&mut conn, &agy).iter().any(|l| l.contains("echo: alpha")).then_some(()));

    let door = ToolDoor::of(folder.path(), &sid);
    let tab = conn.ok(json!({"op": "terminal.open", "cwd": folder.path(), "shell": "/bin/sh"}))["tab"].as_str().unwrap().to_string();
    let shown = |c: &mut Conn| c.ok(json!({"op": "terminal.text", "tab": tab, "from": [0, 0], "to": [1000, 0]}))["text"].as_str().unwrap().to_string();
    conn.ok(json!({"op": "terminal.input", "tab": tab, "text": "cd / && printf 'be%s\\n' fore && X=kept\r"}));
    wait_upto(Duration::from_secs(15), || shown(&mut conn).contains("before").then_some(()));

    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    let port = run.http_port.unwrap();
    let kids: BTreeSet<i32> = wait_upto(Duration::from_secs(15), || Some(children_of(run.pid).into_iter().collect::<BTreeSet<_>>()).filter(|k| k.len() == 4));

    assert_eq!(renew(&mut conn, &other, None, None)["renewing"], true);
    let mut conn = wait_upto(Duration::from_secs(20), || answers(&run.socket, &other_build));
    let now = conn.ok(json!({"op": "status"}));
    assert_eq!(now["pid"].as_i64(), Some(i64::from(run.pid)));
    let sids: BTreeSet<&str> = now["sessions"].as_array().unwrap().iter().filter_map(|s| s["session"].as_str()).collect();
    assert_eq!(sids, BTreeSet::from([sid.as_str(), agy.as_str()]));
    assert_eq!(kids.difference(&children_of(run.pid).into_iter().collect()).count(), 1);

    conn.ok(json!({"op": "terminal.input", "tab": tab, "text": "echo $X-$PWD\r"}));
    wait_upto(Duration::from_secs(15), || { let t = shown(&mut conn); (t.contains("kept-/") && t.contains("before")).then_some(()) });
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "r-1", "text": "after"}));
    wait_upto(Duration::from_secs(15), || lines_of(&mut conn, &sid).iter().any(|l| l.contains("echo: after")).then_some(()));
    conn.ok(json!({"op": "input", "session": agy, "generation": first, "request_id": "a-1", "text": "beta"}));
    wait_upto(Duration::from_secs(15), || lines_of(&mut conn, &agy).iter().any(|l| l.contains("echo: beta")).then_some(()));

    let (mcp_st, mcp_body) = door.rpc("tools/list", None, Some(1), &[]);
    assert!(mcp_st == 200 && mcp_body["result"]["tools"].as_array().is_some_and(|t| !t.is_empty()));
    assert_eq!(http::api(port, &token, "GET", "/v1/capabilities", None).0, 200);

    assert_eq!(renew(&mut conn, &lico_bin(), None, None)["renewing"], true);
    let mut conn = wait_upto(Duration::from_secs(20), || answers(&run.socket, &lico_build()));
    wait_upto(Duration::from_secs(15), || shown(&mut conn).contains("before").then_some(()));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "r-2", "text": "twice"}));
    wait_upto(Duration::from_secs(15), || lines_of(&mut conn, &sid).iter().any(|l| l.contains("echo: twice")).then_some(()));
    conn.ok(json!({"op": "host.stop", "force": true}));
    wait_until(|| !alive(run.pid) && kids.iter().all(|p| !alive(*p)));
}

#[test]
fn a_renewal_that_cannot_be_done_is_refused_before_anything_is_touched() {
    let folder = Folder::new();
    let run = host(&folder, Start { sessions: 1, history: 0, ..Start::default() });
    let mut conn = run.conn();
    let before = conn.ok(json!({"op": "status"}));
    assert_eq!(before["renews"], 1);
    assert_eq!(renew(&mut conn, &lico_bin(), Some("0000000000000000"), None)["error"], "build_changed");
    assert_eq!(renew(&mut conn, Path::new("/bin/true"), None, None)["error"], "option_unavailable");
    assert_eq!(renew(&mut conn, &lico_bin(), None, Some("0000000000000000"))["error"], "option_unavailable");
    assert_eq!(conn.refused(json!({"op": "host.renew", "build": before["build"], "exe": "lico", "to": lico_build()})), "bad_request");
    let after = conn.ok(json!({"op": "status"}));
    assert_eq!((&after["pid"], &after["build"], after["sessions"].as_array().unwrap().len()), (&before["pid"], &before["build"], 1));
    assert_eq!(after["sessions"][0]["state"], "running");
}

#[test]
fn the_stop_that_names_a_build_only_stops_that_build() {
    let folder = Folder::new();
    let run = host(&folder, Start::default());
    let mut conn = run.conn();
    let build = conn.ok(json!({"op": "status"}))["build"].as_str().unwrap().to_string();
    assert_eq!(conn.refused(json!({"op": "host.stop", "force": true, "build": "0000000000000000"})), "build_changed");
    assert_eq!(conn.ok(json!({"op": "status"}))["build"], build);
    conn.ok(json!({"op": "host.stop", "force": true, "build": build}));
    wait_until(|| !alive(run.pid));
}

#[test]
fn a_disconnected_session_is_resumed_from_the_window_by_the_menu_entry_and_by_ctrl_r() {
    let desk = Desk::new();
    desk.path_first(&fake_codex(&desk.folder));
    desk.host(0, &[]);
    let (made, crashed) = make_sessions(&desk, 1, 1, None);
    let (running, gone) = (&made[0], &crashed[0]);

    let w = desk.open();
    wait_upto(Duration::from_secs(15), || (w.ui()["rows"].as_array().is_some_and(|r| r.len() == 2)).then_some(()));
    w.key("alt+1");
    let entry = w.menu_entry(menus::SESSION, "Resume session");
    assert!(entry["key"] == "Ctrl+R" && entry["enabled"] == false && entry["reason"] == "the session is running", "{entry}");
    w.close_menu();

    let order: Vec<String> = w.ui()["rows"].as_array().unwrap().iter().map(|r| r["session"].as_str().unwrap().to_string()).collect();
    let gone_idx = order.iter().position(|s| s == &gone.0).unwrap() + 1;
    w.key(&format!("alt+{gone_idx}"));
    let entry = w.menu_entry(menus::SESSION, "Resume session");
    assert!(entry["enabled"] == true && entry["reason"].is_null(), "{entry}");
    w.close_menu();
    w.key("ctrl+r");

    wait_upto(Duration::from_secs(15), || (session_of(&desk.socket, &gone.0)["state"] == "running").then_some(()));
    let cur = sessions_of(&desk.socket);
    assert_eq!((&cur[&gone.0]["generation"], &cur[&running.0]["generation"]), (&json!(gone.1 + 1), &json!(running.1)));
    w.until(|u| u["rows"].as_array().unwrap().iter().any(|r| r["session"] == gone.0.as_str() && r["state"] == "running")); // (the host knows it before the window does)
    let entry = w.menu_entry(menus::SESSION, "Resume session");
    assert!(entry["enabled"] == false && entry["reason"] == "the session is running", "{entry}");
    w.close_menu();
}

fn start_turn(desk: &Desk, count: usize, tenths: u32) -> Vec<(String, i64)> {
    let (made, _) = make_sessions(desk, count, 0, None);
    desk.conn().ok(json!({"op": "input", "session": made[0].0, "generation": made[0].1, "request_id": "t-1", "text": format!("slow:{tenths}")}));
    wait_upto(Duration::from_secs(15), || (session_of(&desk.socket, &made[0].0)["activity"] == "working").then_some(()));
    made
}

#[test]
fn a_running_turn_is_waited_for_and_then_the_host_is_replaced_without_cutting_it() {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    let old_build = fnv(&old_bin);
    desk.path_first(&fake_codex(&desk.folder)).set("LICO_UPDATE_TURN_WAIT_MS", "30000");
    desk.host_of(&old_bin, 0, &stopped());
    let old_pid = desk.host_pid().unwrap();
    start_turn(&desk, 2, 15);

    let w = desk.open();
    wait_header(&w, "after the running turn", 10);
    assert!(alive(old_pid) && try_status(&desk.socket).unwrap()["pid"].as_i64() == Some(i64::from(old_pid)));
    wait_upto(Duration::from_secs(30), || try_status(&desk.socket).is_some_and(|s| s["pid"].as_i64() != Some(i64::from(old_pid))).then_some(()));
    wait_header(&w, &restarted(Some(&old_build), Some(2)), 30);
    assert!(!w.ui()["header"].as_str().unwrap().contains("interrupted"));
}

#[test]
fn a_turn_that_does_not_end_is_cut_after_the_limit_and_the_session_is_told_to_go_on_and_the_line_counts_it() {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    let old_build = fnv(&old_bin);
    desk.path_first(&fake_codex(&desk.folder)).set("LICO_UPDATE_TURN_WAIT_MS", "600");
    desk.host_of(&old_bin, 0, &stopped());
    let old_pid = desk.host_pid().unwrap();
    let made = start_turn(&desk, 2, 1200);

    let w = desk.open();
    wait_build(&desk.socket, Some(old_pid), &lico_build(), 30);
    wait_header(&w, &format!("{}; resumed 2 sessions; 1 turn was interrupted and goes on by itself.", restarted(Some(&old_build), None)), 30);
    let found = session_of(&desk.socket, &made[0].0);
    assert!(found["state"] == "running" && found["generation"] == made[0].1 + 1);
    let mut conn = desk.conn();
    wait_upto(Duration::from_secs(15), || lines_of(&mut conn, &made[0].0).iter().any(|l| l.contains("| restart]") && l.contains("echo: [from lico |")).then_some(()));
    assert!(!lines_of(&mut conn, &made[1].0).iter().any(|l| l.contains("| restart]")));
}

#[test]
fn what_waited_for_the_end_of_a_turn_is_sent_again_to_the_program_that_is_started_in_its_place() {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    desk.path_first(&fake_claude(&desk.folder)).set("LICO_UPDATE_TURN_WAIT_MS", "600");
    desk.host_of(&old_bin, 0, &stopped());
    let old_pid = desk.host_pid().unwrap();

    let mut conn = desk.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"name": "lead"}));
    for (n, words) in ["hello", "stall", "/compact", "and my words"].into_iter().enumerate() {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": format!("w-{n}"), "text": words}));
        if n == 0 {
            wait_until(|| { let s = session_of(&desk.socket, &sid); s["activity"] == "idle" && s["finished_seq"].is_i64() });
        }
    }
    wait_until(|| session_of(&desk.socket, &sid)["compaction"] == "waits");
    wait_until(|| registered_of(&desk).get(&sid).and_then(|e| e["waiting"].as_array()).is_some_and(|a| a.len() == 2));

    let _w = desk.open();
    wait_build(&desk.socket, Some(old_pid), &lico_build(), 30);
    let mut conn = desk.conn();
    wait_upto(Duration::from_secs(30), || lines_of(&mut conn, &sid).iter().any(|l| l.starts_with("[compacted]")).then_some(()));
    wait_upto(Duration::from_secs(15), || lines_of(&mut conn, &sid).iter().any(|l| l.contains("echo: and my words")).then_some(()));
    let shown = lines_of(&mut conn, &sid);
    assert_eq!(shown.iter().filter(|l| l.as_str() == "[sent again] the 2 inputs that waited when the program was started again").count(), 1);
    assert_eq!(shown.iter().filter(|l| l.starts_with(">> /compact")).count(), 1);

    let user_texts = || -> Vec<String> {
        sent(&desk.folder, "claude")
            .into_iter()
            .filter(|m| m["type"] == "user")
            .map(|m| m["message"]["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect::<String>())
            .collect()
    };
    wait_upto(Duration::from_secs(15), || user_texts().last().is_some_and(|t| t.contains("| restart]")).then_some(()));
    let all = user_texts();
    assert!(all.len() >= 3 && all[all.len() - 3] == "/compact" && all[all.len() - 2] == "and my words" && all[all.len() - 1].contains("| restart]"), "{all:?}");
    wait_until(|| registered_of(&desk).get(&sid).is_some_and(|e| e["waiting"].as_array().is_none_or(Vec::is_empty)) && sessions_of(&desk.socket).get(&sid).is_some_and(|s| s.get("compaction").is_none()));
}

#[test]
fn an_approval_that_was_waiting_is_not_kept_and_the_line_says_so() {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    let old_build = fnv(&old_bin);
    desk.path_first(&fake_codex(&desk.folder)).set("LICO_UPDATE_TURN_WAIT_MS", "600");
    desk.host_of(&old_bin, 0, &stopped());
    let old_pid = desk.host_pid().unwrap();
    let (made, _) = make_sessions(&desk, 1, 0, Some("default"));
    desk.conn().ok(json!({"op": "input", "session": made[0].0, "generation": made[0].1, "request_id": "a-1", "text": "fixture"}));
    wait_upto(Duration::from_secs(15), || session_of(&desk.socket, &made[0].0)["approvals"].as_array().is_some_and(|a| !a.is_empty()).then_some(()));

    let w = desk.open();
    wait_build(&desk.socket, Some(old_pid), &lico_build(), 30);
    let expect = format!("{}; resumed 1 session; 1 turn was interrupted and goes on by itself; 1 approval waiting for an answer was not kept.", restarted(Some(&old_build), None));
    wait_header(&w, &expect, 30);
    assert!(sessions_of(&desk.socket).get(&made[0].0).is_some_and(|s| s["approvals"].as_array().is_none_or(Vec::is_empty)));
}

fn start_sign_in(desk: &Desk, old_bin: &Path, wait_ms: &str) -> (i32, String) {
    desk.set("LICO_UPDATE_LOGIN_WAIT_MS", wait_ms);
    let mut args = accounts::login_args(&["login", "code"]);
    args.extend(stopped());
    desk.host_of(old_bin, 0, &args);
    let old_pid = desk.host_pid().unwrap();
    let mut conn = desk.conn();
    let acc = accounts::account(&mut conn, "codex", "Work");
    conn.ok(json!({"op": "account.login.start", "account": acc}));
    wait_upto(Duration::from_secs(15), || (conn.ok(json!({"op": "account.login.status", "account": acc}))["needs_code"] == true).then_some(()));
    (old_pid, acc)
}

#[test]
fn a_sign_in_in_progress_keeps_the_host_and_the_line_says_why() {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    let (old_pid, acc) = start_sign_in(&desk, &old_bin, "600");
    let w = desk.open();
    wait_header(&w, "a sign-in was still in progress", 15);
    let header = w.ui()["header"].as_str().unwrap().to_string();
    assert!(header.contains("was not replaced") && header.contains("lico host stop"), "{header}");
    assert!(alive(old_pid) && try_status(&desk.socket).unwrap()["pid"].as_i64() == Some(i64::from(old_pid)));
    assert_eq!(desk.conn().ok(json!({"op": "account.login.status", "account": acc}))["state"], "code");
}

#[test]
fn a_sign_in_that_ends_during_the_wait_lets_the_replacement_go_on() {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    let old_build = fnv(&old_bin);
    let (old_pid, acc) = start_sign_in(&desk, &old_bin, "30000");
    let w = desk.open();
    wait_header(&w, "after the sign-in in progress", 15);
    assert!(alive(old_pid));
    desk.conn().ok(json!({"op": "account.login.input", "account": acc, "code": "CANARYCODE9"}));
    wait_build(&desk.socket, Some(old_pid), &lico_build(), 30);
    wait_header(&w, &restarted(Some(&old_build), Some(0)), 15);
}

fn check_helpers_ended(how: &str) {
    let desk = Desk::new();
    let note = desk.folder.join("provider.pids");
    desk.set("FAKE_HOST_BUILD", "00000000000000aa").set("FAKE_HOST_PROVIDER", &note);
    if how == "host.stop" {
        desk.set("FAKE_HOST_STOP", "exit");
    }
    let old_bin = fake_old_host(&desk.folder);
    desk.host_of(&old_bin, 0, &[]);
    let old_pid = desk.host_pid().unwrap();
    let (child, helper) = wait_for(|| {
        let text = std::fs::read_to_string(&note).ok()?;
        let mut nums = text.split_whitespace().filter_map(|s| s.parse::<i32>().ok());
        Some((nums.next()?, nums.next()?))
    });
    assert!(alive(child) && alive(helper));
    let _guard = KillPids(vec![child, helper]);

    let w = desk.open();
    wait_build(&desk.socket, None, &lico_build(), 30);
    wait_until(|| !alive(child) && !alive(helper));
    assert!(!alive(old_pid) && alive(std::process::id() as i32) && w.alive());
    wait_header(&w, &restarted(Some("00000000000000aa"), Some(0)), 15);
    assert!(!w.ui()["header"].as_str().unwrap().contains("could not be ended"));
}

#[test]
fn the_helpers_of_a_provider_that_died_with_its_old_host_are_ended_too_host_stop() {
    check_helpers_ended("host.stop");
}

#[test]
fn the_helpers_of_a_provider_that_died_with_its_old_host_are_ended_too_sigterm() {
    check_helpers_ended("sigterm");
}

#[test]
fn a_host_too_old_for_host_stop_is_ended_by_the_pid_its_status_named_and_replaced() {
    let desk = Desk::new();
    let child_file = desk.folder.join("child.pid");
    desk.set("FAKE_HOST_BUILD", "none").set("FAKE_HOST_CHILD", &child_file);
    let old_bin = fake_old_host(&desk.folder);
    desk.host_of(&old_bin, 0, &[]);
    let old_pid = desk.host_pid().unwrap();
    let leftover: i32 = wait_for(|| std::fs::read_to_string(&child_file).ok()?.trim().parse().ok());
    assert!(alive(leftover));
    let _guard = KillPids(vec![leftover]);

    let w = desk.open();
    wait_upto(Duration::from_secs(15), || (!alive(old_pid)).then_some(()));
    wait_build(&desk.socket, None, &lico_build(), 20);
    wait_header(&w, &restarted(None, Some(0)), 15);
    assert!(!alive(leftover));
}

#[test]
fn stopping_a_host_ends_its_providers_and_what_they_started_instead_of_leaving_them_to_finish_their_turn() {
    let folder = Folder::new();
    let tool = folder.join("tool.pid");
    let tool_str = tool.to_string_lossy().into_owned();
    let args = Programs::new().with(&folder, "codex", &["--survive-eof", "--grandchild", &tool_str]).args(&folder);
    let run = host(&folder, Start { sessions: 0, history: 0, ..Start::default() }.args(args));
    let mut conn = run.conn();
    new_session(&mut conn, "codex", json!({}));
    let started: i32 = wait_for(|| std::fs::read_to_string(&tool).ok()?.trim().parse().ok());
    let providers = children_of(run.pid);
    assert!(providers.len() == 1 && alive(providers[0]) && alive(started));
    let _guard = KillPids(vec![providers[0], started]);
    conn.ok(json!({"op": "host.stop", "force": true}));
    wait_until(|| !alive(run.pid));
    wait_upto(Duration::from_secs(5), || (!alive(providers[0]) && !alive(started)).then_some(()));
}

#[test]
fn a_host_that_ends_without_an_answer_is_not_called_replaced_by_another_window() {
    let desk = Desk::new();
    desk.set("FAKE_HOST_BUILD", "00000000000000aa").set("FAKE_HOST_STOP", "die");
    desk.host_of(&fake_old_host(&desk.folder), 0, &[]);
    let w = desk.open();
    wait_build(&desk.socket, None, &lico_build(), 30);
    wait_header(&w, "The host ended and a new one answers (new build).", 15);
    assert!(!w.ui()["header"].as_str().unwrap().contains("another window"));
}

#[test]
fn a_host_that_still_listens_for_a_moment_after_it_was_told_to_end_is_waited_for_and_replaced() {
    let desk = Desk::new();
    desk.set("FAKE_HOST_BUILD", "00000000000000aa").set("FAKE_HOST_STOP", "linger");
    desk.host_of(&fake_old_host(&desk.folder), 0, &[]);
    let w = desk.open();
    wait_build(&desk.socket, None, &lico_build(), 30);
    wait_header(&w, "The host ended and a new one answers (new build).", 15);
    assert!(!w.ui()["header"].as_str().unwrap().contains("could not be ended"));
}

#[test]
fn a_host_that_another_window_replaced_at_once_is_still_a_host_this_window_ended() {
    let desk = Desk::new();
    desk.set("FAKE_HOST_BUILD", "00000000000000aa").set("FAKE_HOST_STOP", "handover").set("FAKE_HOST_SUCCESSOR", lico_build()).set("FAKE_HOST_LIFETIME", "60");
    desk.host_of(&fake_old_host(&desk.folder), 0, &[]);
    let old_pid = desk.host_pid().unwrap();
    let w = desk.open();
    wait_build(&desk.socket, None, &lico_build(), 30);
    let new_pid = try_status(&desk.socket).unwrap()["pid"].as_i64().unwrap() as i32;
    let _guard = KillPids(vec![new_pid]);
    wait_header(&w, &restarted(Some("00000000000000aa"), Some(0)), 15);
    assert!(new_pid != old_pid && !alive(old_pid));
}

#[test]
fn a_bad_request_to_session_create_says_the_host_is_an_older_build() {
    let desk = Desk::new();
    desk.set("FAKE_HOST_BUILD", lico_build()).set("FAKE_HOST_ERROR", "bad_request");
    desk.host_of(&fake_old_host(&desk.folder), 0, &[]);
    let w = desk.open();
    w.open_form();
    w.key("Return");
    let body: Vec<String> = w.ui()["panel"]["body"].as_array().unwrap().iter().filter_map(|l| l.as_str().map(str::to_string)).collect();
    assert!(body.iter().any(|l| l.contains("The session was not started. The host does not understand this request: it is an older build.")), "{body:?}");
    assert!(!body.iter().any(|l| l.contains("bad_request")), "{body:?}");
}

fn check_two_windows(in_place: bool) {
    let desk = Desk::new();
    let old_bin = older_build(&desk.folder);
    let old_build = fnv(&old_bin);
    desk.path_first(&fake_codex(&desk.folder)).set("LICO_UPDATE_TURN_WAIT_MS", "30000");
    let env = if in_place { vec![] } else { stopped() };
    desk.host_of(&old_bin, 0, &env);
    let old_pid = desk.host_pid().unwrap();
    let made = start_turn(&desk, 2, 12);

    // the other window is started in the same instant, and neither is waited for before the other
    let mut second = desk.command(&["gui"]);
    second.stdout(Stdio::null()).stderr(Stdio::null());
    let _second = proc::Proc::start(second);
    let w1 = desk.open();
    wait_upto(Duration::from_secs(40), || {
        let s = try_status(&desk.socket)?;
        ((s["pid"].as_i64() == Some(i64::from(old_pid))) == in_place && s["build"] == lico_build()).then_some(())
    });
    wait_running(&desk.socket, &made, 40);
    std::thread::sleep(Duration::from_millis(400));
    let found = sessions_of(&desk.socket);
    let delta = i64::from(!in_place);
    for (sid, generation) in &made {
        assert_eq!(found[sid]["generation"], generation + delta);
    }
    assert!(alive(old_pid) == in_place && host_processes(&desk.socket).len() == 1);
    let done = if in_place { updated(&old_build, 2) } else { restarted(Some(&old_build), Some(2)) };
    wait_upto(Duration::from_secs(20), || {
        let h = w1.ui()["header"].as_str().unwrap_or("").to_string();
        (h.contains(&done) || h.contains("replaced by another window") || h.contains("The host ended and a new one answers")).then_some(())
    });
}

#[test]
fn two_windows_at_once_make_one_host_and_one_set_of_resumes_stopped() {
    check_two_windows(false);
}

#[test]
fn two_windows_at_once_make_one_host_and_one_set_of_resumes_in_place() {
    check_two_windows(true);
}

fn check_already_open_follows(in_place: bool) {
    let desk = Desk::new();
    let newer = older_build(&desk.folder);
    let newer_build = fnv(&newer);
    desk.path_first(&fake_codex(&desk.folder));
    let env = if in_place { vec![] } else { stopped() };
    desk.host(0, &env);
    let h1 = desk.host_pid().unwrap();
    let (made, _) = make_sessions(&desk, 2, 0, None);

    let a = desk.open();
    wait_upto(Duration::from_secs(15), || (a.ui()["rows"].as_array().is_some_and(|r| r.len() == 2)).then_some(()));
    assert!(try_status(&desk.socket).unwrap()["pid"].as_i64() == Some(i64::from(h1)) && !a.ui()["header"].as_str().unwrap().contains("Restarted"));

    let _b = desk.open_with(&newer);
    wait_build(&desk.socket, None, &newer_build, 40);
    let h2 = try_status(&desk.socket).unwrap()["pid"].as_i64().unwrap() as i32;
    assert_eq!(h2 == h1, in_place);
    let more = i64::from(!in_place);
    wait_running(&desk.socket, &made, 40);
    let mut expected_gens: Vec<i64> = made.iter().map(|(_, g)| g + more).collect();
    expected_gens.sort();
    wait_upto(Duration::from_secs(20), || {
        let mut gens: Vec<i64> = a.ui()["rows"].as_array()?.iter().filter_map(|r| r["generation"].as_i64()).collect();
        gens.sort();
        (gens == expected_gens).then_some(())
    });
    wait_header(&a, "The host was replaced; this window is attached to the new one.", 20);
    std::thread::sleep(Duration::from_millis(600));
    assert!(try_status(&desk.socket).unwrap()["pid"].as_i64() == Some(i64::from(h2)) && alive(h1) == in_place && host_processes(&desk.socket).len() == 1 && a.alive());
    let cur = sessions_of(&desk.socket);
    for (sid, generation) in &made {
        assert_eq!(cur[sid]["generation"], generation + more);
    }
}

#[test]
fn a_window_that_is_already_open_follows_a_host_that_another_window_replaced_and_starts_nothing_stopped() {
    check_already_open_follows(false);
}

#[test]
fn a_window_that_is_already_open_follows_a_host_that_another_window_replaced_and_starts_nothing_in_place() {
    check_already_open_follows(true);
}
