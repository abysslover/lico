//! Things dragged onto the window from another program, by the protocol of X11 for it (Xdnd).

use crate::Window;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, Property, SelectionNotifyEvent, WindowClass, SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

/// What is dragged, in each form the program offers it: the name of the form and the bytes.
type Forms = Vec<(&'static str, Vec<u8>)>;

/// The program that hands out what is dragged. It ends with this value, also when the test fails.
struct Source {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Source {
    /// It owns the dragged things when this returns.
    fn new(display: String, forms: Forms) -> Source {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (ready, owns) = mpsc::channel();
        let thread = std::thread::spawn(move || serve(display, forms, &stopped, &ready));
        let source = Source { stop, thread: Some(thread) };
        owns.recv_timeout(Duration::from_secs(20)).expect("the dragged things have an owner");
        source
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let ended = self.thread.take().unwrap().join();
        assert!(ended.is_ok() || std::thread::panicking(), "the program that hands out the dragged things failed");
    }
}

/// Answers whoever asks for the dragged things; more than 60 000 bytes go in pieces (INCR).
fn serve(display: String, forms: Forms, stopped: &AtomicBool, ready: &mpsc::Sender<()>) {
    let (oc, onum) = x11rb::connect(Some(&display)).unwrap();
    let oroot = oc.setup().roots[onum].root;
    let owin = oc.generate_id().unwrap();
    oc.create_window(0, owin, oroot, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE)).unwrap().check().unwrap();
    let oat = |n: &[u8]| oc.intern_atom(false, n).unwrap().reply().unwrap().atom;
    let (sel, targets_a, incr_a) = (oat(b"XdndSelection"), oat(b"TARGETS"), oat(b"INCR"));
    let table: Vec<(Atom, Vec<u8>)> = forms.into_iter().map(|(k, v)| (oat(k.as_bytes()), v)).collect();
    oc.set_selection_owner(owin, sel, x11rb::CURRENT_TIME).unwrap();
    oc.flush().unwrap();
    ready.send(()).unwrap();
    let mut incr: Option<(u32, u32, u32, Vec<u8>, usize)> = None;
    while !stopped.load(Ordering::Relaxed) {
        match oc.poll_for_event().unwrap() {
            Some(Event::SelectionRequest(r)) => {
                let mut prop = r.property;
                if r.target == targets_a {
                    let mut list = vec![targets_a];
                    list.extend(table.iter().map(|t| t.0));
                    oc.change_property32(PropMode::REPLACE, r.requestor, prop, AtomEnum::ATOM, &list).unwrap();
                } else if let Some((_, data)) = table.iter().find(|t| t.0 == r.target) {
                    if data.len() > 60_000 {
                        oc.change_window_attributes(r.requestor, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE)).unwrap();
                        oc.change_property32(PropMode::REPLACE, r.requestor, prop, incr_a, &[data.len() as u32]).unwrap();
                        incr = Some((r.requestor, prop, r.target, data.clone(), 0));
                    } else {
                        oc.change_property8(PropMode::REPLACE, r.requestor, prop, r.target, data).unwrap();
                    }
                } else {
                    prop = x11rb::NONE;
                }
                let ev = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: r.time,
                    requestor: r.requestor,
                    selection: r.selection,
                    target: r.target,
                    property: prop,
                };
                oc.send_event(false, r.requestor, EventMask::NO_EVENT, ev).unwrap();
                oc.flush().unwrap();
            }
            Some(Event::PropertyNotify(e)) if e.state == Property::DELETE => {
                if let Some((req, prop, tgt, data, pos)) = incr.as_mut() {
                    if e.window == *req && e.atom == *prop {
                        let end = (*pos + 60_000).min(data.len());
                        oc.change_property8(PropMode::REPLACE, *req, *prop, *tgt, &data[*pos..end]).unwrap();
                        oc.flush().unwrap();
                        let done = *pos == end;
                        *pos = end;
                        if done {
                            incr = None;
                        }
                    }
                }
            }
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    }
}

/// Drags `forms` onto the chat of the window and lets go; whether the window took it. `takes` is what the window must say while the thing is over it, and `held` runs then.
#[track_caller]
pub fn drag_onto(w: &Window, forms: Vec<(&'static str, Vec<u8>)>, takes: bool, held: Option<&dyn Fn()>) -> bool {
    let (conn, num) = x11rb::connect(Some(&w.display.name)).unwrap();
    let root = conn.setup().roots[num].root;
    let atom = |n: &[u8]| conn.intern_atom(false, n).unwrap().reply().unwrap().atom;
    let top = w.id();
    let proxy = conn
        .get_property(false, top, atom(b"XdndProxy"), AtomEnum::ANY, 0, 1)
        .unwrap()
        .reply()
        .unwrap()
        .value32()
        .and_then(|mut v| v.next())
        .filter(|&p| p != 0);
    let target_win = proxy.unwrap_or(top);
    let source = conn.generate_id().unwrap();
    conn.create_window(0, source, root, 0, 0, 10, 10, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE)).unwrap().check().unwrap();

    let atoms: Vec<Atom> = forms.iter().map(|(k, _)| atom(k.as_bytes())).collect();
    let _source = Source::new(w.display.name.clone(), forms); // before XdndEnter: the window asks at once
    let more = atoms.len() > 3;
    if more {
        conn.change_property32(PropMode::REPLACE, source, atom(b"XdndTypeList"), AtomEnum::ATOM, &atoms).unwrap();
    }
    let show = |i: usize| if more { 0 } else { atoms.get(i).copied().unwrap_or(0) };
    let send = |kind: &[u8], data: [u32; 5]| {
        conn.send_event(false, target_win, EventMask::NO_EVENT, ClientMessageEvent::new(32, top, atom(kind), data)).unwrap();
        conn.flush().unwrap();
    };
    let hear = |kind: &[u8]| -> [u32; 5] {
        let want = atom(kind);
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(Event::ClientMessage(e)) = conn.poll_for_event().unwrap() {
                if e.type_ == want {
                    return e.data.as_data32();
                }
            }
            assert!(Instant::now() < until, "no Xdnd reply {:?}", String::from_utf8_lossy(kind));
            std::thread::sleep(Duration::from_millis(2));
        }
    };

    let (wx, wy, ..) = w.display.place(top);
    let coords = ((((wx + 700) as u32) << 16) | ((wy + 400) as u32)) as u32;
    send(b"XdndEnter", [source, (5 << 24) | u32::from(more), show(0), show(1), show(2)]);
    send(b"XdndPosition", [source, 0, coords, 0, atom(b"XdndActionCopy")]);
    let status = hear(b"XdndStatus");
    let accepted = (status[1] & 1) != 0;
    w.until(|u| u["drag"] == json!({"over": true, "takes": takes}));
    if let Some(f) = held {
        f();
    }
    if !accepted {
        send(b"XdndLeave", [source, 0, 0, 0, 0]);
        return false;
    }
    send(b"XdndDrop", [source, 0, 0, 0, 0]);
    // the window says whether it took what was dropped
    hear(b"XdndFinished")[1] & 1 == 1
}
