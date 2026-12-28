//! Stand-ins of a model server (what Ollama, vLLM or llama.cpp serve) on a port of the loopback, and a table of processes that lists them, so that a host never reads the one of the machine.

use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How a server behaves towards whoever connects.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Manner {
    /// It answers by its routes.
    Http,
    /// It speaks first, as an sshd or a database does.
    Banner,
    /// It takes the connection and closes it.
    Closes,
    /// It reads the request and never answers, for so long.
    Silent(Duration),
}

/// An answer: the line of the status, more headers, the body.
#[derive(Clone, Debug)]
pub struct Route {
    pub status: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Route {
    pub fn json(status: &str, body: Value) -> Route {
        Route { status: status.into(), headers: vec![("Content-Type".into(), "application/json".into())], body: body.to_string().into_bytes() }
    }

    pub fn text(status: &str, kind: &str, body: impl Into<Vec<u8>>) -> Route {
        Route { status: status.into(), headers: vec![("Content-Type".into(), kind.into())], body: body.into() }
    }
}

pub type Routes = HashMap<String, Route>;

/// The list of an OpenAI-compatible server.
pub fn openai_models(ids: &[&str]) -> Routes {
    let data: Vec<_> = ids.iter().map(|id| json!({"id": id, "object": "model", "owned_by": "local"})).collect();
    Routes::from([("/v1/models".into(), Route::json("200 OK", json!({"object": "list", "data": data})))])
}

/// The list of Ollama.
pub fn ollama_tags(names: &[&str]) -> Routes {
    let models: Vec<_> = names.iter().map(|name| json!({"name": name, "model": name, "size": 1})).collect();
    Routes::from([("/api/tags".into(), Route::json("200 OK", json!({"models": models})))])
}

/// A server that asks for a key.
pub fn keyed_server() -> Routes {
    let error = json!({"message": "Incorrect API key provided", "type": "invalid_request_error", "code": "invalid_api_key"});
    Routes::from([("/v1/models".into(), Route::json("401 Unauthorized", json!({"error": error})))])
}

/// A stream of a chat that says `text` and ends.
pub fn chat_stream(text: &str) -> Route {
    let said = json!({"choices": [{"delta": {"content": text}, "finish_reason": null}]});
    let end = json!({"choices": [{"delta": {}, "finish_reason": "stop"}]});
    Route::text("200 OK", "text/event-stream", format!("data: {said}\n\ndata: {end}\n\ndata: [DONE]\n\n"))
}

/// A request a server was sent.
#[derive(Clone, Debug)]
pub struct Got {
    pub raw: Vec<u8>,
    pub method: String,
    pub path: String,
    pub version: String,
    /// The names in lower case.
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

struct Held {
    routes: Mutex<Routes>,
    manner: Manner,
    got: Mutex<Vec<Got>>,
    connections: AtomicUsize,
    over: AtomicBool,
}

pub struct ModelServer {
    pub port: u16,
    address: IpAddr,
    held: Arc<Held>,
    listens: Option<std::thread::JoinHandle<()>>,
}

impl ModelServer {
    /// One on `127.0.0.1` that answers by `routes`.
    pub fn new(routes: Routes) -> ModelServer {
        ModelServer::on("127.0.0.1", Manner::Http, routes)
    }

    /// One that lists `models` and says `reply` to every chat.
    pub fn chats(models: &[&str], reply: &str) -> ModelServer {
        let mut routes = openai_models(models);
        routes.insert("/v1/chat/completions".into(), chat_stream(reply));
        ModelServer::new(routes)
    }

    #[track_caller]
    pub fn on(address: &str, manner: Manner, routes: Routes) -> ModelServer {
        let address: IpAddr = address.parse().unwrap();
        let listener = TcpListener::bind(SocketAddr::new(address, 0)).unwrap_or_else(|cause| panic!("{address}: {cause}"));
        let port = listener.local_addr().unwrap().port();
        let held = Arc::new(Held { routes: Mutex::new(routes), manner, got: Mutex::default(), connections: AtomicUsize::new(0), over: AtomicBool::new(false) });
        let kept = held.clone();
        let listens = std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if kept.over.load(Ordering::Relaxed) {
                    return;
                }
                kept.connections.fetch_add(1, Ordering::Relaxed);
                let kept = kept.clone();
                std::thread::spawn(move || kept.serve(stream));
            }
        });
        ModelServer { port, address, held, listens: Some(listens) }
    }

    /// From now on `path` is answered with `route`.
    pub fn answers(&self, path: &str, route: Route) {
        self.held.routes.lock().unwrap().insert(path.into(), route);
    }

    pub fn got(&self) -> Vec<Got> {
        self.held.got.lock().unwrap().clone()
    }

    /// The JSON bodies it was sent, in their order.
    pub fn bodies(&self) -> Vec<Value> {
        self.got().iter().filter(|g| !g.body.is_empty()).map(|g| serde_json::from_slice(&g.body).expect("a JSON body")).collect()
    }

    pub fn connections(&self) -> usize {
        self.held.connections.load(Ordering::Relaxed)
    }
}

impl Drop for ModelServer {
    fn drop(&mut self) {
        self.held.over.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(SocketAddr::new(self.address, self.port)); // wakes the listener
        let _ = self.listens.take().unwrap().join(); // from here on nobody listens there
    }
}

impl Held {
    fn serve(&self, mut stream: TcpStream) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        match self.manner {
            Manner::Closes => return,
            Manner::Banner => {
                let _ = stream.write_all(b"SSH-2.0-fake_banner\r\n");
            }
            _ => {}
        }
        let Some(got) = request(&mut stream, self.manner == Manner::Banner) else { return };
        let path = got.path.clone();
        self.got.lock().unwrap().push(got);
        match self.manner {
            Manner::Http => {}
            Manner::Silent(long) => return std::thread::sleep(long),
            _ => return,
        }
        let route = self.routes.lock().unwrap().get(&path).cloned().unwrap_or_else(|| Route::text("404 Not Found", "text/plain", "not found"));
        let mut answer = format!("HTTP/1.0 {}\r\n", route.status).into_bytes();
        route.headers.iter().for_each(|(name, value)| answer.extend(format!("{name}: {value}\r\n").bytes()));
        answer.extend(format!("Content-Length: {}\r\n\r\n", route.body.len()).bytes());
        answer.extend(route.body);
        let _ = stream.write_all(&answer);
    }
}

/// Reads one request; `any` takes whatever comes first, also what is no HTTP.
fn request(stream: &mut TcpStream, any: bool) -> Option<Got> {
    let (mut raw, mut chunk) = (Vec::new(), [0u8; 4096]);
    let end = loop {
        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        match stream.read(&mut chunk) {
            Ok(n) if n > 0 && raw.len() < 65536 => raw.extend(&chunk[..n]),
            _ => break raw.len(),
        }
        if any {
            break raw.len();
        }
    };
    if raw.is_empty() && !any {
        return None; // a connection that only looked whether someone listens
    }
    let head = String::from_utf8_lossy(&raw[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut words = lines.next().unwrap_or_default().split(' ').map(str::to_string);
    let (method, path, version) = (words.next().unwrap_or_default(), words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let headers: BTreeMap<_, _> = lines.filter_map(|l| l.split_once(": ")).map(|(name, value)| (name.to_lowercase(), value.to_string())).collect();
    let length = headers.get("content-length").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    let mut body = raw[end..].to_vec();
    while body.len() < length {
        match stream.read(&mut chunk) {
            Ok(n) if n > 0 => body.extend(&chunk[..n]),
            _ => break,
        }
    }
    Some(Got { raw, method, path, version, headers, body })
}

/// A port of `127.0.0.1` at which nobody listens and which nobody else is given while this value lives.
pub struct ClosedPort {
    pub port: u16,
    _held: std::os::fd::OwnedFd,
}

impl ClosedPort {
    #[allow(clippy::new_without_default)]
    #[track_caller]
    pub fn new() -> ClosedPort {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        // SAFETY: plain system calls on a socket this function made; `at` is an address of the length it is said to have.
        unsafe {
            let made = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
            assert!(made >= 0);
            let held = OwnedFd::from_raw_fd(made);
            let mut at: libc::sockaddr_in = std::mem::zeroed();
            at.sin_family = libc::AF_INET as u16;
            at.sin_addr.s_addr = u32::from_ne_bytes([127, 0, 0, 1]);
            let mut length = std::mem::size_of_val(&at) as u32;
            assert_eq!(libc::bind(held.as_raw_fd(), (&raw const at).cast(), length), 0);
            assert_eq!(libc::getsockname(held.as_raw_fd(), (&raw mut at).cast(), &mut length), 0);
            ClosedPort { port: u16::from_be(at.sin_port), _held: held }
        }
    }
}

/// A socket in the table of `processes_at`.
pub struct Socket {
    pub address: &'static str,
    pub port: u16,
    pub inode: u64,
    /// `0A` listens.
    pub state: &'static str,
    pub uid: u32,
}

impl Socket {
    pub fn listens(address: &'static str, port: u16, inode: u64) -> Socket {
        // SAFETY: a plain system call.
        Socket { address, port, inode, state: "0A", uid: unsafe { libc::getuid() } }
    }

    /// The address as the kernel writes it: each group of four bytes in the order of the machine.
    fn row(&self, number: usize) -> String {
        let bytes = match self.address.parse::<IpAddr>().unwrap() {
            IpAddr::V4(a) => a.octets().to_vec(),
            IpAddr::V6(a) => a.octets().to_vec(),
        };
        let local: String = bytes.chunks(4).flat_map(|four| four.iter().rev()).map(|b| format!("{b:02X}")).collect();
        let remote = "0".repeat(local.len());
        format!(
            "{number:4}: {local}:{:04X} {remote}:0000 {} 00000000:00000000 00:00000000 00000000 {:5}        0 {} 1 0000000000000000 100 0 0 10 0\n",
            self.port, self.state, self.uid, self.inode
        )
    }
}

/// A process in the table: its number, its name, the inodes of its sockets, and whether its descriptors may be read (those of another person's may not).
pub struct Process {
    pub pid: u32,
    pub name: &'static str,
    pub sockets: Vec<u64>,
    pub readable: bool,
}

/// Writes a table of processes (as `/proc`) with these sockets and processes at `root`.
pub fn processes_at(root: &Path, sockets: &[Socket], processes: &[Process]) {
    const HEAD: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";
    let net = root.join("net");
    std::fs::create_dir_all(&net).unwrap();
    for (name, six) in [("tcp", false), ("tcp6", true)] {
        let rows = sockets.iter().enumerate().filter(|(_, s)| s.address.contains(':') == six).map(|(n, s)| s.row(n));
        std::fs::write(net.join(name), HEAD.to_string() + &rows.collect::<String>()).unwrap();
    }
    for process in processes {
        let at = root.join(process.pid.to_string());
        let open = at.join("fd");
        std::fs::create_dir_all(&open).unwrap();
        std::fs::write(at.join("comm"), format!("{}\n", process.name)).unwrap();
        for (n, inode) in process.sockets.iter().enumerate() {
            std::os::unix::fs::symlink(format!("socket:[{inode}]"), open.join((n + 3).to_string())).unwrap();
        }
        if !process.readable {
            std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
        }
    }
}

impl ModelServer {
    /// Panics unless the server was sent only the two questions of the search for models, as HTTP/1.0, with no body, no credential and no cookie.
    #[track_caller]
    pub fn was_asked_politely(&self) {
        for got in self.got() {
            let told = ["authorization", "cookie", "content-length"].iter().any(|name| got.headers.contains_key(*name));
            let asked = got.method == "GET" && ["/v1/models", "/api/tags"].contains(&got.path.as_str()) && got.version == "HTTP/1.0";
            assert!(asked && !told, "{} {} {} {:?}", got.method, got.path, got.version, got.headers);
        }
    }
}
