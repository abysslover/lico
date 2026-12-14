use super::*;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;

struct SockGuard(PathBuf);

impl Drop for SockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn temp_socket() -> (SockGuard, UnixListener, String) {
    let path = std::env::temp_dir().join(format!("lc-{}.sock", lico_util::random::random_hex(4)));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind test unix socket");
    let s = path.to_str().expect("utf8 socket path").to_string();
    (SockGuard(path), listener, s)
}

#[test]
fn call_once_sends_newline_json_skips_event_lines_and_returns_reply() {
    let (_guard, listener, sock) = temp_socket();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut line = String::new();
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        reader.read_line(&mut line).expect("read request");
        let req: Value = serde_json::from_str(line.trim_end_matches('\n')).expect("json request");
        assert!(line.ends_with('\n'));
        stream.write_all(b"{\"event\":\"tick\"}\n{\"ok\":1,\"echo\":\"ok\"}\n").expect("write");
        req
    });
    let reply = call_once(&sock, json!({"op": "ping", "v": 7}));
    assert_eq!(reply, json!({"ok": 1, "echo": "ok"}));
    let seen = server.join().expect("server");
    assert_eq!(seen, json!({"op": "ping", "v": 7}));
}

#[test]
fn read_line_returns_json_or_none_on_eof_and_malformed_input() {
    let (_guard, listener, sock) = temp_socket();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        stream.write_all(b"{\"a\":1}\nnot-json\n").expect("write");
        drop(stream);
    });
    let mut conn = connect(&sock);
    assert_eq!(read_line(&mut conn), Some(json!({"a": 1})));
    assert_eq!(read_line(&mut conn), None, "malformed line gives None");
    assert_eq!(read_line(&mut conn), None, "EOF gives None");
    server.join().expect("server");
}

#[test]
fn call_returns_non_unknown_op_error_without_status_round_trip() {
    let (_guard, listener, sock) = temp_socket();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        let mut line = String::new();
        reader.read_line(&mut line).expect("read first");
        stream.write_all(b"{\"ok\":0,\"error\":\"other_error\"}\n").expect("write error");
        let mut second = String::new();
        assert_eq!(reader.read_line(&mut second).expect("read eof"), 0, "must not ask status");
    });
    let mut conn = connect(&sock);
    let reply = call(&mut conn, json!({"op": "status"}));
    assert_eq!(reply, json!({"ok": 0, "error": "other_error"}));
    drop(conn);
    server.join().expect("server");
}
