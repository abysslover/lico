//! The optional loopback HTTP listener: the same operations as the local socket
//! behind a control credential, exact Host and Origin handling, bounded requests,
//! a connection cap and a throttle. It binds 127.0.0.1 only. (The reading of a request and the answers are in `http`, which the tools server shares.)

use serde_json::{json, Map, Value};
use std::net::{TcpListener, TcpStream};
use lico_os::fd::AsRawFd;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use lico_procs::DOORS;

use crate::core::{self, Shared};
use crate::http::{constant_time_eq, drain, error, header, read_body, read_head, respond, status_of, take, Bucket, Request};
use crate::ipc::valid_request;
use crate::session::obj;
use crate::wire::int;

const MAX_BODY: usize = crate::core::MAX_REQUEST;
const MAX_CONNECTIONS: usize = 32;
const RATE_PER_SECOND: f64 = 200.0;
const BURST: f64 = 50.0;
const FAILED_AUTH_PER_SECOND: f64 = 20.0;

fn id_ok(text: &str) -> bool {
    !text.is_empty() && text.len() <= 64 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn body_map(request: &Request) -> Result<Map<String, Value>, &'static str> {
    match serde_json::from_slice::<Value>(&request.body) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err("bad_request"),
    }
}

fn decode_query_component(raw: &str) -> Result<String, &'static str> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err("bad_request");
                }
                let hex = std::str::from_utf8(&bytes[i + 1..=i + 2]).map_err(|_| "bad_request")?;
                let byte = u8::from_str_radix(hex, 16).map_err(|_| "bad_request")?;
                out.push(byte);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| "bad_request")
}

fn query_map(query: &str) -> Result<Map<String, Value>, &'static str> {
    let mut out = Map::new();
    if query.is_empty() {
        return Ok(out);
    }
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').ok_or("bad_request")?;
        let key = decode_query_component(k)?;
        let val = decode_query_component(v)?;
        if key.is_empty() || out.contains_key(&key) {
            return Err("bad_request");
        }
        out.insert(key, Value::String(val));
    }
    Ok(out)
}

/// Map an authenticated request to a host operation; Err is a v1 error code.
fn route(shared: &Arc<Shared>, request: &Request) -> Result<Map<String, Value>, (u16, &'static str)> {
    let parts: Vec<&str> = request.path.trim_start_matches('/').split('/').collect();
    let method = request.method.as_str();
    let bad = |code: &'static str| (status_of(code), code);
    let allowed = |ok: bool| if ok { Ok(()) } else { Err((405u16, "bad_request")) };
    let result = match parts.as_slice() {
        ["v1"] => {
            allowed(method == "POST")?;
            let map = body_map(request).map_err(bad)?;
            if let Some(v) = map.get("v").and_then(Value::as_i64) {
                if v != 1 {
                    return Err(bad("version_unsupported"));
                }
            }
            let Some(op) = map.get("op").and_then(Value::as_str) else {
                return Err(bad("bad_request"));
            };
            if !core::OPS.contains(&op) {
                return Err(bad("unknown_op"));
            }
            if !valid_request(op, &map) {
                return Err(bad("bad_request"));
            }
            let rid = map.get("id").cloned();
            let mut body = crate::ipc::dispatch_request(shared, op, &map, true).unwrap_or(Err("bad_request")).map_err(bad)?;
            if let Some(id) = rid {
                body.insert("id".into(), id);
            }
            Ok(body)
        }
        ["v1", "capabilities"] => {
            allowed(method == "GET")?;
            crate::admin::capabilities(shared)
        }
        ["v1", "status"] => {
            allowed(method == "GET")?;
            core::status(shared)
        }
        ["v1", "resources"] => {
            allowed(method == "GET")?;
            core::resources(shared)
        }
        ["v1", "accounts"] => match method {
            "GET" => crate::admin::account_list(shared),
            "POST" => {
                let mut map = body_map(request).map_err(bad)?;
                map.insert("op".into(), json!("account.create"));
                if !valid_request("account.create", &map) {
                    return Err(bad("bad_request"));
                }
                crate::admin::account_create_with(shared, crate::wire::text(&map, "provider"), crate::wire::text(&map, "label"), map.get("ssh_host").and_then(Value::as_str))
            }
            _ => return Err((405, "bad_request")),
        },
        ["v1", "settings"] => match method {
            "GET" => Ok(obj(json!({"settings": crate::host_settings::status_json(&shared.cfg.handoff_dir)}))),
            "POST" => {
                let mut map = body_map(request).map_err(bad)?;
                map.insert("op".into(), json!("settings.set"));
                if !valid_request("settings.set", &map) {
                    return Err(bad("bad_request"));
                }
                crate::admin::apply_settings(shared, crate::host_settings::Patch::of_map(&map))
            }
            _ => return Err((405, "bad_request")),
        },
        ["v1", "sessions"] => match method {
            "GET" => core::session_list(shared),
            "POST" => {
                let map = body_map(request).map_err(bad)?;
                if !valid_request("session.create", &map.clone().into_iter().chain([("op".to_string(), json!("session.create"))]).collect()) {
                    return Err(bad("bad_request"));
                }
                let map = crate::ipc::completed_create(shared, &map).map_err(bad)?; // a conversation kept on another computer, named: the note there completes the request
                let kind = crate::wire::text(&map, "kind").to_string();
                let res = crate::new_session::session_create(shared, &kind, int(&map, "rate").unwrap_or(0) as u64, int(&map, "history").unwrap_or(0) as u64,
                                     int(&map, "payload").unwrap_or(shared.cfg.payload as i64) as usize,
                                     map.get("account").and_then(|a| a.as_str()), crate::wire::text(&map, "mode"),
                                     crate::folders::settings_of_request(&map));
                let rid = map.get("resume_id").and_then(Value::as_str);
                let latest = map.get("resume_latest").and_then(Value::as_bool).unwrap_or(false);
                if rid.is_some() || latest {
                    crate::lifecycle::log_resume("session.create", "", rid, latest, true, map.get("via").and_then(Value::as_str), &res);
                }
                res
            }
            _ => return Err((405, "bad_request")),
        },
        ["v1", "sessions", "chats"] => {
            allowed(method == "GET")?;
            let qmap = query_map(&request.query).map_err(bad)?;
            if qmap
                .keys()
                .any(|k| !matches!(k.as_str(), "cwd" | "global" | "all" | "recorded" | "others" | "ssh_host" | "account" | "q" | "query" | "offset" | "limit"))
            {
                return Err(bad("bad_request"));
            }
            let mut req = Map::new();
            req.insert("op".into(), json!("session.chats"));
            if let Some(c) = qmap.get("cwd").and_then(Value::as_str) {
                req.insert("cwd".into(), json!(c));
            }
            if let Some(g) = qmap.get("global").and_then(Value::as_str) {
                let flag = match g {
                    "1" | "true" => true,
                    "0" | "false" => false,
                    _ => return Err(bad("bad_request")),
                };
                req.insert("global".into(), json!(flag));
            }
            if let Some(a) = qmap.get("all").and_then(Value::as_str) {
                let flag = match a {
                    "1" | "true" => true,
                    "0" | "false" => false,
                    _ => return Err(bad("bad_request")),
                };
                req.insert("all".into(), json!(flag));
            }
            if let Some(r) = qmap.get("recorded").and_then(Value::as_str) {
                let flag = match r {
                    "1" | "true" => true,
                    "0" | "false" => false,
                    _ => return Err(bad("bad_request")),
                };
                req.insert("recorded".into(), json!(flag));
            }
            if let Some(r) = qmap.get("others").and_then(Value::as_str) {
                req.insert("others".into(), json!(matches!(r, "1" | "true")));
            }
            if let Some(h) = qmap.get("ssh_host").and_then(Value::as_str) {
                req.insert("ssh_host".into(), json!(h));
            }
            if let Some(a) = qmap.get("account").and_then(Value::as_str) {
                req.insert("account".into(), json!(a));
            }
            if let Some(q) = qmap.get("query").or_else(|| qmap.get("q")).and_then(Value::as_str) {
                req.insert("query".into(), json!(q));
            }
            if let Some(o) = qmap.get("offset").and_then(Value::as_str) {
                let parsed = o.parse::<i64>().map_err(|_| bad("bad_request"))?;
                req.insert("offset".into(), json!(parsed));
            }
            if let Some(l) = qmap.get("limit").and_then(Value::as_str) {
                let parsed = l.parse::<i64>().map_err(|_| bad("bad_request"))?;
                req.insert("limit".into(), json!(parsed));
            }
            if !valid_request("session.chats", &req) {
                return Err(bad("bad_request"));
            }
            crate::chats::session_chats(shared, &req, &crate::chats_port::HostAccountsPort)
        }
        ["v1", "sessions", id] if id_ok(id) => {
            allowed(method == "GET")?;
            core::session_one(shared, id)
        }
        ["v1", "sessions", id, "snapshot"] if id_ok(id) => {
            allowed(method == "GET")?;
            core::snapshot(shared, id, None)
        }
        ["v1", "sessions", id, "events"] if id_ok(id) => {
            allowed(method == "GET")?;
            let after = match request.query.as_str() {
                "" => -1,
                q => q.strip_prefix("after=").and_then(|n| n.parse::<i64>().ok()).filter(|n| *n >= -1).ok_or_else(|| bad("bad_request"))?,
            };
            core::events(shared, id, after)
        }
        ["v1", "sessions", id, "history"] if id_ok(id) => {
            allowed(method == "GET")?;
            let qmap = query_map(&request.query).map_err(bad)?;
            if qmap.keys().any(|k| k != "before" && k != "limit") {
                return Err(bad("bad_request"));
            }
            let before = qmap.get("before").and_then(Value::as_str).and_then(|s| s.parse::<i64>().ok()).ok_or_else(|| bad("bad_request"))?;
            let limit = match qmap.get("limit") {
                Some(v) => v.as_str().and_then(|s| s.parse::<i64>().ok()).ok_or_else(|| bad("bad_request"))?,
                None => 100,
            };
            let req: Map<String, Value> = json!({"op": "history", "session": id, "before": before, "limit": limit}).as_object().cloned().unwrap_or_default();
            if !valid_request("history", &req) {
                return Err(bad("bad_request"));
            }
            crate::readback::history(shared, id, before, limit, &crate::chats_port::HostAccountsPort)
        }
        ["v1", "search"] => {
            allowed(method == "GET")?;
            let qmap = query_map(&request.query).map_err(bad)?;
            if qmap.keys().any(|k| k != "q" && k != "session" && k != "limit") {
                return Err(bad("bad_request"));
            }
            let query = qmap.get("q").and_then(Value::as_str).ok_or_else(|| bad("bad_request"))?;
            let mut req = Map::new();
            req.insert("op".into(), json!("session.search"));
            req.insert("query".into(), json!(query));
            if let Some(s) = qmap.get("session").and_then(Value::as_str) {
                req.insert("session".into(), json!(s));
            }
            let limit = match qmap.get("limit") {
                Some(v) => {
                    let parsed = v.as_str().and_then(|s| s.parse::<i64>().ok()).ok_or_else(|| bad("bad_request"))?;
                    req.insert("limit".into(), json!(parsed));
                    parsed
                }
                None => crate::search::DEFAULT_LIMIT as i64,
            };
            if !valid_request("session.search", &req) {
                return Err(bad("bad_request"));
            }
            crate::search::search_op(shared, query, req.get("session").and_then(Value::as_str), limit as usize)
        }
        ["v1", "files"] => {
            allowed(method == "GET")?;
            let qmap = query_map(&request.query).map_err(bad)?;
            if !qmap.contains_key("cwd") || qmap.keys().any(|k| !matches!(k.as_str(), "cwd" | "hidden" | "ssh_host")) {
                return Err(bad("bad_request"));
            }
            let cwd = qmap.get("cwd").and_then(Value::as_str).ok_or_else(|| bad("bad_request"))?;
            let show_hidden = match qmap.get("hidden").and_then(Value::as_str) {
                None | Some("0" | "false") => false,
                Some("1" | "true") => true,
                Some(_) => return Err(bad("bad_request")),
            };
            let ssh_host = qmap.get("ssh_host").and_then(Value::as_str);
            let mut req: Map<String, Value> = json!({"op": "folder.list", "cwd": cwd, "show_hidden": show_hidden})
                .as_object()
                .cloned()
                .unwrap_or_default();
            if let Some(h) = ssh_host {
                req.insert("ssh_host".into(), json!(h));
            }
            if !valid_request("folder.list", &req) {
                return Err(bad("bad_request"));
            }
            crate::workspace::folder_list(shared, ssh_host, cwd, show_hidden)
        }
        ["v1", "ssh", "hosts"] => {
            allowed(method == "GET")?;
            crate::ssh_port::ssh_hosts(shared)
        }
        ["v1", "calls"] => match method {
            "GET" => {
                let qmap = query_map(&request.query).map_err(bad)?;
                if qmap.keys().any(|k| k != "include_closed") {
                    return Err(bad("bad_request"));
                }
                let inc = match qmap.get("include_closed").and_then(Value::as_str) {
                    None | Some("0" | "false") => false,
                    Some("1" | "true") => true,
                    Some(_) => return Err(bad("bad_request")),
                };
                crate::call_room::op_list(shared, inc)
            }
            "POST" => {
                let mut map = body_map(request).map_err(bad)?;
                map.insert("op".into(), json!("call.start"));
                if !valid_request("call.start", &map) {
                    return Err(bad("bad_request"));
                }
                crate::call_room::dispatch_op(shared, "call.start", &map)
            }
            _ => return Err((405, "bad_request")),
        },
        ["v1", "calls", cid] if id_ok(cid) => {
            allowed(method == "GET")?;
            crate::call_room::op_get(shared, cid)
        }
        ["v1", "calls", cid, action @ ("say" | "hangup" | "close")] if id_ok(cid) => {
            allowed(method == "POST")?;
            let op = match *action {
                "say" => "call.say",
                "hangup" => "call.hangup",
                _ => "call.close",
            };
            let mut map = if request.body.is_empty() { Map::new() } else { body_map(request).map_err(bad)? };
            map.insert("op".into(), json!(op));
            map.insert("call".into(), json!(cid));
            if !valid_request(op, &map) {
                return Err(bad("bad_request"));
            }
            crate::call_room::dispatch_op(shared, op, &map)
        }
        ["v1", "llm", "discover"] => {
            allowed(method == "POST")?;
            let mut map = body_map(request).map_err(bad)?;
            map.insert("op".into(), json!("llm.discover"));
            if !valid_request("llm.discover", &map) {
                return Err(bad("bad_request"));
            }
            crate::llm::discover(shared, &map)
        }
        ["v1", "ssh", "check"] => {
            allowed(method == "POST")?;
            let mut map = body_map(request).map_err(bad)?;
            map.insert("op".into(), json!("ssh.check"));
            if !valid_request("ssh.check", &map) {
                return Err(bad("bad_request"));
            }
            crate::ssh_port::ssh_check(shared, crate::wire::text(&map, "host"))
        }
        ["v1", "files", "read"] => {
            allowed(method == "GET")?;
            let qmap = query_map(&request.query).map_err(bad)?;
            if !qmap.contains_key("path") || qmap.keys().any(|k| !matches!(k.as_str(), "path" | "ssh_host")) {
                return Err(bad("bad_request"));
            }
            let path = qmap.get("path").and_then(Value::as_str).ok_or_else(|| bad("bad_request"))?;
            let ssh_host = qmap.get("ssh_host").and_then(Value::as_str);
            let mut req: Map<String, Value> = json!({"op": "folder.read", "path": path}).as_object().cloned().unwrap_or_default();
            if let Some(h) = ssh_host {
                req.insert("ssh_host".into(), json!(h));
            }
            if !valid_request("folder.read", &req) {
                return Err(bad("bad_request"));
            }
            match ssh_host {
                Some(h) => crate::ssh_port::folder_read(shared, h, path, &crate::ssh_port::RemoteHostPort),
                None => crate::fsview::folder_read(shared, path),
            }
        }
        ["v1", "sessions", id, "input"] if id_ok(id) => {
            allowed(method == "POST")?;
            let mut map = body_map(request).map_err(bad)?;
            map.insert("op".into(), json!("input"));
            map.insert("session".into(), json!(id));
            if !valid_request("input", &map) || map.contains_key("attachment") || map.contains_key("attachments") { // a picture goes by the socket only (S05a): this route never reads a file
                return Err(bad("bad_request"));
            }
            let origin = if map.get("source").and_then(Value::as_str) == Some("voice") {
                crate::session::Origin::Voice
            } else {
                crate::session::Origin::Person
            };
            crate::input::send(shared, id, Some(int(&map, "generation").unwrap_or(0)), crate::wire::text(&map, "request_id"), crate::wire::text(&map, "text"), origin, None)
        }
        ["v1", "sessions", id, "mode"] if id_ok(id) => {
            allowed(method == "POST")?;
            let mut map = body_map(request).map_err(bad)?;
            map.insert("op".into(), json!("session.mode"));
            map.insert("session".into(), json!(id));
            if !valid_request("session.mode", &map) {
                return Err(bad("bad_request"));
            }
            crate::admin::session_mode(shared, id, int(&map, "generation").unwrap_or(0), crate::wire::text(&map, "mode"))
        }
        ["v1", "sessions", id, "rebind"] if id_ok(id) => {
            allowed(method == "POST")?;
            let mut map = body_map(request).map_err(bad)?;
            map.insert("op".into(), json!("session.rebind"));
            map.insert("session".into(), json!(id));
            if !valid_request("session.rebind", &map) {
                return Err(bad("bad_request"));
            }
            crate::admin::session_rebind(shared, id, int(&map, "generation").unwrap_or(0), crate::wire::text(&map, "account"))
        }
        ["v1", "accounts", id, "rename"] if id_ok(id) => {
            allowed(method == "POST")?;
            let mut map = body_map(request).map_err(bad)?;
            map.insert("op".into(), json!("account.rename"));
            map.insert("account".into(), json!(id));
            if !valid_request("account.rename", &map) {
                return Err(bad("bad_request"));
            }
            crate::admin::account_rename(shared, id, crate::wire::text(&map, "label"))
        }
        ["v1", "approvals", number, "response"] => {
            allowed(method == "POST")?;
            let approval: i64 = number.parse().map_err(|_| bad("bad_request"))?;
            let mut map = body_map(request).map_err(bad)?;
            map.insert("op".into(), json!("approval.answer"));
            map.insert("approval_id".into(), json!(approval));
            if !valid_request("approval.answer", &map) {
                return Err(bad("bad_request"));
            }
            crate::input::approval_answer(shared, crate::wire::text(&map, "session"), int(&map, "generation").unwrap_or(0), approval, crate::wire::text(&map, "answer"), map.get("keep").and_then(Value::as_bool).unwrap_or(false))
        }
        ["v1", "views"] => {
            allowed(method == "POST")?;
            let mut map = body_map(request).map_err(bad)?;
            map.insert("op".into(), json!("view.attach"));
            if !valid_request("view.attach", &map) {
                return Err(bad("bad_request"));
            }
            core::view_attach(shared, None, crate::wire::text(&map, "session"), int(&map, "generation"), int(&map, "after").unwrap_or(-1)).inspect(|_| crate::ipc::view_of(shared, crate::wire::text(&map, "session")))
        }
        ["v1", "views", view] if id_ok(view) => {
            allowed(method == "DELETE")?;
            core::view_detach(shared, view)
        }
        _ => return Err((404, "unknown_op")),
    };
    result.map_err(|code| (status_of(code), code))
}

fn serve_one(mut stream: TcpStream, shared: Arc<Shared>, port: u16, token: Arc<String>, buckets: Arc<(Mutex<Bucket>, Mutex<Bucket>)>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let head = match read_head(&mut stream) {
        Ok(head) => head,
        Err(status) => {
            error(&mut stream, status, "bad_request");
            return drain(&mut stream);
        }
    };
    // Host and Origin are checked first: they defeat DNS rebinding and cross-site requests. Then the credential. All of it on the head: the body (up to
    // 256 KiB, and the client may never send it) is read only for a request that has passed, so a caller without the token cannot hold a connection with one.
    let request = &head.request;
    let host_ok = matches!(header(request, "host"), Some(h) if h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
    let origin_ok = match header(request, "origin") {
        None => true,
        Some(o) => o == format!("http://127.0.0.1:{port}") || o == format!("http://localhost:{port}"),
    };
    if !host_ok || !origin_ok {
        error(&mut stream, 403, "bad_request");
        return drain(&mut stream);
    }
    let presented = header(request, "authorization").and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if !constant_time_eq(presented.as_bytes(), token.as_bytes()) {
        // failed attempts have their own small budget, so guessing is slow and cannot starve real callers
        if !take(&buckets.1, FAILED_AUTH_PER_SECOND, FAILED_AUTH_PER_SECOND) {
            respond(&mut stream, 429, obj(json!({"error": "busy"})), "Retry-After: 1\r\n");
        } else {
            respond(&mut stream, 401, obj(json!({"error": "bad_request"})), "WWW-Authenticate: Bearer\r\n");
        }
        return drain(&mut stream);
    }
    if !take(&buckets.0, RATE_PER_SECOND, BURST) {
        respond(&mut stream, 429, obj(json!({"error": "busy"})), "Retry-After: 1\r\n");
        return drain(&mut stream);
    }
    let request = match read_body(&mut stream, head, MAX_BODY) {
        Ok(request) => request,
        Err(status) => {
            error(&mut stream, status, if status == 413 { "too_large" } else { "bad_request" });
            return drain(&mut stream);
        }
    };
    match route(&shared, &request) {
        Ok(body) => respond(&mut stream, 200, body, ""),
        Err((405, _)) => respond(&mut stream, 405, obj(json!({"error": "bad_request"})), ""),
        Err((status, code)) => error(&mut stream, status, code),
    }
}

/// Take the loopback port; port 0 lets the system choose, and the listener says which it chose.
pub fn bind(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port))
}

pub fn serve(listener: TcpListener, shared: Arc<Shared>, token: String) {
    let port = listener.local_addr().map_or(0, |address| address.port());
    let token = Arc::new(token);
    let active = Arc::new(AtomicUsize::new(0));
    let buckets = Arc::new((Mutex::new(Bucket { tokens: BURST, at: Instant::now() }), Mutex::new(Bucket { tokens: FAILED_AUTH_PER_SECOND, at: Instant::now() })));
    loop {
        let Some(pass) = DOORS.next(listener.as_raw_fd()) else { lico_procs::rest() }; // the next build of the host takes what waits here
        let Ok((stream, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(50)); // out of descriptors or a failed accept: do not spin
            continue;
        };
        if active.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            let mut stream = stream;
            error(&mut stream, 503, "busy");
            continue;
        }
        active.fetch_add(1, Ordering::Relaxed);
        let (shared, token, buckets, active) = (shared.clone(), token.clone(), buckets.clone(), active.clone());
        thread::spawn(move || {
            let _pass = pass;
            serve_one(stream, shared, port, token, buckets);
            active.fetch_sub(1, Ordering::Relaxed);
        });
    }
}
