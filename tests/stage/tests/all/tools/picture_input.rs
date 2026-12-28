//! M02-P04 S05a: the host side of a pasted picture (`picture.slot`, `input` attachment, Claude/Codex/agy image blocks, HTTP refusal, cleanup; `XF-05`, `SF-04`).

use lico_stage::pictures::{forged_head, make_png};
use super::mode;
use lico_stage::agy::agy_host;
use lico_stage::http::api;
use lico_stage::{host, lines, new_session, sent, wait_for, wait_until, wait_upto, Conn, Folder, Host, Programs, Start};
use lico_util::base64::{base64_decode, base64_encode};
use serde_json::{json, Value};
use std::ffi::CString;
use std::fs::{FileTimes, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

const MIB3: usize = 3 * 1024 * 1024;
const HEAD_TEXT: &str = "see the picture";
static SEQ: AtomicU64 = AtomicU64::new(1);

fn valid_slot_name(name: &str) -> bool {
    name.len() == 36 && name.ends_with(".png") && name[..32].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn claude_host(folder: &Folder, extra: &[&str]) -> Host {
    let mut start = Start::default().args(Programs::new().with(folder, "claude", &[]).args(folder));
    for a in extra {
        start = start.arg(*a);
    }
    host(folder, start)
}

fn slot(conn: &mut Conn) -> (String, PathBuf) {
    let reply = conn.ok(json!({"op": "picture.slot"}));
    (reply["name"].as_str().unwrap().to_string(), PathBuf::from(reply["path"].as_str().unwrap()))
}

fn fill(path: &Path, data: &[u8]) {
    let mut f = OpenOptions::new().write(true).open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    f.write_all(data).unwrap();
}

fn padded(mut head: Vec<u8>, total: usize) -> Vec<u8> {
    let mut s: u64 = 0x517c_c1b7_2722_0a95 ^ (total as u64);
    head.reserve(total - head.len());
    while head.len() < total {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        head.push((s >> 24) as u8);
    }
    head
}

fn sent_users(folder: &Folder) -> Vec<Value> {
    sent(folder, "claude").into_iter().filter(|m| m["type"] == "user").collect()
}

fn user_text(m: &Value) -> String {
    m["message"]["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect()
}

fn pictures_sent(folder: &Folder) -> Vec<Value> {
    sent_users(folder).into_iter().filter(|m| m["message"]["content"].as_array().is_some_and(|a| a.iter().any(|b| b["type"] == "image"))).collect()
}

fn send(conn: &mut Conn, sid: &str, generation: i64, attachment: Option<Value>, text: &str, rid: Option<&str>) -> Value {
    let rid = rid.map(str::to_string).unwrap_or_else(|| format!("p-{}", SEQ.fetch_add(1, Ordering::Relaxed)));
    let mut req = json!({"op": "input", "session": sid, "generation": generation, "request_id": rid, "text": text});
    if let Some(att) = attachment {
        req["attachment"] = att;
    }
    conn.call(req)
}

fn status_kb(pid: i32, key: &str) -> u64 {
    let text = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    text.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|n| n.parse().ok()).unwrap()
}

#[test]
fn a_slot_is_an_empty_private_file_in_a_private_folder_nine_are_busy_and_old_ones_are_swept() {
    let folder = Folder::new();
    let mut h = claude_host(&folder, &[]);
    let mut conn = h.conn();
    let pasted = folder.join("pasted");
    let first = conn.call(json!({"op": "picture.slot"}));
    let mut keys: Vec<&String> = first.as_object().unwrap().keys().collect();
    keys.sort();
    assert!(keys == ["name", "ok", "path", "v"] && first["ok"] == 1, "{first}");
    let fname = first["name"].as_str().unwrap();
    let fpath = PathBuf::from(first["path"].as_str().unwrap());
    assert!(valid_slot_name(fname) && fpath.is_absolute() && fpath.file_name().and_then(|n| n.to_str()) == Some(fname));
    assert_eq!(fpath.parent().unwrap().canonicalize().unwrap(), pasted.canonicalize().unwrap());
    assert!((mode(&pasted), mode(&fpath), std::fs::metadata(&fpath).unwrap().len()) == (0o700, 0o600, 0));
    assert_eq!(conn.call(json!({"op": "picture.slot", "id": "x1"}))["id"], "x1");
    let mut names = std::collections::BTreeSet::from([fname.to_string()]);
    for _ in 0..5 {
        names.insert(slot(&mut conn).0);
    }
    assert_eq!(names.len(), 6);
    assert!(conn.call(json!({"op": "picture.slot"}))["ok"] == 1 && std::fs::read_dir(&pasted).unwrap().count() == 8);
    let busy = conn.call(json!({"op": "picture.slot"}));
    assert!(busy["ok"] == 0 && busy["error"] == "busy" && std::fs::read_dir(&pasted).unwrap().count() == 8, "{busy}");

    let old = SystemTime::now() - Duration::from_secs(660);
    OpenOptions::new().write(true).open(&fpath).unwrap().set_times(FileTimes::new().set_accessed(old).set_modified(old)).unwrap();
    let again = conn.call(json!({"op": "picture.slot"}));
    assert!(again["ok"] == 1 && !fpath.exists() && std::fs::read_dir(&pasted).unwrap().count() == 8, "{again}");

    for extra in [json!({"name": "x"}), json!({"path": "/x"}), json!({"attachment": &again["name"]}), json!({"session": "s"}), json!({"text": "t"})] {
        let mut req = json!({"op": "picture.slot"});
        req.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        assert_eq!(conn.call(req), json!({"v": 1, "ok": 0, "error": "bad_request"}));
    }

    std::fs::set_permissions(&pasted, std::fs::Permissions::from_mode(0o755)).unwrap();
    drop(conn);
    h.stop();
    assert!(std::fs::read_dir(&pasted).unwrap().count() > 0);
    let h2 = claude_host(&folder, &[]);
    assert!(std::fs::read_dir(&pasted).unwrap().count() == 0 && mode(&pasted) == 0o700);
    assert_eq!(h2.conn().call(json!({"op": "picture.slot"}))["ok"], 1);
}

#[test]
fn a_picture_goes_to_claude_before_the_text_the_file_is_removed_and_the_transcript_says_so() {
    let folder = Folder::new();
    let h = claude_host(&folder, &[]);
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    let (data, _) = make_png(40, 30, false);
    assert!(data.len() < 1500, "{}", data.len());
    let (name, path) = slot(&mut conn);
    fill(&path, &data);
    let reply = send(&mut conn, &sid, generation, Some(json!(name)), "what is in it?", Some("pic-1"));
    assert_eq!(reply, json!({"v": 1, "ok": 1, "session": sid, "request_id": "pic-1", "state": "accepted", "duplicate": false}));
    assert!(!path.exists(), "removed once it is sent");
    let msgs = wait_for(|| {
        let m = pictures_sent(&folder);
        (!m.is_empty()).then_some(m)
    });
    let content = msgs[0]["message"]["content"].as_array().unwrap();
    let types: Vec<&str> = content.iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["image", "text"]);
    assert_eq!(content[0]["source"], json!({"type": "base64", "media_type": "image/png", "data": base64_encode(&data)}));
    assert_eq!(base64_decode(content[0]["source"]["data"].as_str().unwrap()).as_deref(), Some(data.as_slice()));
    assert!(content[1]["text"] == "what is in it?" && user_text(&msgs[0]) == "what is in it?");
    let matched: Vec<String> = lines(&h.log, &sid).into_iter().filter(|l| l.starts_with(">>") && l.contains("what is in it?")).collect();
    assert_eq!(matched, [">> [picture 1 KiB] what is in it?"]);

    assert_eq!(send(&mut conn, &sid, generation, None, "plain", Some("plain-1"))["ok"], 1);
    wait_until(|| sent_users(&folder).iter().any(|m| user_text(m) == "plain"));
    let plain = sent_users(&folder).into_iter().find(|m| user_text(m) == "plain").unwrap();
    let ptypes: Vec<&str> = plain["message"]["content"].as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert!(ptypes == ["text"] && lines(&h.log, &sid).iter().any(|l| l == ">> plain"));
}

#[test]
fn the_base64_text_is_right_for_a_file_of_every_length_modulo_three() {
    let folder = Folder::new();
    let h = claude_host(&folder, &[]);
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    for extra in 0..3 {
        let data = padded(forged_head(40, 30), 1200 + extra);
        let (name, path) = slot(&mut conn);
        fill(&path, &data);
        let label = format!("mod three {extra}");
        assert_eq!(send(&mut conn, &sid, generation, Some(json!(name)), &label, None)["ok"], 1);
        let msg = wait_for(|| pictures_sent(&folder).into_iter().find(|m| user_text(m) == label));
        let coded = msg["message"]["content"][0]["source"]["data"].as_str().unwrap();
        assert_eq!(coded.matches('=').count(), (3 - data.len() % 3) % 3);
        assert_eq!(base64_decode(coded).as_deref(), Some(data.as_slice()));
    }
}

#[test]
fn exactly_three_mib_passes_and_a_big_picture_costs_the_host_little_memory_for_a_short_time() {
    let folder = Folder::new();
    let h = claude_host(&folder, &[]);
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    let data = padded(forged_head(40, 30), MIB3);
    let (name, path) = slot(&mut conn);
    fill(&path, &data);
    std::fs::write(format!("/proc/{}/clear_refs", h.pid), "5").unwrap();
    let before = status_kb(h.pid, "VmRSS:");
    let reply = send(&mut conn, &sid, generation, Some(json!(name)), "big one", Some("pic-big"));
    assert!(reply["ok"] == 1 && reply["state"] == "accepted", "{reply}");
    let msg = wait_upto(Duration::from_secs(20), || pictures_sent(&folder).into_iter().find(|m| user_text(m) == "big one"));
    assert_eq!(base64_decode(msg["message"]["content"][0]["source"]["data"].as_str().unwrap()).as_deref(), Some(data.as_slice()));
    std::thread::sleep(Duration::from_millis(500));
    let peak = status_kb(h.pid, "VmHWM:");
    let after = status_kb(h.pid, "VmRSS:");
    assert!(peak.saturating_sub(before) < 48 * 1024, "peak={peak} before={before}");
    assert!(after.saturating_sub(before) < 24 * 1024, "after={after} before={before}");
    assert!(!path.exists());
    let state = conn.call(json!({"op": "input.status", "session": sid, "request_id": "pic-big"}))["state"].as_str().unwrap().to_string();
    assert!(matches!(state.as_str(), "submitted" | "observed"), "{state}");
}

#[test]
fn every_refusal_has_its_word_removes_the_file_and_sends_nothing() {
    let folder = Folder::new();
    let h = claude_host(&folder, &[]);
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    let before = sent_users(&folder).len();
    let head = forged_head(40, 30);

    assert_eq!(send(&mut conn, &sid, generation, Some(json!(format!("{}.png", "0".repeat(32)))), HEAD_TEXT, None)["error"], "attachment_gone");
    let bads = [
        format!("../{}.png", "0".repeat(29)), format!("a/{}.png", "0".repeat(33)), format!("{}/.png", "0".repeat(31)),
        format!("{}..png", "0".repeat(32)), format!("{}.PNG", "0".repeat(32)), format!("{}.png", "A".repeat(32)),
        format!("{}.png", "0".repeat(31)), format!("{}.png", "0".repeat(33)), format!("{}.jpg", "0".repeat(32)),
        "0".repeat(32), String::new(), "/etc/passwd".into(), "..".into(), format!("{}.png\n", "0".repeat(32)),
    ];
    for bad in bads {
        let r = send(&mut conn, &sid, generation, Some(json!(bad)), HEAD_TEXT, None);
        assert!(r["ok"] == 0 && r["error"] == "bad_request", "{bad:?}: {r}");
    }
    assert_eq!(send(&mut conn, &sid, generation, Some(json!(7)), HEAD_TEXT, None)["error"], "bad_request");
    assert_eq!(send(&mut conn, &sid, generation, None, HEAD_TEXT, None)["ok"], 1);
    assert_eq!(send(&mut conn, &sid, generation, Some(json!(["x"])), HEAD_TEXT, None)["error"], "bad_request");
    wait_until(|| sent_users(&folder).len() == before + 1);
    let plain = sent_users(&folder).len();

    let mut cases = Vec::new();
    let mut check_case = |label: &str, word: &str, make: &dyn Fn(&Path)| {
        let (name, path) = slot(&mut conn);
        make(&path);
        let reply = send(&mut conn, &sid, generation, Some(json!(name)), &format!("refused {label}"), None);
        assert!(reply["ok"] == 0 && reply["error"] == word, "{label}: {reply}");
        assert!(std::fs::symlink_metadata(&path).is_err(), "{label}: file still exists");
        cases.push(reply["error"].as_str().unwrap().to_string());
    };
    check_case("empty", "bad_image", &|_| {});
    check_case("text", "bad_image", &|p| fill(p, b"this is a text file; it is long enough to be read, and it is no picture"));
    check_case("short", "bad_image", &|p| fill(p, &head[..7]));
    check_case("zero side", "bad_image", &|p| fill(p, &forged_head(0, 30)));
    check_case("wide", "bad_image", &|p| fill(p, &padded(forged_head(8001, 30), 2000)));
    check_case("high", "bad_image", &|p| fill(p, &padded(forged_head(30, 8001), 2000)));
    check_case("too big by one", "attachment_too_large", &|p| fill(p, &padded(head.clone(), MIB3 + 1)));
    check_case("much too big", "attachment_too_large", &|p| fill(p, &padded(head.clone(), MIB3 + 100_000)));

    let target = folder.join("target-of-a-link.png");
    let small = make_png(8, 8, false).0;
    std::fs::write(&target, &small).unwrap();
    check_case("link", "attachment_gone", &|p| {
        std::fs::remove_file(p).unwrap();
        std::os::unix::fs::symlink(&target, p).unwrap();
    });
    assert_eq!(std::fs::read(&target).unwrap(), small);
    check_case("folder", "attachment_gone", &|p| {
        std::fs::remove_file(p).unwrap();
        std::fs::create_dir(p).unwrap();
    });
    let started = Instant::now();
    check_case("fifo", "attachment_gone", &|p| {
        std::fs::remove_file(p).unwrap();
        let c = CString::new(p.to_str().unwrap()).unwrap();
        // SAFETY: valid NUL-terminated path for mkfifo.
        unsafe { assert_eq!(libc::mkfifo(c.as_ptr(), 0o600), 0) };
    });
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(sent_users(&folder).len(), plain);
    let expected = [
        "bad_image", "bad_image", "bad_image", "bad_image", "bad_image", "bad_image",
        "attachment_too_large", "attachment_too_large", "attachment_gone", "attachment_gone", "attachment_gone",
    ];
    assert_eq!(cases, expected);
}

#[test]
fn the_host_answers_a_repeat_with_its_state_and_does_not_touch_the_file() {
    let folder = Folder::new();
    let h = claude_host(&folder, &[]);
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    let (name, path) = slot(&mut conn);
    fill(&path, &make_png(10, 10, false).0);
    let before = pictures_sent(&folder).len();
    let first = send(&mut conn, &sid, generation, Some(json!(name)), "once", Some("rep-1"));
    assert!(first["ok"] == 1 && first["duplicate"] == false, "{first}");
    let seen = wait_for(|| {
        let n = pictures_sent(&folder).len();
        (n > before).then_some(n)
    });
    assert_eq!(seen, before + 1);
    let (name2, path2) = slot(&mut conn);
    let again = send(&mut conn, &sid, generation, Some(json!(name2)), "once", Some("rep-1"));
    assert!(again["ok"] == 1 && again["duplicate"] == true && matches!(again["state"].as_str(), Some("accepted" | "submitted" | "observed")), "{again}");
    assert!(!path2.exists());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(pictures_sent(&folder).len(), seen);
}

#[test]
fn a_stale_generation_and_an_unknown_session_remove_the_file_too() {
    let folder = Folder::new();
    let h = claude_host(&folder, &[]);
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    let unknown = format!("s{}", "0".repeat(16));
    for (s, g, word) in [(sid.as_str(), generation + 5, "stale_generation"), (unknown.as_str(), generation, "unknown_session")] {
        let (name, path) = slot(&mut conn);
        fill(&path, &make_png(10, 10, false).0);
        let reply = send(&mut conn, s, g, Some(json!(name)), "never", None);
        assert!(reply["ok"] == 0 && reply["error"] == word && !path.exists(), "{reply}");
    }
}

#[test]
fn a_disconnected_and_an_exited_session_refuse_and_the_file_goes() {
    let folder = Folder::new();
    let h = claude_host(&folder, &[]);
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "boom", "text": "crash"}));
    wait_until(|| conn.session(&sid)["state"] == "disconnected");
    let (name, path) = slot(&mut conn);
    fill(&path, &make_png(10, 10, false).0);
    let reply = send(&mut conn, &sid, generation, Some(json!(name)), "x", None);
    assert!(reply["ok"] == 0 && reply["error"] == "session_disconnected" && !path.exists(), "{reply}");

    let made = conn.ok(json!({"op": "session.create", "kind": "synthetic", "history": 3, "rate": 0}));
    let esid = made["session"].as_str().unwrap().to_string();
    let egen = made["generation"].as_i64().unwrap();
    wait_until(|| conn.session(&esid)["state"] == "exited");
    let (name, path) = slot(&mut conn);
    fill(&path, &make_png(10, 10, false).0);
    let reply = send(&mut conn, &esid, egen, Some(json!(name)), "x", None);
    assert!(reply["ok"] == 0 && reply["error"] == "session_exited" && !path.exists(), "{reply}");
}

#[test]
fn the_member_belongs_to_input_only() {
    let folder = Folder::new();
    let h = claude_host(&folder, &[]);
    let mut conn = h.conn();
    let (sid, _) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    let (name, path) = slot(&mut conn);
    fill(&path, &make_png(10, 10, false).0);
    let others = [
        json!({"op": "transfer.send", "to": &sid, "kind": "text", "text": "t"}),
        json!({"op": "clipboard.write", "kind": "text", "text": "t"}),
        json!({"op": "input.status", "session": &sid, "request_id": "p-1"}),
        json!({"op": "snapshot", "session": &sid}),
        json!({"op": "status"}),
        json!({"op": "hello"}),
        json!({"op": "session.rename", "session": &sid, "name": "n"}),
        json!({"op": "account.login.input", "account": "a", "code": "c"}),
    ];
    for mut req in others {
        req["attachment"] = json!(&name);
        assert_eq!(conn.call(req), json!({"v": 1, "ok": 0, "error": "bad_request"}));
    }
    assert!(path.exists());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn the_http_route_refuses_the_member_and_reads_no_file() {
    let folder = Folder::new();
    let token_file = folder.join("http.token");
    let h = claude_host(&folder, &["--http-port", "auto", "--http-token-file", token_file.to_str().unwrap()]);
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    let port = h.http_port.unwrap();
    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    let (name, path) = slot(&mut conn);
    let data = make_png(10, 10, false).0;
    fill(&path, &data);
    let seen = pictures_sent(&folder).len();
    let route = format!("/v1/sessions/{sid}/input");
    let (status, body) = api(port, &token, "POST", &route, Some(json!({"generation": generation, "request_id": "h-pic", "text": "via http", "attachment": name})));
    assert!(status == 400 && body["error"] == "bad_request", "{status} {body}");
    assert_eq!(std::fs::read(&path).unwrap(), data);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(pictures_sent(&folder).len(), seen);
    let (status, body) = api(port, &token, "POST", &route, Some(json!({"generation": generation, "request_id": "h-plain", "text": "via http"})));
    assert!(status == 200 && body["request_id"] == "h-plain", "{status} {body}");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_session_that_is_not_claude_refuses_a_picture_with_its_word_and_the_file_goes() {
    let folder = Folder::new();
    let h = host(&folder, Start { sessions: 1, producing: 0, history: 3, ..Start::default() });
    let mut conn = h.conn();
    let sid = h.sessions[0].clone();
    let (name, path) = slot(&mut conn);
    fill(&path, &make_png(10, 10, false).0);
    let reply = send(&mut conn, &sid, 1, Some(json!(name)), "hi", Some("syn-1"));
    assert!(reply["ok"] == 0 && reply["error"] == "attachment_unsupported" && !path.exists(), "{reply}");
    assert_eq!(send(&mut conn, &sid, 1, None, "hi", Some("syn-2"))["ok"], 1);
    let (name, path) = slot(&mut conn);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(send(&mut conn, &sid, 1, Some(json!(name)), "hi", Some("syn-3"))["error"], "attachment_unsupported");
}

#[test]
fn a_codex_session_is_given_the_picture_before_the_words_and_the_file_goes() {
    let folder = Folder::new();
    let h = host(&folder, Start::default().args(Programs::new().with(&folder, "codex", &[]).args(&folder)));
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "codex", json!({}));
    let (name, path) = slot(&mut conn);
    let png = make_png(10, 10, false).0;
    fill(&path, &png);
    let reply = send(&mut conn, &sid, generation, Some(json!(name)), "hi", Some("cx-1"));
    assert!(reply["ok"] == 1 && !path.exists(), "{reply}");
    let turn = wait_for(|| sent(&folder, "codex").into_iter().find(|m| m["method"] == "turn/start"));
    let expected = json!([{"type": "image", "url": format!("data:image/png;base64,{}", base64_encode(&png))}, {"type": "text", "text": "hi", "text_elements": []}]);
    assert_eq!(turn["params"]["input"], expected);
}

#[test]
fn an_agy_session_is_given_the_picture_before_the_words_and_the_file_goes() {
    let folder = Folder::new();
    let h = agy_host(&folder);
    let mut conn = h.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    let (name, path) = slot(&mut conn);
    let png = make_png(10, 10, false).0;
    fill(&path, &png);
    let reply = send(&mut conn, &sid, generation, Some(json!(name)), "hi", Some("ag-1"));
    assert!(reply["ok"] == 1 && !path.exists(), "{reply}");
    let prompt = wait_for(|| sent(&folder, "agy").into_iter().find(|m| m["method"] == "session/prompt"));
    let items = prompt["params"]["prompt"].as_array().unwrap();
    let tail = &items[items.len() - 2..];
    assert_eq!(tail, [json!({"type": "image", "mimeType": "image/png", "data": base64_encode(&png)}), json!({"type": "text", "text": "hi"})]);
}
