//! The contract tests of `lico-proxy`, second part: plain http through the proxy, the token, the limits, the events and stop.

use lico_proxy::*;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::common::*;

// ---- plain http through the proxy -----------------------------------------------------------------------------------------------------------------

#[test]
fn a_get_reaches_the_origin_in_origin_form_with_its_own_host_and_no_hop_by_hop_headers() {
    let r = rig(config(), Some(ok_reply()));
    let req = get("public.test:8080", "User-Agent: test/1\r\nConnection: keep-alive\r\nProxy-Connection: keep-alive\r\nProxy-Authorization: Basic eDp5\r\nKeep-Alive: 300\r\nTE: trailers\r\nUpgrade: websocket\r\nExpect: 100-continue\r\nTrailer: x\r\n");
    let resp = talk(r.proxy.addr(), &req);
    assert_eq!(status(&resp), 200);
    let seen = String::from_utf8(r.origin.requests.lock().unwrap()[0].clone()).unwrap();
    assert_eq!(seen, "GET /path?x=1 HTTP/1.1\r\nHost: public.test:8080\r\nAccept: */*\r\nUser-Agent: test/1\r\nConnection: close\r\n\r\n");
    let text = String::from_utf8_lossy(&resp).to_string();
    assert!(text.ends_with("\r\n\r\nhello"), "{text}");
    let head = text.to_lowercase();
    assert!(head.contains("connection: close") && !head.contains("keep-alive") && !head.contains("proxy-connection"), "no keep-alive survives in the answer: {text}");
    assert!(head.contains("content-length: 5"));
}

#[test]
fn the_host_header_of_the_client_does_not_choose_the_destination() {
    let r = rig(config(), Some(ok_reply()));
    let resp = talk(r.proxy.addr(), b"GET http://public.test/ HTTP/1.1\r\nHost: private.test\r\n\r\n");
    assert_eq!(status(&resp), 200);
    let seen = String::from_utf8(r.origin.requests.lock().unwrap()[0].clone()).unwrap();
    assert!(seen.starts_with("GET / HTTP/1.1\r\nHost: public.test\r\n"), "{seen}");
    assert_eq!(r.resolver.calls.lock().unwrap().as_slice(), ["public.test"]);
}

#[test]
fn a_post_body_is_sent_whole_by_its_content_length_and_a_body_over_the_cap_is_refused() {
    let r = rig(config(), Some(ok_reply()));
    let body = "name=value&x=".to_string() + &"y".repeat(5000);
    let req = format!("POST http://public.test/form HTTP/1.1\r\nHost: public.test\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}", body.len());
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    let (head, tail) = req.as_bytes().split_at(90); // the head and the body arrive in pieces
    s.write_all(head).unwrap();
    thread::sleep(Duration::from_millis(100));
    s.write_all(&tail[..2000]).unwrap();
    thread::sleep(Duration::from_millis(100));
    s.write_all(&tail[2000..]).unwrap();
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).unwrap();
    assert_eq!(status(&resp), 200);
    let seen = r.origin.requests.lock().unwrap()[0].clone();
    assert!(seen.ends_with(body.as_bytes()), "the body arrived whole");
    assert!(String::from_utf8_lossy(&seen).contains(&format!("Content-Length: {}", body.len())));
    let big = format!("POST http://public.test/f HTTP/1.1\r\nHost: public.test\r\nContent-Length: {}\r\n\r\n", (1 << 16) + 1);
    let before = r.origin.conns.load(Ordering::SeqCst);
    assert_eq!(status(&talk(r.proxy.addr(), big.as_bytes())), 413);
    assert_eq!(r.origin.conns.load(Ordering::SeqCst), before, "nothing was sent for a body over the cap");
}

#[test]
fn everything_that_could_smuggle_a_request_is_refused_and_the_origin_sees_nothing() {
    let cases: Vec<(&str, String, u16)> = vec![
        ("transfer-encoding", "POST http://public.test/ HTTP/1.1\r\nHost: public.test\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n".into(), 501),
        ("transfer-encoding and content-length", "POST http://public.test/ HTTP/1.1\r\nHost: public.test\r\nTransfer-Encoding: chunked\r\nContent-Length: 4\r\n\r\n0\r\n\r\n".into(), 400),
        ("two different content-lengths", "POST http://public.test/ HTTP/1.1\r\nHost: public.test\r\nContent-Length: 4\r\nContent-Length: 5\r\n\r\nabcd".into(), 400),
        ("two equal content-lengths", "POST http://public.test/ HTTP/1.1\r\nHost: public.test\r\nContent-Length: 4\r\nContent-Length: 4\r\n\r\nabcd".into(), 400),
        ("content-length not a number", "POST http://public.test/ HTTP/1.1\r\nHost: public.test\r\nContent-Length: abc\r\n\r\n".into(), 400),
        ("content-length with a sign", "POST http://public.test/ HTTP/1.1\r\nHost: public.test\r\nContent-Length: +4\r\n\r\nabcd".into(), 400),
        ("content-length negative", "POST http://public.test/ HTTP/1.1\r\nHost: public.test\r\nContent-Length: -1\r\n\r\n".into(), 400),
        ("a folded header", "GET http://public.test/ HTTP/1.1\r\nHost: public.test\r\nX-A: one\r\n two\r\n\r\n".into(), 400),
        ("a NUL in a header", "GET http://public.test/ HTTP/1.1\r\nHost: public.test\r\nX-A: a\u{0}b\r\n\r\n".into(), 400),
        ("a bare line feed", "GET http://public.test/ HTTP/1.1\nHost: public.test\n\n".into(), 400),
        ("a header without a colon", "GET http://public.test/ HTTP/1.1\r\nHost: public.test\r\nnonsense\r\n\r\n".into(), 400),
        ("a header name with a space", "GET http://public.test/ HTTP/1.1\r\nHost: public.test\r\nX A: b\r\n\r\n".into(), 400),
        ("a user name in the address", "GET http://user:pw@public.test/ HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("a user name only", "GET http://user@public.test/ HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("https in absolute form", "GET https://public.test/ HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("origin form", "GET /path HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("asterisk form", "OPTIONS * HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("a version that is not 1.x", "GET http://public.test/ HTTP/2.0\r\nHost: public.test\r\n\r\n".into(), 400),
        ("no version", "GET http://public.test/\r\nHost: public.test\r\n\r\n".into(), 400),
        ("a lower-case method", "get http://public.test/ HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("a method that is not allowed", "TRACE http://public.test/ HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 405),
        ("a spaced target", "GET http://public.test/a b HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("a CONNECT with a path", "CONNECT public.test:443/x HTTP/1.1\r\n\r\n".into(), 400),
        ("a CONNECT without a port", "CONNECT public.test HTTP/1.1\r\n\r\n".into(), 400),
        ("a CONNECT with a bad port", "CONNECT public.test:0 HTTP/1.1\r\n\r\n".into(), 400),
        ("a bare line feed inside a head that does end", "GET http://public.test/ HTTP/1.1\r\nHost: public.test\nX-A: b\r\n\r\n".into(), 400),
        ("a control character in a target", "GET http://public.test/\u{1}x HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("a DEL in a target", "GET http://public.test/\u{7f} HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("a non-ASCII character in a target", "GET http://public.test/caf\u{e9} HTTP/1.1\r\nHost: public.test\r\n\r\n".into(), 400),
        ("a control character (not NUL) in a header value", "GET http://public.test/ HTTP/1.1\r\nHost: public.test\r\nX-A: a\u{1}b\r\n\r\n".into(), 400),
        ("a header block over the cap", format!("GET http://public.test/ HTTP/1.1\r\nHost: public.test\r\nX-Big: {}\r\n\r\n", "a".repeat(MAX_HEAD)), 431),
        ("more headers than the cap", format!("GET http://public.test/ HTTP/1.1\r\nHost: public.test\r\n{}\r\n", (0..=MAX_HEADERS).map(|i| format!("X-{i}: v\r\n")).collect::<String>()), 431),
        ("a request line that never ends", "GET http://public.test/".to_string() + &"a".repeat(MAX_HEAD), 431),
    ];
    for (name, bytes, want) in cases {
        let r = rig(config(), Some(ok_reply()));
        let resp = talk(r.proxy.addr(), bytes.as_bytes());
        assert_eq!(status(&resp), want, "{name}: {}", String::from_utf8_lossy(&resp[..resp.len().min(40)]));
        assert_eq!(r.origin.conns.load(Ordering::SeqCst), 0, "{name}: the origin was never contacted");
        assert!(r.connector.seen.lock().unwrap().is_empty(), "{name}");
        assert!(String::from_utf8_lossy(&resp).to_lowercase().contains("connection: close"), "{name}: the refusal closes");
    }
}

#[test]
fn a_second_request_in_the_same_bytes_closes_the_connection_before_anything_is_sent() {
    for second in ["GET http://public.test/second HTTP/1.1\r\nHost: public.test\r\n\r\n", "GET http://private.test/second HTTP/1.1\r\nHost: private.test\r\n\r\n", "x"] {
        let r = rig(config(), Some(ok_reply()));
        let mut bytes = get("public.test", "");
        bytes.extend(second.as_bytes());
        let resp = talk(r.proxy.addr(), &bytes);
        assert_eq!(status(&resp), 400, "{second}");
        assert_eq!(r.origin.conns.load(Ordering::SeqCst), 0, "{second}: not even the first request was forwarded");
    }
    // bytes after a body are a second request too
    let r = rig(config(), Some(ok_reply()));
    let resp = talk(r.proxy.addr(), b"POST http://public.test/ HTTP/1.1\r\nHost: public.test\r\nContent-Length: 3\r\n\r\nabcGET http://public.test/x HTTP/1.1\r\n\r\n");
    assert_eq!(status(&resp), 400);
    assert_eq!(r.origin.conns.load(Ordering::SeqCst), 0);
}

#[test]
fn after_its_answer_the_connection_is_over_and_a_second_request_has_nowhere_to_go() {
    let r = rig(config(), Some(ok_reply()));
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    s.write_all(&get("public.test", "")).unwrap();
    let mut first = Vec::new();
    s.read_to_end(&mut first).unwrap();
    assert_eq!(status(&first), 200, "the answer, then the end of the stream");
    let _ = s.write_all(&get("private.test", ""));
    let mut more = Vec::new();
    let _ = s.read_to_end(&mut more);
    assert!(more.is_empty(), "nothing more is ever answered on this connection");
    assert_eq!(r.origin.conns.load(Ordering::SeqCst), 1);
}

#[test]
fn an_answer_that_is_not_http_or_too_big_or_ambiguous_is_a_502_and_one_that_is_chunked_goes_through() {
    for (name, reply) in [
        ("garbage", b"this is not http".to_vec()),
        ("nothing", Vec::new()),
        ("a head over the cap", format!("HTTP/1.1 200 OK\r\nX-Big: {}\r\n\r\n", "a".repeat(MAX_HEAD)).into_bytes()),
        ("transfer-encoding with content-length", b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n5\r\nhello\r\n0\r\n\r\n".to_vec()),
        ("a head that never ends", b"HTTP/1.1 200 OK\r\nX-A: b\r\n".to_vec()),
    ] {
        let r = rig(config(), Some(reply));
        assert_eq!(status(&talk(r.proxy.addr(), &get("public.test", ""))), 502, "{name}");
    }
    let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n5\r\nhello\r\n0\r\n\r\n".to_vec();
    let r = rig(config(), Some(chunked));
    let resp = talk(r.proxy.addr(), &get("public.test", ""));
    let text = String::from_utf8_lossy(&resp).to_string();
    assert!(status(&resp) == 200 && text.ends_with("\r\n\r\n5\r\nhello\r\n0\r\n\r\n") && text.to_lowercase().contains("connection: close") && !text.to_lowercase().contains("keep-alive"), "{text}");
}

// ---- the token -------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_required_token_is_checked_in_constant_form_and_shown_nowhere() {
    let cfg = Config { token: Some("s3cret-token-value".into()), ..config() };
    assert!(!format!("{cfg:?}").contains("s3cret-token-value"));
    let r = rig(cfg, Some(ok_reply()));
    let bad_user = "Proxy-Authorization: Basic ".to_string() + &basic_as("xyz", "s3cret-token-value");
    for (name, extra) in [("none", String::new()), ("wrong", format!("Proxy-Authorization: Basic {}\r\n", basic("wrong-token"))), ("bearer", "Proxy-Authorization: Bearer s3cret-token-value\r\n".into()), ("bad user", bad_user + "\r\n"), ("empty", "Proxy-Authorization:\r\n".into())] {
        let resp = talk(r.proxy.addr(), &get("public.test", &extra));
        assert_eq!(status(&resp), 407, "{name}");
        assert!(String::from_utf8_lossy(&resp).to_lowercase().contains("proxy-authenticate: basic"), "{name}");
        assert!(!String::from_utf8_lossy(&resp).contains("s3cret-token-value"));
    }
    assert_eq!(r.origin.conns.load(Ordering::SeqCst), 0);
    let ok = format!("Proxy-Authorization: Basic {}\r\n", basic("s3cret-token-value"));
    assert_eq!(status(&talk(r.proxy.addr(), &get("public.test", &ok))), 200);
    let seen = String::from_utf8_lossy(&r.origin.requests.lock().unwrap()[0]).to_lowercase();
    assert!(!seen.contains("proxy-authorization") && !seen.contains("s3cret"), "the credential never reaches the origin: {seen}");
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    s.write_all(format!("CONNECT public.test:443 HTTP/1.1\r\n{ok}\r\n").as_bytes()).unwrap();
    let mut buf = [0u8; 64];
    let n = s.read(&mut buf).unwrap();
    assert_eq!(status(&buf[..n]), 200, "CONNECT takes the token too");
    let resp = talk(r.proxy.addr(), b"CONNECT public.test:443 HTTP/1.1\r\n\r\n");
    assert_eq!(status(&resp), 407);
}

// ---- limits, events, stop --------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_connection_after_the_last_free_slot_gets_a_503_and_a_freed_slot_is_used_again() {
    let mut cfg = config();
    cfg.max_connections = 2;
    let r = rig(cfg, Some(ok_reply()));
    let a = TcpStream::connect(r.proxy.addr()).unwrap();
    let b = TcpStream::connect(r.proxy.addr()).unwrap();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(r.proxy.stats().active, 2);
    let resp = talk(r.proxy.addr(), &get("public.test", ""));
    assert_eq!(status(&resp), 503);
    assert_eq!(r.origin.conns.load(Ordering::SeqCst), 0);
    drop(a);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(status(&talk(r.proxy.addr(), &get("public.test", ""))), 200);
    drop(b);
}

#[test]
fn a_connection_that_says_nothing_or_goes_on_too_long_or_moves_too_many_bytes_is_closed() {
    let mut cfg = config();
    cfg.limits.idle = Duration::from_millis(300);
    let r = rig(cfg, None);
    let t = Instant::now();
    let resp = talk(r.proxy.addr(), b"");
    assert!(resp.is_empty() || status(&resp) == 408, "a connection that sends nothing is ended");
    assert!(t.elapsed() < Duration::from_secs(2));
    // a half request that stalls
    let resp = talk(r.proxy.addr(), b"GET http://public.test/ HTTP/1.1\r\nHost: pub");
    assert!(resp.is_empty() || status(&resp) == 408);
    // a tunnel that goes on past the total time
    let mut cfg = config();
    cfg.limits.total = Duration::from_millis(600);
    let r = rig(cfg, None);
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    s.write_all(b"CONNECT public.test:443 HTTP/1.1\r\n\r\n").unwrap();
    let mut buf = [0u8; 256];
    s.read(&mut buf).unwrap();
    let t = Instant::now();
    let mut closed = false;
    while t.elapsed() < Duration::from_secs(4) {
        if s.write_all(b"x").is_err() {
            closed = true;
            break;
        }
        match s.read(&mut buf) {
            Ok(0) | Err(_) if t.elapsed() > Duration::from_millis(300) => {
                closed = true;
                break;
            }
            _ => {}
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(closed && t.elapsed() < Duration::from_secs(3), "the total time ended it: {:?}", t.elapsed());
    // the byte cap
    let mut cfg = config();
    cfg.limits.max_bytes = 20_000;
    let r = rig(cfg, None);
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    s.write_all(b"CONNECT public.test:443 HTTP/1.1\r\n\r\n").unwrap();
    let mut head = [0u8; 39];
    s.read_exact(&mut head).unwrap();
    let chunk = vec![7u8; 4096];
    let mut sent = 0;
    for _ in 0..200 {
        if s.write_all(&chunk).is_err() {
            break;
        }
        sent += chunk.len();
        thread::sleep(Duration::from_millis(2));
    }
    let mut got = 0usize;
    let mut buf = vec![0u8; 8192];
    while let Ok(n) = s.read(&mut buf) {
        if n == 0 {
            break;
        }
        got += n;
    }
    assert!(got <= 20_000 + 4096 && sent < 200 * 4096, "the tunnel was cut near its cap (both directions count): sent {sent}, got back {got}");
}

#[test]
fn what_is_observed_is_the_host_and_the_port_and_never_the_path_or_the_query() {
    let events: Arc<Mutex<Vec<Event>>> = Arc::new(Mutex::new(Vec::new()));
    let e2 = events.clone();
    let cfg = Config { observe: Some(Arc::new(move |e: &Event| e2.lock().unwrap().push(e.clone()))), token: Some("tok".into()), ..config() };
    let r = rig(cfg, Some(ok_reply()));
    let auth = format!("Proxy-Authorization: Basic {}\r\n", basic("tok"));
    let line = format!("GET http://public.test/secret/path?token=zzz HTTP/1.1\r\nHost: public.test\r\n{auth}\r\n");
    talk(r.proxy.addr(), line.as_bytes());
    talk(r.proxy.addr(), format!("CONNECT public.test:443 HTTP/1.1\r\n{auth}\r\n").as_bytes());
    talk(r.proxy.addr(), b"GET http://public.test/x HTTP/1.1\r\n\r\n");
    talk(r.proxy.addr(), format!("GET http://private.test/ HTTP/1.1\r\n{auth}\r\n").as_bytes());
    thread::sleep(Duration::from_millis(300));
    let seen = events.lock().unwrap().clone();
    let kinds: Vec<(EventKind, &str, u16, bool)> = seen.iter().map(|e| (e.kind.clone(), e.host.as_str(), e.port, e.authenticated)).collect();
    assert!(kinds.contains(&(EventKind::Http, "public.test", 80, true)), "{kinds:?}");
    assert!(kinds.contains(&(EventKind::Connect, "public.test", 443, true)), "{kinds:?}");
    assert!(kinds.iter().any(|k| k.0 == EventKind::Refused(407) && !k.3), "{kinds:?}");
    assert!(kinds.iter().any(|k| k.0 == EventKind::Refused(403) && k.1 == "private.test"), "{kinds:?}");
    let shown = format!("{seen:?}");
    assert!(!shown.contains("secret") && !shown.contains("zzz") && !shown.contains("tok\""), "{shown}");
    let s = r.proxy.stats();
    assert!(s.accepted >= 4 && s.refused >= 2, "{s:?}");
}

#[test]
fn a_refusal_is_told_to_the_observer_before_the_answer_is_written() {
    // M20-P03: the host's tab learns of a refusal from the observer and the engine learns of it from the answer; if the answer went first, the engine's page could be finished and
    // the tab no longer loading before the host heard of the refusal, and the person was never told why (a flake of the window test under load). The observer here holds the
    // refusal until the test lets it go: while it is held, the client must have been given nothing.
    let (told_tx, told_rx) = std::sync::mpsc::channel::<()>();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let (told_tx, go_rx) = (Mutex::new(told_tx), Mutex::new(go_rx));
    let cfg = Config {
        observe: Some(Arc::new(move |e: &Event| {
            if e.kind == EventKind::Refused(403) {
                let _ = told_tx.lock().unwrap().send(());
                let _ = go_rx.lock().unwrap().recv_timeout(Duration::from_secs(5));
            }
        })),
        ..config()
    };
    let r = rig(cfg, Some(ok_reply()));
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.write_all(&get("private.test", "")).unwrap();
    told_rx.recv_timeout(Duration::from_secs(4)).expect("the observer is told of the refusal");
    s.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
    let mut first = [0u8; 64];
    match s.read(&mut first) {
        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
        other => panic!("the answer was written while the observer still held the refusal: {other:?}"),
    }
    go_tx.send(()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    assert_eq!(status(&out), 403, "the refusal is answered once the observer has been told");
    assert_eq!(r.proxy.stats().refused, 1);
}

#[test]
fn stop_ends_every_connection_and_the_listener_and_returns_quickly() {
    let r = rig(config(), None);
    let addr = r.proxy.addr();
    let mut tunnel = TcpStream::connect(addr).unwrap();
    tunnel.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    tunnel.write_all(b"CONNECT public.test:443 HTTP/1.1\r\n\r\n").unwrap();
    let mut head = [0u8; 39];
    tunnel.read_exact(&mut head).unwrap();
    let mut idle = TcpStream::connect(addr).unwrap();
    idle.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    thread::sleep(Duration::from_millis(200));
    let t = Instant::now();
    r.proxy.stop();
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    let mut buf = [0u8; 8];
    assert!(matches!(tunnel.read(&mut buf), Ok(0) | Err(_)));
    assert!(matches!(idle.read(&mut buf), Ok(0) | Err(_)));
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err(), "nothing listens any more");
}

#[test]
fn the_header_cap_is_exact_and_the_fragment_of_an_address_never_reaches_the_origin() {
    let r = rig(config(), Some(ok_reply()));
    let build = |n: usize| format!("GET http://public.test/p#frag HTTP/1.1\r\nHost: public.test\r\n{}\r\n", (0..n).map(|i| format!("X-{i}: v\r\n")).collect::<String>());
    assert_eq!(status(&talk(r.proxy.addr(), build(MAX_HEADERS - 1).as_bytes())), 200, "Host and 99 more are 100 headers");
    let seen = String::from_utf8(r.origin.requests.lock().unwrap()[0].clone()).unwrap();
    assert!(seen.starts_with("GET /p HTTP/1.1\r\n"), "the fragment is cut: {seen}");
    assert_eq!(status(&talk(r.proxy.addr(), build(MAX_HEADERS).as_bytes())), 431, "Host and 100 more are one too many");
}

#[test]
fn a_token_that_differs_in_one_character_is_refused_whatever_its_length() {
    let r = rig(Config { token: Some("s3cret-token-value".into()), ..config() }, Some(ok_reply()));
    for wrong in ["s3cret-token-valuX", "X3cret-token-value", "s3cret-token-valu", "s3cret-token-valueX", ""] {
        let extra = format!("Proxy-Authorization: Basic {}\r\n", basic(wrong));
        assert_eq!(status(&talk(r.proxy.addr(), &get("public.test", &extra))), 407, "{wrong:?}");
    }
    assert_eq!(r.origin.conns.load(Ordering::SeqCst), 0);
}

#[test]
fn a_destination_with_a_public_and_a_loopback_answer_keeps_the_public_ports_and_the_first_checked_address_is_used() {
    let o = origin(None);
    let resolver = Arc::new(
        FakeResolver::default()
            .with("mixlo.test", vec![vec![LOOP, PUBLIC_A]])
            .with("two.test", vec![vec![PUBLIC_A, IpAddr::V4(Ipv4Addr::new(93, 184, 216, 35))]]),
    );
    let connector = Arc::new(FakeConnector { to: o.addr, seen: Mutex::new(Vec::new()), fail: false });
    let p = Proxy::start(loopback_ok(), resolver, connector.clone()).unwrap();
    for (host, want) in [("mixlo.test:25", 403), ("mixlo.test:443", 200), ("two.test:443", 200)] {
        let mut s = TcpStream::connect(p.addr()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s.write_all(format!("CONNECT {host} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
        let mut buf = [0u8; 64];
        let n = s.read(&mut buf).unwrap();
        assert_eq!(status(&buf[..n]), want, "{host}");
    }
    assert_eq!(*connector.seen.lock().unwrap(), vec![(LOOP, 443), (PUBLIC_A, 443)], "the first answer, the one that was checked first");
}

#[test]
fn a_body_that_comes_longer_than_announced_and_an_interim_answer_are_refused() {
    let r = rig(config(), Some(ok_reply()));
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    s.write_all(b"POST http://public.test/ HTTP/1.1\r\nHost: public.test\r\nContent-Length: 5\r\n\r\nab").unwrap();
    thread::sleep(Duration::from_millis(150));
    s.write_all(b"cdefgh").unwrap(); // three bytes more than announced
    let mut resp = Vec::new();
    let _ = s.read_to_end(&mut resp);
    assert_eq!(status(&resp), 400);
    let r = rig(config(), Some(b"HTTP/1.1 100 Continue\r\n\r\n".to_vec()));
    assert_eq!(status(&talk(r.proxy.addr(), &get("public.test", ""))), 502, "an interim answer is not an answer");
}

#[test]
fn a_response_is_cut_at_the_byte_cap_and_a_busy_tunnel_ends_at_the_total_time() {
    let mut cfg = config();
    cfg.limits.max_bytes = 100_000;
    let big = [b"HTTP/1.1 200 OK\r\nContent-Length: 2000000\r\n\r\n".to_vec(), vec![b'z'; 2_000_000]].concat();
    let r = rig(cfg, Some(big));
    let resp = talk(r.proxy.addr(), &get("public.test", ""));
    assert!(resp.len() < 100_000 + 20_000, "the relay stopped near the cap: {} bytes", resp.len());
    // a tunnel with data flowing all the time: only the total time can end it
    let mut cfg = config();
    cfg.limits.total = Duration::from_millis(700);
    cfg.limits.idle = Duration::from_secs(30);
    let r = rig(cfg, None);
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
    s.write_all(b"CONNECT public.test:443 HTTP/1.1\r\n\r\n").unwrap();
    let mut buf = [0u8; 256];
    let mut got = s.read(&mut buf).unwrap();
    let t = Instant::now();
    let mut ended = None;
    while t.elapsed() < Duration::from_secs(3) {
        if s.write_all(b"ping").is_err() {
            ended = Some(t.elapsed());
            break;
        }
        match s.read(&mut buf) {
            Ok(0) => {
                ended = Some(t.elapsed());
                break;
            }
            Ok(n) => got += n,
            Err(_) => {}
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(got > 39, "data did flow");
    let ended = ended.expect("the total time ended a tunnel that was never idle");
    assert!(ended < Duration::from_millis(1500), "{ended:?}");
}

fn loopback_only() -> Config {
    Config { policy: Policy { allow_loopback: true, only_loopback: true }, ..config() }
}

fn connect_status(r: &Rig, host: &str) -> u16 {
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    s.write_all(format!("CONNECT {host} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
    let mut buf = [0u8; 64];
    let n = s.read(&mut buf).unwrap();
    status(&buf[..n])
}

#[test]
fn the_loopback_only_mode_opens_loopback_on_any_port_and_nothing_else_and_connects_to_nothing_that_it_refuses() {
    let r = rig(loopback_only(), Some(ok_reply()));
    for (host, want) in [("local.test:3000", 200), ("127.0.0.1:3000", 200), ("[::1]:3000", 200), ("mapped.test:25", 200), ("public.test:80", 403), ("public.test:443", 403), ("93.184.216.34:80", 403), ("private.test:3000", 403),
        ("192.168.1.1:3000", 403), ("10.0.0.1:80", 403), ("metadata.test:80", 403), ("mixed.test:443", 403), ("[fe80::1]:3000", 403), ("mapped10.test:3000", 403)] {
        let before = r.connector.seen.lock().unwrap().len();
        assert_eq!(connect_status(&r, host), want, "{host}");
        if want == 403 {
            assert_eq!(r.connector.seen.lock().unwrap().len(), before, "{host}: refused, so not even a connect was tried");
        }
    }
    // plain http: a developer page's redirect to a public host is a request for a public host, and it is refused
    let resp = talk(r.proxy.addr(), &get("public.test", ""));
    assert_eq!(status(&resp), 403);
    assert_eq!(r.origin.conns.load(Ordering::SeqCst), 4, "the origin was reached by the four allowed tunnels above and by nothing else: the refused request added none");
    let resp = talk(r.proxy.addr(), &get("local.test:3000", ""));
    assert_eq!(status(&resp), 200, "a loopback page loads");
    assert_eq!(r.proxy.stats().refused, 11, "every refusal is counted: ten tunnels and the plain request");
}

#[test]
fn a_denied_port_is_refused_for_loopback_in_every_mode_and_a_public_destination_on_that_port_is_not_touched() {
    let deny: Arc<dyn Fn(u16) -> bool + Send + Sync> = Arc::new(|p| p == 3000 || p == 443);
    let events = Arc::new(Mutex::new(Vec::new()));
    for (name, base) in [("ordinary", config()), ("loopback allowed", loopback_ok()), ("loopback only", loopback_only())] {
        let e2 = events.clone();
        let cfg = Config { deny_port: Some(deny.clone()), observe: Some(Arc::new(move |e: &Event| e2.lock().unwrap().push((e.kind.clone(), e.host.clone(), e.port)))), ..base.clone() };
        let r = rig(cfg, Some(ok_reply()));
        let loop_ok = name != "ordinary";
        assert_eq!(connect_status(&r, "local.test:3000"), 403, "{name}: the host's own port, by name");
        assert_eq!(connect_status(&r, "127.0.0.1:3000"), 403, "{name}: by number");
        assert_eq!(connect_status(&r, "[::1]:443"), 403, "{name}: another denied port, by number");
        assert_eq!(connect_status(&r, "mapped.test:3000"), 403, "{name}: a mapped loopback address");
        assert_eq!(connect_status(&r, "local.test:3001"), if loop_ok { 200 } else { 403 }, "{name}: a loopback port that is not denied");
        if name != "loopback only" {
            assert_eq!(connect_status(&r, "public.test:443"), 200, "{name}: a public site on a denied number is a public site: the deny set is for this machine's own ports");
        }
        let plain = talk(r.proxy.addr(), &get("local.test:3000", ""));
        assert_eq!(status(&plain), 403, "{name}: plain http obeys it too");
        assert_eq!(r.origin.conns.load(Ordering::SeqCst), if name == "loopback allowed" { 2 } else if name == "loopback only" { 1 } else { 1 }, "{name}: the origin was reached only by the allowed ones");
    }
    assert!(events.lock().unwrap().iter().any(|(k, h, p)| *k == EventKind::Refused(403) && h == "local.test" && *p == 3000), "a denied port is a refusal the observer is told about");
    assert!(Config::default().deny_port.is_none(), "no deny set by default");
}

#[test]
fn a_refusal_says_why_so_that_the_person_is_told_the_truth() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mk = |base: Config, deny: bool| {
        let s2 = seen.clone();
        let deny_port: Option<Arc<dyn Fn(u16) -> bool + Send + Sync>> = if deny { Some(Arc::new(|p| p == 3000)) } else { None };
        rig(Config { observe: Some(Arc::new(move |e: &Event| s2.lock().unwrap().push((e.host.clone(), e.port, e.kind.clone(), e.why)))), deny_port, ..base }, Some(ok_reply()))
    };
    // the event is told just after the answer is written: wait for it
    let take = || {
        let end = Instant::now() + Duration::from_secs(2);
        while seen.lock().unwrap().is_empty() && Instant::now() < end {
            thread::sleep(Duration::from_millis(10));
        }
        std::mem::take(&mut *seen.lock().unwrap())
    };
    let ordinary = mk(config(), false);
    for (host, why) in [("public.test:25", Why::Port), ("private.test:80", Why::NotPublic), ("local.test:3000", Why::NotPublic), ("mixed.test:443", Why::NotPublic), ("nosuch.test:80", Why::Other)] {
        connect_status(&ordinary, host);
        let got = take();
        assert_eq!(got.len(), 1, "{host}: one event");
        assert_eq!(got[0].3, why, "{host}");
    }
    let only = mk(loopback_only(), true);
    for (host, why) in [("public.test:80", Why::LoopbackOnly), ("private.test:80", Why::LoopbackOnly), ("local.test:3000", Why::Denied), ("127.0.0.1:3000", Why::Denied)] {
        connect_status(&only, host);
        assert_eq!(take()[0].3, why, "{host}");
    }
    connect_status(&only, "local.test:3001");
    let allowed = take();
    assert_eq!(allowed[0].2, EventKind::Connect);
    assert_eq!(allowed[0].3, Why::None, "an allowed connection has no reason");
    let _ = (ordinary, only);
}
