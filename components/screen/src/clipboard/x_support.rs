//! The support of the clipboard tests against a real X server: one private Xvfb, an owner of our own that offers any list of targets, and a forged PNG.
//! The scenarios are in `tests_x.rs`; the window tests use the same support through the feature `testing` of this crate.

use super::*;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt as _, PropMode, SelectionNotifyEvent, SELECTION_NOTIFY_EVENT};
use x11rb::wrapper::ConnectionExt as _;

pub struct Xvfb {
    child: Child,
    pub name: String,
    _pass: crate::testgate::Pass,
}

impl Xvfb {
    pub fn start() -> Xvfb {
        let pass = crate::testgate::X_SERVERS.enter(); // at most a few private X servers at once: each is 65 to 95 MiB
        let mut child = Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", "320x200x24", "-nolisten", "tcp", "-noreset"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb must be installed for these tests (they never skip)");
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        Xvfb { child, name: format!(":{}", line.trim()), _pass: pass }
    }
}

impl Drop for Xvfb {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What an owner does.
#[derive(Clone, Default)]
pub struct Serve {
    /// The targets it converts to, with the bytes of each.
    pub(super) targets: Vec<(&'static str, Vec<u8>)>,
    /// Whether it answers `TARGETS` (some owners refuse it).
    pub(super) list: bool,
    /// A property over this size goes by the incremental protocol in chunks of this size.
    pub(super) chunk: Option<usize>,
    /// The pause before each chunk.
    pub(super) delay: Duration,
    /// The chunks are not all of one size (every second one is a third as long): a short chunk is not the end, only an empty one is.
    pub(super) irregular: bool,
    /// Takes the selection and ignores every request.
    pub(super) ignore: bool,
}

pub struct Owner {
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}

impl Owner {
    pub fn start(display: &str, selection: &'static str, serve: Serve) -> Owner {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (d, s) = (display.to_string(), stop.clone());
        let join = thread::spawn(move || owner_loop(&d, selection, serve, &s, tx));
        rx.recv_timeout(Duration::from_secs(10)).expect("the owner took the selection");
        Owner { stop, join: Some(join) }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

struct Incr {
    requestor: u32,
    property: u32,
    target: u32,
    data: Vec<u8>,
    pos: usize,
    index: usize,
}

fn owner_loop(display: &str, selection: &str, serve: Serve, stop: &AtomicBool, ready: mpsc::Sender<()>) {
    // a server that has just printed its number can reset the first connection when several start at once: try again a few times
    let (conn, num) = (0..20)
        .find_map(|_| x11rb::connect(Some(display)).ok().or_else(|| { thread::sleep(Duration::from_millis(100)); None }))
        .expect("the test display");
    let root = conn.setup().roots[num].root;
    let win = conn.generate_id().unwrap();
    let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    conn.create_window(0, win, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).unwrap();
    let atom = |n: &str| conn.intern_atom(false, n.as_bytes()).unwrap().reply().unwrap().atom;
    let (sel, targets_atom, incr_atom) = (atom(selection), atom("TARGETS"), atom("INCR"));
    let table: Vec<(Atom, Vec<u8>)> = serve.targets.iter().map(|(n, d)| (atom(n), d.clone())).collect();
    conn.set_selection_owner(win, sel, x11rb::CURRENT_TIME).unwrap();
    conn.flush().unwrap();
    assert_eq!(conn.get_selection_owner(sel).unwrap().reply().unwrap().owner, win, "the owner got the selection");
    ready.send(()).unwrap();
    let mut state: Option<Incr> = None;
    while !stop.load(Ordering::SeqCst) {
        match conn.poll_for_event().unwrap() {
            Some(Event::SelectionRequest(r)) => {
                if serve.ignore {
                    continue;
                }
                let mut property = r.property;
                if r.target == targets_atom {
                    if serve.list {
                        let mut list = vec![targets_atom];
                        list.extend(table.iter().map(|t| t.0));
                        conn.change_property32(PropMode::REPLACE, r.requestor, r.property, AtomEnum::ATOM, &list).unwrap();
                    } else {
                        property = x11rb::NONE;
                    }
                } else if let Some((_, data)) = table.iter().find(|t| t.0 == r.target) {
                    match serve.chunk {
                        Some(c) if data.len() > c => {
                            // the cue of every chunk is the requestor deleting the property: listen to its window
                            conn.change_window_attributes(r.requestor, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE)).unwrap();
                            conn.change_property32(PropMode::REPLACE, r.requestor, r.property, incr_atom, &[data.len() as u32]).unwrap();
                            state = Some(Incr { requestor: r.requestor, property: r.property, target: r.target, data: data.clone(), pos: 0, index: 0 });
                        }
                        _ => {
                            conn.change_property8(PropMode::REPLACE, r.requestor, r.property, r.target, data).unwrap();
                        }
                    }
                } else {
                    property = x11rb::NONE;
                }
                let notify = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor, selection: r.selection, target: r.target, property };
                conn.send_event(false, r.requestor, EventMask::NO_EVENT, notify).unwrap();
                conn.flush().unwrap();
            }
            Some(Event::PropertyNotify(e)) if e.state == Property::DELETE => {
                let mut finished = false;
                if let Some(s) = state.as_mut() {
                    if e.window == s.requestor && e.atom == s.property {
                        thread::sleep(serve.delay);
                        let chunk = if serve.irregular && s.index % 2 == 1 { (serve.chunk.unwrap() / 3).max(1) } else { serve.chunk.unwrap() };
                        s.index += 1;
                        let end = (s.pos + chunk).min(s.data.len());
                        conn.change_property8(PropMode::REPLACE, s.requestor, s.property, s.target, &s.data[s.pos..end]).unwrap();
                        conn.flush().unwrap();
                        finished = s.pos == end; // an empty chunk ends the transfer
                        s.pos = end;
                    }
                }
                if finished {
                    state = None;
                }
            }
            Some(_) => {}
            None => thread::sleep(Duration::from_millis(1)),
        }
    }
}
pub fn serve(targets: Vec<(&'static str, Vec<u8>)>) -> Serve {
    Serve { targets, list: true, ..Default::default() }
}

fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut s = seed | 1;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 24) as u8
        })
        .collect()
}

/// A forged PNG of `total` bytes: a real header with the given size, then noise (the reader looks at the header only).
pub fn fake_png(w: u32, h: u32, total: usize) -> Vec<u8> {
    let mut v = head(w, h);
    v.extend(noise(total - v.len(), 7));
    v
}

/// The 33 bytes a reader looks at, with any width and height (a forged header: nothing after it).
pub fn head(w: u32, h: u32) -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&w.to_be_bytes());
    v.extend_from_slice(&h.to_be_bytes());
    v.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
    v
}
