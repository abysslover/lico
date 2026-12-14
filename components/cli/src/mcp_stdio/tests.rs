use super::*;
use std::io::Cursor;
use std::net::TcpListener;
use std::thread::JoinHandle;

fn key() -> String {
    "a".repeat(32)
}

fn secret() -> String {
    "b".repeat(64)
}

fn header() -> String {
    format!("Bearer {}.{}", key(), secret())
}

fn config(url: &str, authorization: &str) -> String {
    json!({"mcpServers": {"lico": {"type": "http", "url": url, "headers": {"Authorization": authorization}}}}).to_string()
}

fn target(port: u16) -> Target {
    Target { port, authorization: header() }
}

/// The text of a whole HTTP answer as the host writes it.
fn answer(status: u16, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes()
}

/// A stand-in for the tool server: it takes one connection for each answer it was given, keeps what each one sent, and answers; the handle gives the requests in order.
fn host(answers: Vec<Vec<u8>>) -> (u16, JoinHandle<Vec<Vec<u8>>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let taken = std::thread::spawn(move || {
        let mut seen = Vec::new();
        for reply in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut chunk = [0u8; 4096];
            let (end, length) = loop {
                let n = stream.read(&mut chunk).unwrap();
                request.extend_from_slice(&chunk[..n]);
                if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&request[..end]).to_string();
                    let length = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).map_or(0, |v| v.trim().parse::<usize>().unwrap());
                    break (end + 4, length);
                }
                assert!(n > 0, "the client closed before it sent a head");
            };
            while request.len() < end + length {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0, "the client closed before it sent its body");
                request.extend_from_slice(&chunk[..n]);
            }
            seen.push(request);
            stream.write_all(&reply).unwrap();
        }
        seen
    });
    (port, taken)
}

fn lines_of(output: &[u8]) -> Vec<Value> {
    String::from_utf8(output.to_vec()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn run_with(target: &Target, input: &[u8]) -> (i32, Vec<u8>) {
    let mut output = Vec::new();
    let code = serve(target, Cursor::new(input.to_vec()), &mut output);
    (code, output)
}

#[test]
fn the_file_of_the_connection_is_taken_only_when_it_names_the_loopback_server_and_a_credential_of_the_usual_shape() {
    let good = Target::parse(&config("http://127.0.0.1:4242/mcp", &header())).unwrap();
    assert_eq!(good, Target { port: 4242, authorization: header() });
    for url in ["http://example.com:4242/mcp", "http://localhost:4242/mcp", "http://127.0.0.1:4242/other", "http://127.0.0.1:4242/mcp?x=1", "http://127.0.0.1:0/mcp", "http://127.0.0.1:99999/mcp",
                "http://127.0.0.1:+80/mcp", "http://127.0.0.1:/mcp", "https://127.0.0.1:4242/mcp", "http://127.0.0.2:4242/mcp", "http://127.0.0.1:4242@evil/mcp", ""] {
        assert!(Target::parse(&config(url, &header())).is_err(), "{url:?}");
    }
    let (k, s) = (key(), secret());
    for bad in [format!("Bearer {k}.{s}\r\nX-Other: 1"), format!("Bearer {k}.{s}\n"), format!("bearer {k}.{s}"), format!("Bearer {k}"), format!("Bearer {}.{s}", "a".repeat(31)), format!("Bearer {k}.{}", "b".repeat(65)),
                format!("Bearer {}.{s}", "g".repeat(32)), format!("Bearer {k} .{s}"), String::new()] {
        assert!(Target::parse(&config("http://127.0.0.1:4242/mcp", &bad)).is_err(), "{bad:?}");
    }
    for text in ["", "not json", "{}", "{\"mcpServers\": {}}", "{\"mcpServers\": {\"other\": {}}}", "{\"mcpServers\": {\"lico\": {}}}", "[1]"] {
        assert!(Target::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_file_that_is_not_there_is_refused_and_so_are_the_wrong_words() {
    let gone = std::env::temp_dir().join(format!("lico-mcp-stdio-test-{}", lico_util::random::random_hex(6)));
    assert!(Target::read(&gone).is_err());
    assert_eq!(run(&[gone.to_string_lossy().into_owned()]), 2, "no connection: the exit says so");
    assert_eq!(run(&[]), 1);
    assert_eq!(run(&["a".to_string(), "b".to_string()]), 1);
}

#[test]
fn a_request_goes_to_the_host_as_it_was_written_with_the_credential_of_the_file_and_the_answer_comes_back_as_one_line() {
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let pretty = "{\n  \"jsonrpc\": \"2.0\",\n  \"id\": 1,\n  \"result\": {}\n}";
    let (port, taken) = host(vec![answer(200, pretty), answer(200, r#"{"jsonrpc":"2.0","id":"b","result":{"tools":[]}}"#)]);
    let second = r#"{"jsonrpc":"2.0","id":"b","method":"tools/list"}"#;
    let (code, output) = run_with(&target(port), format!("{ping}\n{second}\r\n").as_bytes());
    assert_eq!(code, 0);
    assert_eq!(lines_of(&output), [json!({"jsonrpc": "2.0", "id": 1, "result": {}}), json!({"jsonrpc": "2.0", "id": "b", "result": {"tools": []}})]);
    assert_eq!(String::from_utf8(output).unwrap().matches('\n').count(), 2, "one line for each answer, however the body was laid out");
    let seen = taken.join().unwrap();
    assert_eq!(seen.len(), 2, "one request to the host for each line");
    for (request, body) in seen.iter().zip([ping, second]) {
        let text = String::from_utf8(request.clone()).unwrap();
        let (head, sent) = text.split_once("\r\n\r\n").unwrap();
        assert_eq!(sent, body, "the body goes as it came, and a `\\r` before the line end is not part of it");
        assert!(head.starts_with("POST /mcp HTTP/1.1\r\n"), "{head}");
        for line in [format!("Host: 127.0.0.1:{port}"), format!("Authorization: {}", header()), format!("Content-Length: {}", body.len()), "Content-Type: application/json".to_string(), "Connection: close".to_string()] {
            assert!(head.lines().any(|l| l == line), "{line}: {head}");
        }
    }
}

#[test]
fn a_notification_writes_nothing_and_a_request_the_host_refused_gets_an_error_with_its_own_id_and_never_the_credential() {
    let refused = answer(401, r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32000,"message":"unauthorized"}}"#);
    let (port, taken) = host(vec![answer(202, ""), refused.clone(), refused.clone(), refused, answer(400, r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}}"#)]);
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tools/list\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":\"abc\",\"method\":\"tools/call\"}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\"}\n",
        "{not json\n"
    );
    let (code, output) = run_with(&target(port), input.as_bytes());
    assert_eq!(code, 0);
    let got = lines_of(&output);
    assert_eq!(got.len(), 2, "the notifications and the line with no id are answered with nothing: {got:?}");
    assert_eq!((got[0]["id"].clone(), got[0]["error"]["code"].clone()), (json!(7), json!(-32000)));
    assert_eq!((got[1]["id"].clone(), got[1]["error"]["code"].clone()), (json!("abc"), json!(-32000)));
    assert!(got[0]["error"]["message"].as_str().unwrap().contains("401"), "{got:?}");
    let text = String::from_utf8(output).unwrap();
    assert!(!text.contains(&key()) && !text.contains(&secret()) && !text.contains("Bearer"), "the credential is never written back: {text}");
    assert_eq!(taken.join().unwrap().len(), 5, "every line was sent: the host decides what a line is");
}

#[test]
fn a_host_that_is_not_there_or_says_nothing_or_says_what_is_not_json_gives_an_error_with_the_id_and_the_relay_goes_on() {
    let free = {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.local_addr().unwrap().port()
    };
    let line = r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#;
    let (code, output) = run_with(&target(free), format!("{line}\n{line}\n").as_bytes());
    assert_eq!(code, 0);
    let got = lines_of(&output);
    assert_eq!(got.len(), 2, "a host that is not there does not end the relay, and each request has its answer");
    assert!(got.iter().all(|g| g["id"] == 3 && g["error"]["code"] == -32000 && g["error"]["message"].as_str().unwrap().contains("not there")), "{got:?}");
    // a host that takes the request and closes without a word, one that answers with a body that is not JSON, one that answers with half a head
    let (port, taken) = host(vec![Vec::new(), answer(200, "<html>"), b"HTTP/1.1 200 OK\r\nContent-Le".to_vec()]);
    let (_, output) = run_with(&target(port), format!("{line}\n{line}\n{line}\n").as_bytes());
    let got = lines_of(&output);
    assert_eq!(got.len(), 3, "{got:?}");
    assert!(got.iter().all(|g| g["id"] == 3 && g["error"]["code"] == -32000), "{got:?}");
    taken.join().unwrap();
}

#[test]
fn a_line_over_the_limit_is_answered_with_an_error_and_dropped_and_the_next_line_is_read() {
    let ping = r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#;
    let (port, taken) = host(vec![answer(200, r#"{"jsonrpc":"2.0","id":9,"result":{}}"#)]);
    let mut input = vec![b'x'; MAX_REQUEST + 1];
    input.push(b'\n');
    input.extend_from_slice(ping.as_bytes());
    input.push(b'\n');
    let (_, output) = run_with(&target(port), &input);
    let got = lines_of(&output);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!((got[0]["id"].clone(), got[0]["error"]["code"].clone()), (Value::Null, json!(-32000)));
    assert_eq!(got[1]["result"], json!({}), "the line after it is a request like any other");
    assert_eq!(taken.join().unwrap().len(), 1, "the long line was never sent");
    // a line of exactly the limit is a request
    let (port, taken) = host(vec![answer(200, r#"{"jsonrpc":"2.0","id":1,"result":{}}"#)]);
    let head = r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":{"pad":""#;
    let tail = r#""}}"#;
    let line = format!("{head}{}{tail}\n", "x".repeat(MAX_REQUEST - head.len() - tail.len()));
    assert_eq!(line.len(), MAX_REQUEST + 1);
    let (_, output) = run_with(&target(port), line.as_bytes());
    assert_eq!(lines_of(&output).len(), 1);
    assert!(taken.join().unwrap()[0].len() > MAX_REQUEST, "the host got the whole line");
}

#[test]
fn empty_lines_and_a_last_line_with_no_line_end_are_not_requests() {
    let free = {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.local_addr().unwrap().port()
    };
    let (code, output) = run_with(&target(free), b"\n  \r\n\t\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}");
    assert_eq!((code, output.len()), (0, 0), "nothing was a whole request: no connection was tried, so no error was written");
}

#[test]
fn a_blank_line_between_requests_and_an_unfinished_last_line_are_never_sent_to_the_host() {
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let (port, taken) = host(vec![answer(200, r#"{"jsonrpc":"2.0","id":1,"result":{}}"#)]);
    let (code, output) = run_with(&target(port), format!("\n  \r\n\t\n{ping}\n \n{}", ping.replace("\"id\":1", "\"id\":2")).as_bytes());
    assert_eq!(code, 0);
    assert_eq!(lines_of(&output), [json!({"jsonrpc": "2.0", "id": 1, "result": {}})], "one answer, for the one request: a line with nothing in it is not asked of the host");
    let seen = taken.join().unwrap();
    assert_eq!(seen.len(), 1, "one connection for the one request");
    assert!(String::from_utf8_lossy(&seen[0]).ends_with(ping), "and what it sent is the line with words in it");
}

#[test]
fn the_relay_ends_when_the_program_closes_its_input_and_when_it_can_no_longer_write() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let (port, taken) = host(vec![answer(200, r#"{"jsonrpc":"2.0","id":1,"result":{}}"#)]);
    let two = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n";
    let mut input = Cursor::new(two.to_vec());
    assert_eq!(serve(&target(port), &mut input, &mut Broken), 0);
    assert_eq!(taken.join().unwrap().len(), 1, "the program is gone: the second line is not sent");
    assert_eq!(input.position() as usize, two.iter().position(|b| *b == b'\n').unwrap() + 1, "and it is not even read: the relay stops at the first answer it cannot write");
    assert_eq!(serve(&target(1), Cursor::new(Vec::new()), &mut Vec::new()), 0, "an input that ends at once");
}

#[test]
fn the_answer_is_cut_at_the_length_it_says_and_a_head_that_is_not_whole_is_an_error() {
    assert_eq!(split(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}extra"), Ok((200, b"{}".to_vec())));
    assert_eq!(split(b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n"), Ok((202, Vec::new())));
    assert_eq!(split(b"HTTP/1.1 200 OK\r\n\r\n{}"), Ok((200, b"{}".to_vec())), "with no length the rest is the body");
    assert_eq!(split(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n{}"), Ok((200, b"{}".to_vec())), "a body shorter than it said is what there is");
    for bad in [&b""[..], b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n", b"garbage\r\n\r\n", b"HTTP/1.1 abc\r\n\r\n", b"\xff\xfe\r\n\r\n"] {
        assert!(split(bad).is_err(), "{bad:?}");
    }
    let mut big = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
    big.extend(std::iter::repeat_n(b'x', MAX_ANSWER + 1));
    assert!(split(&big).is_err(), "an answer over its limit is an error, not a piece of one");
}

#[test]
fn only_a_number_or_a_string_is_an_id_that_an_answer_can_carry() {
    assert_eq!(request_id(br#"{"id":5}"#), Some(json!(5)));
    assert_eq!(request_id(br#"{"id":"a"}"#), Some(json!("a")));
    for line in [&br#"{"id":null}"#[..], br#"{"id":[1]}"#, br#"{"id":true}"#, br#"{"method":"x"}"#, b"not json", b"", br#"[{"id":1}]"#] {
        assert_eq!(request_id(line), None, "{}", String::from_utf8_lossy(line));
    }
    assert_eq!(refusal(None, "x"), None, "a notification is not answered, not even with an error");
    let said: Value = serde_json::from_str(&refusal(Some(json!(4)), "why").unwrap()).unwrap();
    assert_eq!(said, json!({"jsonrpc": "2.0", "id": 4, "error": {"code": -32000, "message": "lico: why"}}));
}
