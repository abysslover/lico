use super::*;
use std::net::TcpListener;
use std::thread;

fn serve(reply: &'static [u8], speak_first: bool) -> (SocketAddr, thread::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        if speak_first {
            s.write_all(reply).unwrap();
        }
        s.set_read_timeout(Some(Duration::from_millis(600))).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = match s.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue, // a signal: the question is still to come
                Err(_) => break,
            };
            got.extend_from_slice(&buf[..n]);
            if got.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        if !speak_first && !got.is_empty() {
            let _ = s.write_all(reply);
        }
        got
    });
    (addr, handle)
}

#[test]
fn the_request_is_a_http_1_0_get_with_nothing_else() {
    let text = request_text("/v1/models", "127.0.0.1:80");
    assert_eq!(text, "GET /v1/models HTTP/1.0\r\nHost: 127.0.0.1:80\r\nAccept: application/json\r\nUser-Agent: lico-discover\r\nConnection: close\r\n\r\n");
    assert!(!text.to_lowercase().contains("authorization") && !text.to_lowercase().contains("cookie") && !text.contains("Content-Length"));
}

#[test]
fn a_server_that_speaks_first_is_met_with_silence_and_a_quiet_one_gets_the_question_and_answers() {
    let deadline = Instant::now() + Duration::from_secs(5);
    let (addr, banner) = serve(b"SSH-2.0-test\r\n", true);
    assert!(matches!(first_contact(addr, deadline), Contact::Speaks));
    assert!(banner.join().unwrap().is_empty(), "it was sent nothing");
    let (addr, quiet) = serve(b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nhi", false);
    let stream = match first_contact(addr, deadline) {
        Contact::Quiet(stream) => stream,
        other => panic!("a quiet server, and it was read as {other:?}"),
    };
    let answer = get(stream, addr, "/v1/models", deadline).ok().unwrap();
    assert_eq!((answer.status, answer.body.as_slice(), answer.truncated), (200, &b"hi"[..], false));
    let seen = String::from_utf8(quiet.join().unwrap()).unwrap();
    assert!(seen.starts_with("GET /v1/models HTTP/1.0\r\n"), "{seen}");
}

#[test]
fn a_refused_port_a_closed_connection_and_a_server_that_never_answers_end_inside_their_bounds() {
    let t_start = Instant::now();
    let deadline = t_start + Duration::from_secs(5);
    let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap(); // the listener is gone
    assert!(matches!(first_contact(dead, deadline), Contact::Failed("refused")));
    let closer = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = closer.local_addr().unwrap();
    let drop_it = thread::spawn(move || drop(closer.accept().unwrap()));
    assert!(matches!(first_contact(addr, deadline), Contact::Closed));
    let _ = drop_it.join();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hold = thread::spawn(move || {
        let (_s, _) = listener.accept().unwrap();
        thread::sleep(Duration::from_millis(2500));
    });
    let stream = match first_contact(addr, deadline) {
        Contact::Quiet(stream) => stream,
        other => panic!("a server that holds the connection is quiet, and it was read as {other:?} {:?} after the start", t_start.elapsed()),
    };
    let t0 = Instant::now();
    assert!(matches!(get(stream, addr, "/x", deadline), Err(Fault::Timeout)));
    assert!(t0.elapsed() < Duration::from_millis(2200), "bounded by the request timeout, not by the server");
    let _ = hold.join();
    assert!(matches!(first_contact(addr, Instant::now()), Contact::Failed("budget")), "a spent run budget connects to nothing");
}

#[test]
fn the_answer_is_parsed_by_its_head_and_the_body_is_cut_at_the_bound() {
    let r = parse(b"HTTP/1.1 302 Found\r\nLocation: http://elsewhere/\r\n\r\n", false).ok().unwrap();
    assert_eq!((r.status, r.body.len()), (302, 0), "a redirect is only an answer");
    let big = [b"HTTP/1.0 200 OK\r\n\r\n".to_vec(), vec![b'x'; BODY_CAP + 500]].concat();
    let cut = parse(&big, false).ok().unwrap();
    assert_eq!((cut.body.len(), cut.truncated), (BODY_CAP, true));
    assert!(matches!(parse(b"SSH-2.0-x\r\n", false), Err(Fault::NotHttp)));
    assert!(matches!(parse(b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n", false), Err(Fault::Timeout)), "no complete head: not an answer yet");
    assert!(matches!(parse(b"", false), Err(Fault::Timeout)));
}
