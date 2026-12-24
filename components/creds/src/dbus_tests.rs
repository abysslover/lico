//! The tests of the wire: what is written and what is read, where the bus is found, and a call against a stand-in bus (`test_support.rs`).
//! No test reaches a bus of the machine: a stream is one end of a pair, or a socket in a folder of the test.

use super::*;
use crate::test_support::{bus, failed, folder, other, returned, serve, Bytes, WELCOME};
use std::os::unix::net::UnixListener;

/// A bus whose answer comes a byte at a time; `None` is a read that a signal interrupted.
struct Halting(Vec<Option<u8>>);

impl Read for Halting {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.0.is_empty() {
            return Ok(0);
        }
        match self.0.remove(0) {
            None => Err(std::io::ErrorKind::Interrupted.into()),
            Some(byte) => {
                buf[0] = byte;
                Ok(1)
            }
        }
    }
}

fn halting(parts: &[&[u8]]) -> Halting {
    Halting(parts.iter().flat_map(|part| if part.is_empty() { vec![None] } else { part.iter().map(|b| Some(*b)).collect() }).collect())
}

#[test]
fn the_answer_of_the_bus_is_read_across_interrupted_reads_and_a_bus_that_ends_or_never_ends_its_line_is_no_bus() {
    assert_eq!(answer_line(&mut halting(&[b"", b"OK 1234", b"", b"", b"abcd\r", b"", b"\n"])).unwrap(), b"OK 1234abcd\r\n");
    assert!(matches!(answer_line(&mut halting(&[b"OK 12", b""])), Err(Error::NoBus)), "the bus went away in the middle of its line");
    assert!(matches!(answer_line(&mut halting(&[&[b'x'; 300]])), Err(Error::NoBus)), "a line without an end");
}

fn written(values: &[Value]) -> Vec<u8> {
    let mut buf = Vec::new();
    for value in values {
        marshal(&mut buf, value);
    }
    buf
}

#[test]
fn each_value_is_written_at_its_own_boundary_with_its_length() {
    assert_eq!(written(&[Value::U32(5)]), [5, 0, 0, 0], "nothing is put before a value that stands at its boundary");
    assert_eq!(written(&[Value::Byte(7), Value::Bool(true), Value::Byte(9), Value::U32(0x0102_0304)]), [7, 0, 0, 0, 1, 0, 0, 0, 9, 0, 0, 0, 4, 3, 2, 1]);
    assert_eq!(
        written(&[Value::Byte(1), Value::Str("ab".into()), Value::Path("/c".into())]),
        [1, 0, 0, 0, 2, 0, 0, 0, b'a', b'b', 0, 0, 2, 0, 0, 0, b'/', b'c', 0]
    );
    assert_eq!(written(&[Value::Sig("su".into()), Value::Variant(Box::new(Value::U32(3)))]), [2, b's', b'u', 0, 1, b'u', 0, 0, 3, 0, 0, 0]);
}

#[test]
fn an_array_is_written_with_the_length_of_its_elements_alone_where_it_began() {
    assert_eq!(written(&[byte_array(&[1, 2, 3])]), [3, 0, 0, 0, 1, 2, 3]);
    let pairs = Value::Array("(yv)".into(), vec![Value::Struct(vec![Value::Byte(5), Value::Variant(Box::new(Value::U32(9)))])]);
    assert_eq!(written(&[pairs.clone()]), [8, 0, 0, 0, 0, 0, 0, 0, 5, 1, b'u', 0, 9, 0, 0, 0], "the pad before the first struct is not of the length");
    assert_eq!(written(&[Value::Byte(0xee), pairs]), [0xee, 0, 0, 0, 8, 0, 0, 0, 5, 1, b'u', 0, 9, 0, 0, 0], "the length stands where the array began");
    let entry = Value::DictEntry(Box::new(Value::Str("k".into())), Box::new(Value::Str("v".into())));
    assert_eq!(written(&[Value::Array("{ss}".into(), vec![entry])]), [14, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, b'k', 0, 0, 0, 1, 0, 0, 0, b'v', 0]);
    assert_eq!(written(&[Value::Array("{ss}".into(), Vec::new())]), [0; 8], "an array of nothing still stands at the boundary of its elements");
}

/// One complete type of `sig` read from `data` at `pos`: the value, how much of the signature it took, and where the reading stands after it.
fn one(sig: &str, data: &[u8], pos: usize) -> Result<(Value, usize, usize), Error> {
    let mut reader = Reader { data, pos, depth: 0 };
    let mut at = 0;
    let value = reader.value(sig.as_bytes(), &mut at)?;
    Ok((value, at, reader.pos))
}

/// Every type of `sig` read from `data`, which must be read to its end.
fn all(sig: &str, data: &[u8]) -> Vec<Value> {
    let mut reader = Reader { data, pos: 0, depth: 0 };
    let (mut at, mut values) = (0, Vec::new());
    while at < sig.len() {
        values.push(reader.value(sig.as_bytes(), &mut at).unwrap());
    }
    assert_eq!((at, reader.pos), (sig.len(), data.len()), "{sig}: the signature and the bytes are read to their end");
    values
}

/// The word with which `data` is refused as `sig`.
fn refused(sig: &str, data: &[u8]) -> &'static str {
    match one(sig, data, 0) {
        Err(Error::Protocol(why)) => why,
        other => panic!("{sig}: {:?}", other.map(|read| read.0)),
    }
}

#[test]
fn each_value_is_read_from_its_own_boundary() {
    assert_eq!(one("u", &[0xff, 0, 0, 0, 1, 0, 0, 0], 1).unwrap(), (Value::U32(1), 1, 8));
    assert_eq!(one("y", &[0xff, 9], 1).unwrap(), (Value::Byte(9), 1, 2), "the last byte of a message is read");
    assert_eq!(one("b", &[1, 0, 0, 0], 0).unwrap().0, Value::Bool(true));
    assert_eq!(one("b", &[0, 0, 0, 0], 0).unwrap().0, Value::Bool(false));
    assert_eq!(one("s", &Bytes::new().text("h\u{e9}llo").0, 0).unwrap(), (Value::Str("h\u{e9}llo".into()), 1, 11));
    assert_eq!(one("o", &Bytes::new().text("/a").0, 0).unwrap().0, Value::Path("/a".into()));
    assert_eq!(one("g", &[2, b'a', b'y', 0], 0).unwrap(), (Value::Sig("ay".into()), 1, 4));
    assert_eq!(one("v", &[1, b'u', 0, 0, 6, 0, 0, 0], 0).unwrap(), (Value::Variant(Box::new(Value::U32(6))), 1, 8));
    assert_eq!(one("{su}", &Bytes::new().text("k").u32(4).0, 0).unwrap(), (Value::DictEntry(Box::new(Value::Str("k".into())), Box::new(Value::U32(4))), 4, 12));
}

#[test]
fn what_a_message_does_not_hold_or_may_not_hold_is_refused_by_its_word() {
    assert_eq!(refused("s", &[10, 0, 0, 0, b'a', b'b', b'c']), "short message");
    assert_eq!(refused("u", &[1, 0, 0]), "short message");
    assert_eq!(refused("s", &[2, 0, 0, 0, 0xff, 0xfe, 0]), "string is not UTF-8");
    assert_eq!(refused("g", &[1, 0xff, 0]), "signature is not UTF-8");
    assert_eq!(refused("ay", &[5, 0, 0, 0, 1, 2]), "array too long");
    assert_eq!(refused("x", &[0; 8]), "unsupported type");
    assert_eq!(refused("", &[0; 8]), "bad signature");
    assert_eq!(refused("a", &[0; 8]), "bad signature");
    assert_eq!(refused("a(y", &[0; 8]), "unbalanced signature");
    assert_eq!(refused("{sus}", &Bytes::new().text("k").u32(1).text("v").0), "bad dictionary entry");
    assert_eq!(refused("()", &[0; 8]), "empty struct");
}

#[test]
fn the_values_that_hold_others_are_read_whole_and_what_follows_them_after() {
    let twenty: Vec<u8> = (1..=20).collect();
    assert_eq!(all("ay", &Bytes::new().u32(20).raw(&twenty).0), [byte_array(&twenty)], "a value that was read leaves the depth where it was");
    assert_eq!(all("ayu", &Bytes::new().u32(0).u32(7).0), [byte_array(&[]), Value::U32(7)], "an array of nothing takes nothing of what follows");
    let pair = |code: u8, n: u32| Value::Struct(vec![Value::Byte(code), Value::Variant(Box::new(Value::U32(n)))]);
    assert_eq!(
        all("a(yv)u", &Bytes::new().u32(16).to(8).raw(&[5, 1, b'u', 0]).u32(9).raw(&[6, 1, b'u', 0]).u32(10).u32(4).0),
        [Value::Array("(yv)".into(), vec![pair(5, 9), pair(6, 10)]), Value::U32(4)]
    );
    assert_eq!(
        all("a{ss}", &Bytes::new().u32(14).to(8).text("k").text("v").0),
        [Value::Array("{ss}".into(), vec![Value::DictEntry(Box::new(Value::Str("k".into())), Box::new(Value::Str("v".into())))])]
    );
    assert_eq!(
        all("aay", &Bytes::new().u32(13).u32(2).raw(&[1, 2]).u32(1).raw(&[3]).0),
        [Value::Array("ay".into(), vec![byte_array(&[1, 2]), byte_array(&[3])])]
    );
    assert_eq!(
        all("a((y)u)", &Bytes::new().u32(8).to(8).raw(&[7]).u32(2).0),
        [Value::Array("((y)u)".into(), vec![Value::Struct(vec![Value::Struct(vec![Value::Byte(7)]), Value::U32(2)])])]
    );
    assert_eq!(
        all("(oayays)b", &Bytes::new().text("/s").u32(0).u32(3).raw(b"key").text("text/plain").u32(1).0),
        [Value::Struct(vec![Value::Path("/s".into()), byte_array(&[]), byte_array(b"key"), Value::Str("text/plain".into())]), Value::Bool(true)]
    );
}

/// Arrays inside one another, `levels` deep, around one byte: the signature and the bytes.
fn nested(levels: usize) -> (String, Vec<u8>) {
    let mut data = vec![1, 0, 0, 0, 42];
    for _ in 1..levels {
        data = Bytes::new().u32(data.len() as u32).raw(&data).0;
    }
    ("a".repeat(levels) + "y", data)
}

#[test]
fn values_inside_one_another_are_read_sixteen_deep_and_no_deeper() {
    let (sig, data) = nested(15);
    let mut expected = byte_array(&[42]);
    for level in 2..=15 {
        expected = Value::Array("a".repeat(level - 1) + "y", vec![expected]);
    }
    assert_eq!(one(&sig, &data, 0).unwrap().0, expected, "the byte is the sixteenth value");
    let (sig, data) = nested(16);
    assert_eq!(refused(&sig, &data), "nested too deeply");
}

#[test]
fn a_percent_and_two_hex_digits_in_an_address_are_one_byte_and_anything_else_is_itself() {
    for (escaped, plain) in [("%41", "A"), ("a%41", "aA"), ("%41b", "Ab"), ("%41%42", "AB"), ("%2Frun%2f1", "/run/1"), ("a41", "a41"), ("%4", "%4"), ("%", "%"), ("%zz", "%zz"), ("/run/user/1000/bus", "/run/user/1000/bus"), ("", "")] {
        assert_eq!(unescape(escaped), plain, "{escaped}");
    }
}

fn listening(dir: &std::path::Path, name: &str) -> UnixListener {
    let listener = UnixListener::bind(dir.join(name)).unwrap();
    listener.set_nonblocking(true).unwrap();
    listener
}

/// Whether someone came to the listener since it was last asked.
fn reached(listener: &UnixListener) -> bool {
    listener.accept().is_ok()
}

#[test]
fn an_address_is_a_list_of_ways_and_the_first_that_answers_is_taken() {
    let dir = folder("w");
    let at_path = listening(&dir, "sock");
    let path = dir.join("sock").display().to_string();
    assert!(connect_address(&format!("unix:path={path}")).is_some() && reached(&at_path));
    assert!(connect_address(&format!("tcp:host=localhost,port=1;unix:guid=00ff,path={path}")).is_some() && reached(&at_path), "a way of another kind is passed over, and so is another option");
    assert!(connect_address(&format!("unix:path={}/gone;unix:path={path}", dir.display())).is_some() && reached(&at_path), "a way that leads nowhere is passed over");
    let name = format!("lico-creds-test-way-{}", std::process::id());
    let by_name = UnixListener::bind_addr(&SocketAddr::from_abstract_name(name.as_bytes()).unwrap()).unwrap();
    by_name.set_nonblocking(true).unwrap();
    assert!(connect_address(&format!("unix:abstract={name}")).is_some() && reached(&by_name), "a name that is no file");
    assert!(connect_address("").is_none() && connect_address("tcp:host=localhost").is_none());
    assert!(connect_address(&format!("unix:path={}/gone", dir.display())).is_none() && !reached(&at_path));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_bus_is_the_one_of_the_address_and_only_without_an_address_the_one_of_the_runtime_folder() {
    let (a, b) = (folder("a"), folder("b"));
    let (named, of_folder) = (listening(&a, "sock"), listening(&b, "bus"));
    let runtime = || Some(b.display().to_string());
    assert!(session_stream(Some(format!("unix:path={}", a.join("sock").display())), runtime()).is_some());
    assert!(reached(&named) && !reached(&of_folder), "the address is taken, not the folder");
    assert!(session_stream(Some(String::new()), runtime()).is_some());
    assert!(!reached(&named) && reached(&of_folder), "an empty address names nothing");
    assert!(session_stream(None, runtime()).is_some() && reached(&of_folder));
    assert!(session_stream(Some(format!("unix:path={}", a.join("gone").display())), runtime()).is_none() && !reached(&of_folder), "an address that leads nowhere is not replaced");
    assert!(session_stream(None, None).is_none() && session_stream(None, Some(String::new())).is_none());
    for dir in [a, b] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn the_client_names_its_user_then_greets_and_a_call_is_written_as_the_wire_says() {
    let (stream, serving) = bus(|call| returned(call.serial, "", Bytes::new()));
    let mut conn = Conn::over(stream).unwrap();
    assert!(conn.call("org.example.Service", "/thing", "org.example.Thing", "Ask", &[Value::Str("ab".into()), Value::U32(7)]).unwrap().is_empty());
    drop(conn);
    let seen = serving.join().unwrap();
    // each digit of the number of the user as two characters: a 3 and the digit
    let user = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap());
    let digits: String = user.to_string().chars().map(|digit| format!("3{digit}")).collect();
    assert_eq!((seen.auth, seen.began, seen.calls.len()), (format!("AUTH EXTERNAL {digits}"), true, 2));
    let hello = Bytes::new().raw(&[b'l', 1, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0x6d, 0, 0, 0]);
    let hello = hello.raw(&[1, 1, b'o', 0]).text("/org/freedesktop/DBus").to(8).raw(&[2, 1, b's', 0]).text("org.freedesktop.DBus").to(8);
    let hello = hello.raw(&[3, 1, b's', 0]).text("Hello").to(8).raw(&[6, 1, b's', 0]).text("org.freedesktop.DBus").to(8);
    assert_eq!((&seen.calls[0].whole, hello.0.len(), seen.calls[0].sig.as_deref()), (&hello.0, 128, None), "the greeting: the first message, with no values and no signature");
    let asked = Bytes::new().raw(&[b'l', 1, 0, 1, 12, 0, 0, 0, 2, 0, 0, 0, 104, 0, 0, 0]);
    let asked = asked.raw(&[1, 1, b'o', 0]).text("/thing").to(8).raw(&[2, 1, b's', 0]).text("org.example.Thing").to(8);
    let asked = asked.raw(&[3, 1, b's', 0]).text("Ask").to(8).raw(&[6, 1, b's', 0]).text("org.example.Service").to(8);
    let asked = asked.raw(&[8, 1, b'g', 0]).sig("su").to(8).text("ab").u32(7);
    let call = &seen.calls[1];
    assert_eq!(call.whole, asked.0, "the second message: its values after the fields, their signature among the fields");
    assert_eq!(
        (call.serial, call.path.as_str(), call.interface.as_str(), call.member.as_str(), call.destination.as_str(), call.sig.as_deref(), call.body.len()),
        (2, "/thing", "org.example.Thing", "Ask", "org.example.Service", Some("su"), 12)
    );
}

#[test]
fn a_bus_that_does_not_let_the_client_in_is_said_so_and_one_that_goes_away_is_no_bus() {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let serving = std::thread::spawn(move || serve(theirs, b"REJECTED EXTERNAL\r\n", |_| Vec::new()));
    assert!(matches!(Conn::over(ours), Err(Error::Protocol("the bus refused the authentication"))));
    assert!(!serving.join().unwrap().began);
    let (ours, theirs) = UnixStream::pair().unwrap();
    drop(theirs);
    assert!(matches!(Conn::over(ours), Err(Error::NoBus)));
    let (ours, theirs) = UnixStream::pair().unwrap();
    let serving = std::thread::spawn(move || serve(theirs, WELCOME, |_| Vec::new()));
    assert!(matches!(Conn::over(ours), Err(Error::NoBus)), "let in, and then no answer to the greeting");
    assert_eq!(serving.join().unwrap().calls.len(), 1);
}

/// What a call gets from a bus that sends `replies` for it, in that order (the number is the one of the call).
fn answered(replies: impl Fn(u32) -> Vec<Vec<u8>> + Send + 'static) -> Result<Vec<Value>, Error> {
    let (stream, serving) = bus(move |call| replies(call.serial).concat());
    let mut conn = Conn::over(stream).unwrap();
    let got = conn.call("org.example.Service", "/thing", "org.example.Thing", "Ask", &[]);
    drop(conn);
    serving.join().unwrap();
    got
}

#[test]
fn only_the_answer_to_the_call_ends_it() {
    let got = answered(|serial| {
        vec![
            other(4, None, "s", Bytes::new().text("a signal")),
            returned(serial + 1, "s", Bytes::new().text("the answer to another call")),
            other(4, Some(serial), "s", Bytes::new().text("a signal that names the call")),
            other(1, Some(serial), "s", Bytes::new().text("a call that names the call")),
            returned(serial, "s", Bytes::new().text("the answer")),
        ]
    });
    assert_eq!(got.unwrap(), [Value::Str("the answer".into())]);
}

#[test]
fn an_error_of_the_other_side_is_given_by_its_name_and_an_answer_by_its_values() {
    let failure = answered(|serial| vec![failed(serial, "org.example.Error.NoSuchThing")]);
    assert!(matches!(failure, Err(Error::Remote(name)) if name == "org.example.Error.NoSuchThing"));
    let got = answered(|serial| vec![returned(serial, "sub", Bytes::new().text("one").u32(2).u32(1))]).unwrap();
    assert_eq!(got, [Value::Str("one".into()), Value::U32(2), Value::Bool(true)]);
    assert!(answered(|serial| vec![returned(serial, "", Bytes::new())]).unwrap().is_empty());
    let short = answered(|serial| vec![returned(serial, "s", Bytes::new().u32(9))]);
    assert!(matches!(short, Err(Error::Protocol("short message"))), "values that are not as their signature says");
}

#[test]
fn a_message_of_another_byte_order_or_over_the_limit_is_refused() {
    let most_first = answered(|serial| {
        let mut message = returned(serial, "", Bytes::new());
        message[0] = b'B';
        vec![message]
    });
    assert!(matches!(most_first, Err(Error::Protocol("unsupported byte order"))));
    let long_values = answered(|_| vec![Bytes::new().raw(&[b'l', 2, 1, 1]).u32((1 << 20) + 1).u32(77).u32(0).0]);
    assert!(matches!(long_values, Err(Error::Protocol("message too large"))));
    let long_fields = answered(|_| vec![Bytes::new().raw(&[b'l', 2, 1, 1]).u32(0).u32(77).u32((1 << 20) + 1).0]);
    assert!(matches!(long_fields, Err(Error::Protocol("message too large"))));
}
