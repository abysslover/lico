//! The receiver against a source of our own on a private X server. The two ways a source addresses the proxy are both here: GTK names the real window in its messages, Chrome the
//! proxy, and each takes only an answer that names the same one (measured with both, M29-P14).

use super::super::x_support::{fake_png, head, serve, Owner, Serve, Xvfb};
use super::*;
use std::os::unix::ffi::OsStrExt;
use std::sync::mpsc::{channel, Receiver};
use std::thread::JoinHandle;

const LIMITS: ReadLimits = ReadLimits { text_max: 4096, image_max: 300_000, deadline: Duration::from_millis(1500) };

/// A window that can be dropped on, the receiver that listens for it, and a source beside it.
struct Rig {
    conn: RustConnection,
    top: u32,
    proxy: u32,
    source: u32,
    takes: Arc<AtomicBool>,
    told: Receiver<Signal>,
    done: Option<JoinHandle<Result<(), ClipError>>>,
    xvfb: Xvfb,
}

impl Rig {
    fn new() -> Rig {
        let xvfb = Xvfb::start();
        let (conn, num) = (0..20).find_map(|_| x11rb::connect(Some(&xvfb.name)).ok().or_else(|| { std::thread::sleep(Duration::from_millis(100)); None })).expect("the test display");
        let root = conn.setup().roots[num].root;
        let window = || {
            let id = conn.generate_id().unwrap();
            conn.create_window(0, id, root, 0, 0, 50, 50, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new()).unwrap().check().unwrap();
            id
        };
        let (top, source) = (window(), window());
        let takes = Arc::new(AtomicBool::new(true));
        let (tx, told) = channel();
        let (name, flag) = (xvfb.name.clone(), takes.clone());
        let done = std::thread::spawn(move || listen(Some(&name), top, &LIMITS, &flag, &|signal| tx.send(signal).is_ok()));
        let mut rig = Rig { conn, top, proxy: 0, source, takes, told, done: Some(done), xvfb };
        let until = Instant::now() + Duration::from_secs(10);
        while rig.proxy == 0 {
            assert!(Instant::now() < until, "the window names its proxy");
            rig.proxy = rig.window_property(top, b"XdndProxy");
        }
        rig
    }

    fn atom(&self, name: &[u8]) -> Atom {
        self.conn.intern_atom(false, name).unwrap().reply().unwrap().atom
    }

    fn window_property(&self, window: u32, name: &[u8]) -> u32 {
        let reply = self.conn.get_property(false, window, self.atom(name), AtomEnum::ANY, 0, 1).unwrap().reply().unwrap();
        let first = reply.value32().and_then(|mut v| v.next());
        first.unwrap_or(0)
    }

    fn say(&self, kind: &[u8], named: u32, data: [u32; 5]) {
        self.conn.send_event(false, self.proxy, EventMask::NO_EVENT, ClientMessageEvent::new(32, named, self.atom(kind), data)).unwrap();
        self.conn.flush().unwrap();
    }

    /// The answer of this kind that the receiver sent to the source.
    fn heard(&self, kind: &[u8]) -> [u32; 5] {
        let (kind, until) = (self.atom(kind), Instant::now() + Duration::from_secs(10));
        loop {
            if let Some(Event::ClientMessage(e)) = self.conn.poll_for_event().unwrap() {
                assert_eq!(e.type_, kind);
                return e.data.as_data32();
            }
            assert!(Instant::now() < until, "no answer");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn enter(&self, named: u32, types: &[&str]) {
        let atoms: Vec<Atom> = types.iter().map(|t| self.atom(t.as_bytes())).collect();
        let more = atoms.len() > 3;
        if more {
            self.conn.change_property32(PropMode::REPLACE, self.source, self.atom(b"XdndTypeList"), AtomEnum::ATOM, &atoms).unwrap();
        }
        let shown = |i: usize| if more { 0 } else { atoms.get(i).copied().unwrap_or(0) };
        self.say(b"XdndEnter", named, [self.source, VERSION << 24 | u32::from(more), shown(0), shown(1), shown(2)]);
    }

    /// Enters, moves and lets go, with `serve` holding what is dragged; the answer to the move, the answer to the drop and what the caller was told of the drop.
    fn drop_of(&self, named: u32, serve: Serve) -> ([u32; 5], [u32; 5], Signal) {
        let types: Vec<&str> = serve.targets.iter().map(|t| t.0).collect();
        self.enter(named, &types);
        let _owner = Owner::start(&self.xvfb.name, "XdndSelection", serve);
        self.say(b"XdndPosition", named, [self.source, 0, 0, 0, self.atom(b"XdndActionCopy")]);
        let status = self.heard(b"XdndStatus");
        self.say(b"XdndDrop", named, [self.source, 0, 0, 0, 0]);
        let finished = self.heard(b"XdndFinished");
        let last = loop {
            match self.told.recv_timeout(Duration::from_secs(10)).unwrap() {
                Signal::Over => {}
                other => break other,
            }
        };
        (status, finished, last)
    }

    fn taken(&self, named: u32, serve: Serve) -> Dropped {
        let copy = self.atom(b"XdndActionCopy");
        let (status, finished, told) = self.drop_of(named, serve);
        assert_eq!((status[0], status[1], status[4]), (named, 1, copy), "the answer names the window the message named");
        assert_eq!((finished[0], finished[1], finished[2]), (named, 1, copy));
        match told {
            Signal::Let(Ok(dropped)) => dropped,
            other => panic!("{other:?}"),
        }
    }
}

fn image(bytes: Vec<u8>, width: u32, height: u32) -> Image {
    Image { bytes, width, height, smaller: false }
}

#[test]
fn files_a_web_picture_in_pieces_and_text_arrive_whichever_window_the_source_names() {
    let rig = Rig::new();
    let dir = std::env::temp_dir().join(format!("lico_drag_{}_{}", std::process::id(), lico_util::random::random_hex(4)));
    std::fs::create_dir(&dir).unwrap();
    let (small, big) = (fake_png(40, 30, 2000), fake_png(50, 20, 250_000));
    let file = dir.join("a b%.png");
    std::fs::write(&file, &small).unwrap();
    let uri = format!("file://{}/a%20b%25.png\r\n", dir.display()).into_bytes();
    for named in [rig.top, rig.proxy] {
        // one file that is a picture is read; two files are only named
        let one = rig.taken(named, serve(vec![("text/plain", b"not this".to_vec()), ("text/uri-list", uri.clone())]));
        assert_eq!(one, Dropped::Files { paths: vec![file.clone()], shows: Shows::Picture(image(small.clone(), 40, 30)) });
        let two = rig.taken(named, serve(vec![("text/uri-list", [&uri[..], b"file:///etc/hostname\r\n"].concat())]));
        assert_eq!(two, Dropped::Files { paths: vec![file.clone(), "/etc/hostname".into()], shows: Shows::Nothing });
        // what Chrome offers for a picture of a page: more than three forms, no list of files, no image/png; here it also comes in pieces
        let chrome = vec![("text/x-moz-url", b"x".to_vec()), ("UTF8_STRING", b"http://x.test/a".to_vec()), ("text/html", b"<img>".to_vec()), ("application/octet-stream", big.clone())];
        let picture = rig.taken(named, Serve { chunk: Some(60_000), ..serve(chrome) });
        assert_eq!(picture, Dropped::Picture(image(big.clone(), 50, 20)));
        // a list of web addresses names no file, bytes that are no picture are none: the text is what is left
        let link = vec![("text/uri-list", b"http://x.test/a\r\n".to_vec()), ("application/octet-stream", vec![7; 50]), ("UTF8_STRING", "\u{ac00} word".as_bytes().to_vec())];
        assert_eq!(rig.taken(named, serve(link)), Dropped::Text("\u{ac00} word".into()));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_drag_that_cannot_be_used_is_refused_and_the_next_one_is_taken() {
    let rig = Rig::new();
    // nothing in it can be read: the source is told no, and the caller is not told of it at all until it goes
    let (status, finished, told) = rig.drop_of(rig.top, serve(vec![("application/x-other", b"x".to_vec())]));
    assert_eq!((status[1], status[4], finished[1], told), (0, 0, 0, Signal::Left));
    // the window has no place for a drop now
    rig.takes.store(false, Ordering::Relaxed);
    let (status, finished, told) = rig.drop_of(rig.top, serve(vec![("UTF8_STRING", b"x".to_vec())]));
    assert_eq!((status[1], finished[1], told), (0, 0, Signal::Left));
    rig.takes.store(true, Ordering::Relaxed);
    // over the limit, and a source that never answers: the reason, within the deadline
    let reason = |(_, finished, told): ([u32; 5], [u32; 5], Signal)| match told {
        Signal::Let(Err(e)) => (finished[1], e.reason),
        other => panic!("{other:?}"),
    };
    assert_eq!(reason(rig.drop_of(rig.top, serve(vec![("image/png", fake_png(9, 9, 300_001))]))), (0, "too_large"));
    assert_eq!(reason(rig.drop_of(rig.top, serve(vec![("image/png", head(8001, 9))]))), (1, "too_large"), "the source has its answer before the picture is looked at");
    let since = Instant::now();
    assert_eq!(reason(rig.drop_of(rig.top, Serve { ignore: true, ..serve(vec![("image/png", vec![]), ("UTF8_STRING", vec![])]) })), (0, "timeout"));
    assert!(since.elapsed() < LIMITS.deadline * 2, "one deadline for all the forms: {:?}", since.elapsed());
    // it goes away without letting go; a message of a drag that did not come in is not answered
    rig.enter(rig.top, &["UTF8_STRING"]);
    rig.say(b"XdndPosition", rig.top, [rig.source, 0, 0, 0, 0]);
    assert_eq!(rig.heard(b"XdndStatus")[1], 1);
    rig.say(b"XdndLeave", rig.top, [rig.source, 0, 0, 0, 0]);
    rig.say(b"XdndPosition", rig.top, [rig.source, 0, 0, 0, 0]);
    assert_eq!([rig.told.recv().unwrap(), rig.told.recv().unwrap()], [Signal::Over, Signal::Left]);
    assert_eq!(rig.taken(rig.top, serve(vec![("UTF8_STRING", b"still here".to_vec())])), Dropped::Text("still here".into()));
}

#[test]
fn the_receiver_ends_with_its_window() {
    let mut rig = Rig::new();
    assert_eq!(rig.window_property(rig.proxy, b"XdndProxy"), rig.proxy, "the proxy names itself, as the protocol asks");
    rig.conn.destroy_window(rig.top).unwrap();
    rig.conn.flush().unwrap();
    assert_eq!(rig.done.take().unwrap().join().unwrap(), Ok(()));
}

#[test]
fn the_list_of_files_is_read_as_it_is_written_and_web_addresses_are_no_files() {
    let list = b"# a remark\r\nfile:///a/b%20c.png\r\nhttp://x.test/file:///etc/passwd\r\nfile://host/d\nfile://nopath\r\nFILE\r\nfile:///bad%2\r\nfile:///%zz%EA%B0%80\0";
    let found = local_files(list);
    let names: Vec<&[u8]> = found.iter().map(|p| p.as_os_str().as_bytes()).collect();
    assert_eq!(names, [&b"/a/b c.png"[..], b"/d", b"/bad%2", "/%zz\u{ac00}".as_bytes()]);
    assert_eq!(local_files("file:///x\n".repeat(100).as_bytes()).len(), FILES_MAX);
}
