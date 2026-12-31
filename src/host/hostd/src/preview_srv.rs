//! On-demand ephemeral loopback file preview server (`M33-P96`).
//!
//! Spawns ZERO threads, sockets, or memory until the first `preview.open` IPC call, binds
//! strictly to `127.0.0.1:0` (never registered in `lico_driver::note_listening()`), and tears
//! itself down (closing listener, worker threads, and deleting any remote temp cache files)
//! after `IDLE_TIMEOUT` of inactivity or on explicit shutdown/drop.

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::core::{Reply, Shared};
use crate::http::constant_time_eq;
use crate::preview_html;
use crate::session::obj;
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use lico_util::random::random_hex;

/// Default idle timeout before the ephemeral server shuts down completely.
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(300);
/// Maximum local file size allowed for streaming previews.
pub const MAX_LOCAL_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum remote SSH file size fetched into the owner-only cache.
pub const MAX_REMOTE_BYTES: u64 = 16 * 1024 * 1024;
const REMOTE_FETCH_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_ENTRIES: usize = 32;
const MAX_HEAD_BYTES: usize = 8192;
const MAX_ACTIVE_CONNS: usize = 16;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;

struct Entry {
    path: PathBuf,
    filename: String,
    ext: String,
    mime: &'static str,
    kind: &'static str,
    size: u64,
    is_temp: bool,
    created_at: Instant,
    last_used: u64,
}

struct Inner {
    port: u16,
    stop: AtomicBool,
    listener_closed: AtomicBool,
    entries: Mutex<(u64, HashMap<String, Entry>)>,
    activity: Mutex<Instant>,
    wake: Condvar,
    active_conns: Mutex<usize>,
    cache_dir: Option<PathBuf>,
}

/// Handle to a running ephemeral loopback preview server instance.
pub struct PreviewServer {
    inner: Arc<Inner>,
    accept_thread: Option<JoinHandle<()>>,
    reaper_thread: Option<JoinHandle<()>>,
}

static GLOBAL: Mutex<Option<PreviewServer>> = Mutex::new(None);

impl Inner {
    fn touch(&self) {
        *self.activity.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now();
        self.wake.notify_all();
    }

    fn clear_entries_and_temp(&self) {
        let mut guard = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        for (_, entry) in guard.1.drain() {
            if entry.is_temp {
                let _ = std::fs::remove_file(&entry.path);
            }
        }
        if let Some(dir) = &self.cache_dir {
            let _ = std::fs::remove_dir(dir);
        }
    }

    fn register(&self, entry: Entry) -> String {
        let token = random_hex(16);
        let mut guard = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        guard.0 = guard.0.wrapping_add(1);
        let seq = guard.0;
        let mut entry = entry;
        entry.last_used = seq;
        while guard.1.len() >= MAX_ENTRIES {
            let oldest = guard.1.iter().min_by_key(|(_, e)| (e.last_used, e.created_at)).map(|(k, _)| k.clone());
            if let Some(key) = oldest {
                if let Some(removed) = guard.1.remove(&key) {
                    if removed.is_temp {
                        let _ = std::fs::remove_file(&removed.path);
                    }
                }
            } else {
                break;
            }
        }
        guard.1.insert(token.clone(), entry);
        self.touch();
        token
    }

    /// Constant-time token scan so timing cannot distinguish valid prefixes.
    fn lookup(&self, token: &str) -> Option<(PathBuf, String, String, &'static str, &'static str, u64)> {
        if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut guard = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        let next_seq = guard.0.wrapping_add(1);
        let mut found_key: Option<String> = None;
        let tbytes = token.as_bytes();
        for key in guard.1.keys() {
            if constant_time_eq(key.as_bytes(), tbytes) {
                found_key = Some(key.clone());
            }
        }
        let key = found_key?;
        guard.0 = next_seq;
        let e = guard.1.get_mut(&key)?;
        e.last_used = next_seq;
        let out = (e.path.clone(), e.filename.clone(), e.ext.clone(), e.mime, e.kind, e.size);
        drop(guard);
        self.touch();
        Some(out)
    }

    fn wake_listener(&self) {
        let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(100));
    }
}

impl PreviewServer {
    /// Starts a new loopback listener on `127.0.0.1:0` with the given idle shutdown timeout.
    pub fn start_with_idle(idle_timeout: Duration, cache_dir: Option<PathBuf>) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let inner = Arc::new(Inner {
            port,
            stop: AtomicBool::new(false),
            listener_closed: AtomicBool::new(false),
            entries: Mutex::new((0, HashMap::new())),
            activity: Mutex::new(Instant::now()),
            wake: Condvar::new(),
            active_conns: Mutex::new(0),
            cache_dir,
        });
        let a_inner = Arc::clone(&inner);
        let accept_thread = thread::Builder::new().name("lico-preview".into()).spawn(move || {
            for incoming in listener.incoming() {
                if a_inner.stop.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = incoming else {
                    continue;
                };
                if a_inner.stop.load(Ordering::Acquire) {
                    break;
                }
                {
                    let mut n = a_inner.active_conns.lock().unwrap_or_else(|p| p.into_inner());
                    if *n >= MAX_ACTIVE_CONNS {
                        let mut s = stream;
                        let _ = write_simple(&mut s, 503, "Service Unavailable", "busy", false);
                        continue;
                    }
                    *n += 1;
                }
                a_inner.touch();
                let c_inner = Arc::clone(&a_inner);
                let _ = thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                    handle_conn(stream, &c_inner);
                    let mut n = c_inner.active_conns.lock().unwrap_or_else(|p| p.into_inner());
                    *n = n.saturating_sub(1);
                });
            }
            drop(listener);
            a_inner.clear_entries_and_temp();
            a_inner.listener_closed.store(true, Ordering::Release);
        })?;
        let r_inner = Arc::clone(&inner);
        let reaper_thread = thread::Builder::new().name("lico-preview-reap".into()).spawn(move || {
            let mut last = r_inner.activity.lock().unwrap_or_else(|p| p.into_inner());
            loop {
                if r_inner.stop.load(Ordering::Acquire) {
                    break;
                }
                let elapsed = last.elapsed();
                if elapsed >= idle_timeout {
                    let active = *r_inner.active_conns.lock().unwrap_or_else(|p| p.into_inner());
                    if active == 0 {
                        r_inner.stop.store(true, Ordering::Release);
                        drop(last);
                        r_inner.clear_entries_and_temp();
                        r_inner.wake_listener();
                        break;
                    }
                    let (g, _) = r_inner.wake.wait_timeout(last, Duration::from_secs(1)).unwrap_or_else(|p| p.into_inner());
                    last = g;
                    continue;
                }
                let wait = idle_timeout - elapsed;
                let (g, _) = r_inner.wake.wait_timeout(last, wait).unwrap_or_else(|p| p.into_inner());
                last = g;
            }
        })?;
        Ok(Self { inner, accept_thread: Some(accept_thread), reaper_thread: Some(reaper_thread) })
    }

    pub fn port(&self) -> u16 {
        self.inner.port
    }

    pub fn is_stopped(&self) -> bool {
        self.inner.listener_closed.load(Ordering::Acquire)
    }

    /// Registers a validated local file and returns `(url, raw_url, mime, kind, size)`.
    pub fn register_local_file(&self, path: PathBuf, filename: String, size: u64) -> (String, String, &'static str, &'static str, u64) {
        self.register_entry(path, filename, size, false, "auto")
    }

    fn register_entry(&self, path: PathBuf, filename: String, size: u64, is_temp: bool, mode: &str) -> (String, String, &'static str, &'static str, u64) {
        let ext = file_ext(&filename);
        let (mime, kind) = classify(&ext);
        let token = self.inner.register(Entry { path, filename: filename.clone(), ext, mime, kind, size, is_temp, created_at: Instant::now(), last_used: 0 });
        let safe = safe_url_name(&filename);
        let port = self.inner.port;
        let raw_url = format!("http://127.0.0.1:{port}/raw/{token}/{safe}");
        let view_url = if mode == "raw" { raw_url.clone() } else { format!("http://127.0.0.1:{port}/view/{token}/{safe}") };
        (view_url, raw_url, mime, kind, size)
    }

    /// Stops the server, joins both threads, and deletes all temporary files.
    pub fn shutdown(mut self) {
        self.stop_and_join();
    }

    fn stop_and_join(&mut self) {
        self.inner.stop.store(true, Ordering::Release);
        self.inner.wake.notify_all();
        self.inner.wake_listener();
        if let Some(h) = self.accept_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.reaper_thread.take() {
            let _ = h.join();
        }
        self.inner.clear_entries_and_temp();
    }
}

impl Drop for PreviewServer {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

/// Explicitly stops the process-global preview server if one is running.
pub fn shutdown_global() {
    if let Some(srv) = GLOBAL.lock().unwrap_or_else(|p| p.into_inner()).take() {
        srv.shutdown();
    }
}

/// IPC handler for `"preview.open"`.
pub fn open_op(shared: &Shared, request: &Map<String, Value>) -> Reply {
    let raw_path = request.get("path").and_then(Value::as_str).ok_or("bad_request")?;
    let ssh_host = request.get("ssh_host").and_then(Value::as_str).filter(|s| !s.is_empty());
    let mode = request.get("mode").and_then(Value::as_str).unwrap_or("auto");
    if !matches!(mode, "auto" | "raw") {
        return Err("bad_request");
    }

    let (file_path, filename, size, is_temp) = match ssh_host {
        Some(host) => fetch_remote_file(shared, host, raw_path)?,
        None => {
            let (p, n, sz) = validate_local_file(shared, raw_path)?;
            (p, n, sz, false)
        }
    };

    let mut slot = GLOBAL.lock().unwrap_or_else(|p| p.into_inner());
    let alive = slot.as_ref().is_some_and(|s| !s.inner.stop.load(Ordering::Acquire));
    if !alive {
        if let Some(old) = slot.take() {
            old.shutdown();
        }
        let cache = shared.cfg.registry_dir.parent().map(|p| p.join("preview_cache"));
        let srv = PreviewServer::start_with_idle(DEFAULT_IDLE_TIMEOUT, cache).map_err(|_| {
            if is_temp {
                let _ = std::fs::remove_file(&file_path);
            }
            "busy"
        })?;
        *slot = Some(srv);
    }
    let srv = slot.as_ref().expect("server started");
    let (url, raw_url, mime, kind, sz) = srv.register_entry(file_path, filename, size, is_temp, mode);
    Ok(obj(json!({
        "url": url,
        "raw_url": raw_url,
        "mime": mime,
        "kind": kind,
        "size": sz,
    })))
}

fn validate_local_file(shared: &Shared, raw_path: &str) -> Result<(PathBuf, String, u64), &'static str> {
    if !lico_util::shape::valid_path_shape(raw_path) {
        return Err("bad_request");
    }
    let p = Path::new(raw_path);
    if !p.is_absolute() {
        return Err("folder_not_absolute");
    }
    if raw_path == "/" || raw_path.ends_with('/') {
        if let Err(code @ "folder_protected") = crate::folder_check::check_folder(shared, raw_path) {
            return Err(code);
        }
        return Err("file_not_regular");
    }
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && *n != "." && *n != ".." && n.chars().count() <= 255 && !n.chars().any(lico_util::shape::refused_char))
        .ok_or("file_not_regular")?;
    let raw_parent = p.parent().and_then(|d| d.to_str()).unwrap_or("/");
    let parent_arg = if raw_parent.is_empty() { "/" } else { raw_parent };
    let canon_parent = crate::folder_check::check_folder(shared, parent_arg)?;
    let target = Path::new(&canon_parent).join(name);
    if crate::folder_check::is_own_state(shared, &target) {
        return Err("folder_protected");
    }
    let lmeta = std::fs::symlink_metadata(&target).map_err(|e| if e.kind() == ErrorKind::NotFound { "file_missing" } else { "file_unreadable" })?;
    if lmeta.file_type().is_symlink() || !lmeta.file_type().is_file() {
        if lmeta.file_type().is_dir() {
            if let Err(code @ "folder_protected") = crate::folder_check::check_folder(shared, target.to_str().unwrap_or("")) {
                return Err(code);
            }
        }
        return Err("file_not_regular");
    }
    let file = preview_html::open_readonly_nofollow(&target).map_err(|_| "file_unreadable")?;
    let fd_meta = file.metadata().map_err(|_| "file_unreadable")?;
    if !fd_meta.is_file() {
        return Err("file_not_regular");
    }
    let size = fd_meta.len();
    if size > MAX_LOCAL_BYTES {
        return Err("too_large");
    }
    Ok((target, name.to_string(), size))
}

fn fetch_remote_file(shared: &Shared, host: &str, remote_path: &str) -> Result<(PathBuf, String, u64, bool), &'static str> {
    if !crate::ssh_port::valid_ssh_host(host) || !lico_util::shape::valid_path_shape(remote_path) {
        return Err("bad_request");
    }
    if !remote_path.starts_with('/') || remote_path.ends_with('/') {
        return Err("bad_request");
    }
    let name = Path::new(remote_path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && *n != "." && *n != ".." && n.chars().count() <= 255)
        .ok_or("bad_request")?
        .to_string();
    let cache_dir = shared.cfg.registry_dir.parent().ok_or("busy")?.join("preview_cache");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&cache_dir).map_err(|_| "busy")?;
    lico_os::restrict_private(&cache_dir);
    let tmp_path = cache_dir.join(format!("ssh_{}", random_hex(16)));

    let mut cmd = lico_ssh::ssh::ssh_base_command(shared, host, 6)?;
    let remote_cmd = format!("head -c {} -- {}", MAX_REMOTE_BYTES + 1, lico_ssh::ssh_remote::shell_quote(remote_path));
    cmd.arg(remote_cmd).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().map_err(|_| "ssh_unreachable")?;
    let stdout = child.stdout.take().ok_or("file_unreadable")?;
    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, &'static str>>();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let res = stdout.take(MAX_REMOTE_BYTES + 1).read_to_end(&mut buf).map_err(|_| "file_unreadable");
        let _ = tx.send(res.map(|_| buf));
    });
    let fetched = match rx.recv_timeout(REMOTE_FETCH_TIMEOUT) {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("ssh_unreachable");
        }
    };
    let status = child.wait().map_err(|_| "file_unreadable")?;
    if !status.success() {
        return Err("file_unreadable");
    }
    if fetched.len() as u64 > MAX_REMOTE_BYTES {
        return Err("too_large");
    }
    let mut out = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp_path).map_err(|_| "busy")?;
    lico_os::restrict_private(&tmp_path);
    if out.write_all(&fetched).is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return Err("busy");
    }
    Ok((tmp_path, name, fetched.len() as u64, true))
}

fn file_ext(name: &str) -> String {
    name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map_or_else(String::new, |(_, e)| e.to_ascii_lowercase())
}

fn safe_url_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '.' | '_' | '-')).take(64).collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "file".to_string()
    } else {
        clean
    }
}

pub fn classify(ext: &str) -> (&'static str, &'static str) {
    match ext {
        "pdf" => ("application/pdf", "pdf"),
        "png" => ("image/png", "image"),
        "jpg" | "jpeg" => ("image/jpeg", "image"),
        "webp" => ("image/webp", "image"),
        "gif" => ("image/gif", "image"),
        "svg" => ("image/svg+xml", "image"),
        "avif" => ("image/avif", "image"),
        "bmp" => ("image/bmp", "image"),
        "ico" => ("image/x-icon", "image"),
        "mp4" => ("video/mp4", "video"),
        "webm" => ("video/webm", "video"),
        "mkv" => ("video/x-matroska", "video"),
        "mov" => ("video/quicktime", "video"),
        "mp3" => ("audio/mpeg", "audio"),
        "wav" => ("audio/wav", "audio"),
        "ogg" => ("audio/ogg", "audio"),
        "flac" => ("audio/flac", "audio"),
        "m4a" => ("audio/mp4", "audio"),
        "csv" => ("text/csv; charset=utf-8", "csv"),
        "tsv" => ("text/tab-separated-values; charset=utf-8", "csv"),
        "json" | "jsonl" => ("application/json; charset=utf-8", "json"),
        "glb" => ("model/gltf-binary", "model3d"),
        "gltf" => ("model/gltf+json", "model3d"),
        "obj" => ("text/plain; charset=utf-8", "model3d"),
        "stl" => ("application/octet-stream", "model3d"),
        "html" | "htm" | "xhtml" => ("text/html; charset=utf-8", "html"),
        "txt" | "md" | "markdown" | "log" | "rst" | "rs" | "ts" | "tsx" | "js" | "jsx" | "toml" | "yaml" | "yml" | "xml" | "css" | "sql" | "c" | "h" | "cpp" | "hpp" | "go" | "py" | "sh" => ("text/plain; charset=utf-8", "text"),
        _ => ("application/octet-stream", "other"),
    }
}

/// Parses a single `Range: bytes=...` header against `size`.
/// Returns `Ok((start, end_inclusive))` or `Err(())` for `416 Range Not Satisfiable`.
pub fn parse_range(header: &str, size: u64) -> Result<(u64, u64), ()> {
    if size == 0 {
        return Err(());
    }
    let spec = header.trim().strip_prefix("bytes=").ok_or(())?;
    if spec.contains(',') {
        return Err(());
    }
    let (a, b) = spec.split_once('-').ok_or(())?;
    if a.is_empty() {
        let suffix: u64 = b.parse().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        let start = size.saturating_sub(suffix);
        Ok((start, size - 1))
    } else {
        let start: u64 = a.parse().map_err(|_| ())?;
        if start >= size {
            return Err(());
        }
        let end = if b.is_empty() { size - 1 } else { b.parse::<u64>().map_err(|_| ())?.min(size - 1) };
        if end < start {
            return Err(());
        }
        Ok((start, end))
    }
}

fn read_http_head(stream: &mut TcpStream) -> Result<(String, String, Vec<(String, String)>), u16> {
    let started = Instant::now();
    let mut data = Vec::new();
    let mut chunk = [0u8; 1024];
    let end = loop {
        if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if data.len() > MAX_HEAD_BYTES || started.elapsed() > Duration::from_secs(5) {
            return Err(400);
        }
        match stream.read(&mut chunk) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Ok(0) | Err(_) => return Err(400),
            Ok(n) => data.extend_from_slice(&chunk[..n]),
        }
    };
    let head = std::str::from_utf8(&data[..end]).map_err(|_| 400u16)?;
    let mut lines = head.split("\r\n");
    let first = lines.next().ok_or(400u16)?;
    let mut parts = first.split(' ');
    let method = parts.next().ok_or(400u16)?.to_string();
    let target = parts.next().ok_or(400u16)?;
    let path = target.split_once('?').map_or(target, |(p, _)| p).to_string();
    let mut headers = Vec::new();
    for line in lines {
        let (k, v) = line.split_once(':').ok_or(400u16)?;
        headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
    }
    Ok((method, path, headers))
}

fn write_simple(stream: &mut TcpStream, status: u16, reason: &str, body: &str, head_only: bool) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(body.as_bytes())?;
    }
    Ok(())
}

fn write_html(stream: &mut TcpStream, html: &str, head_only: bool) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nContent-Security-Policy: {}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        html.len(),
        preview_html::VIEWER_CSP
    );
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(html.as_bytes())?;
    }
    Ok(())
}

fn handle_conn(mut stream: TcpStream, inner: &Inner) {
    let Ok((method, path, headers)) = read_http_head(&mut stream) else {
        return;
    };
    let head_only = match method.as_str() {
        "GET" => false,
        "HEAD" => true,
        _ => {
            let _ = write_simple(&mut stream, 405, "Method Not Allowed", "method not allowed", false);
            return;
        }
    };
    let expected_host = format!("127.0.0.1:{}", inner.port);
    let host_ok = headers.iter().find(|(k, _)| k == "host").is_some_and(|(_, v)| v.eq_ignore_ascii_case(&expected_host));
    if !host_ok {
        let _ = write_simple(&mut stream, 403, "Forbidden", "invalid host", head_only);
        return;
    }
    let lower_path = path.to_ascii_lowercase();
    if lower_path.contains("..") || lower_path.contains("%2e") || lower_path.contains("%2f") || lower_path.contains("%5c") {
        let _ = write_simple(&mut stream, 404, "Not Found", "not found", head_only);
        return;
    }
    let segs: Vec<&str> = path.split('/').collect();
    let (route, token, req_name) = match segs.as_slice() {
        ["", r @ ("view" | "raw"), tok, name] if !name.is_empty() => (*r, *tok, *name),
        _ => {
            let _ = write_simple(&mut stream, 404, "Not Found", "not found", head_only);
            return;
        }
    };
    if req_name.contains('\\') || req_name.contains('\0') {
        let _ = write_simple(&mut stream, 404, "Not Found", "not found", head_only);
        return;
    }
    let Some((file_path, filename, ext, mime, kind, _cached_size)) = inner.lookup(token) else {
        let _ = write_simple(&mut stream, 404, "Not Found", "not found", head_only);
        return;
    };
    let raw_url = format!("/raw/{token}/{}", safe_url_name(&filename));
    if route == "view" {
        let html = match kind {
            "image" => Some(preview_html::image_page(&filename, &raw_url)),
            "csv" => Some(preview_html::csv_page(&filename, &raw_url, if ext == "tsv" { '\t' } else { ',' })),
            "json" => Some(preview_html::json_page(&filename, &raw_url)),
            "model3d" => Some(preview_html::model3d_page(&filename, &raw_url, &ext)),
            "video" => Some(preview_html::media_page(&filename, &raw_url, true)),
            "audio" => Some(preview_html::media_page(&filename, &raw_url, false)),
            _ => None,
        };
        if let Some(page) = html {
            let _ = write_html(&mut stream, &page, head_only);
            return;
        }
    }
    let range_hdr = headers.iter().find(|(k, _)| k == "range").map(|(_, v)| v.as_str());
    serve_raw(&mut stream, &file_path, mime, &ext, range_hdr, head_only);
}

fn serve_raw(stream: &mut TcpStream, path: &Path, mime: &str, ext: &str, range_hdr: Option<&str>, head_only: bool) {
    let Ok(mut file) = preview_html::open_readonly_nofollow(path) else {
        let _ = write_simple(stream, 404, "Not Found", "unavailable", head_only);
        return;
    };
    let Ok(meta) = file.metadata() else {
        let _ = write_simple(stream, 404, "Not Found", "unavailable", head_only);
        return;
    };
    if !meta.is_file() {
        let _ = write_simple(stream, 404, "Not Found", "unavailable", head_only);
        return;
    }
    let size = meta.len();
    let csp = if matches!(ext, "html" | "htm" | "xhtml" | "svg") {
        format!("Content-Security-Policy: {}\r\n", preview_html::RAW_HTML_CSP)
    } else {
        String::new()
    };
    let (status, reason, start, len, extra_range) = match range_hdr {
        None => (200, "OK", 0u64, size, String::new()),
        Some(hdr) => match parse_range(hdr, size) {
            Ok((s, e)) => (206, "Partial Content", s, e - s + 1, format!("Content-Range: bytes {s}-{e}/{size}\r\n")),
            Err(()) => {
                let head = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\nAccept-Ranges: bytes\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(head.as_bytes());
                return;
            }
        },
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {mime}\r\nContent-Length: {len}\r\nAccept-Ranges: bytes\r\n{extra_range}{csp}X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(head.as_bytes()).is_err() || head_only || len == 0 {
        return;
    }
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return;
    }
    let mut left = len;
    let mut buf = [0u8; STREAM_CHUNK_BYTES];
    while left > 0 {
        let want = (left as usize).min(buf.len());
        match file.read(&mut buf[..want]) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if stream.write_all(&buf[..n]).is_err() {
                    break;
                }
                left -= n as u64;
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/preview_srv_tests.rs"]
mod tests;
