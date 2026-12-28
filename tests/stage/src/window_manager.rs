//! A small window manager for a private display. It is a MODEL of one, not mutter: it follows the part of the EWMH standard that decides whether a window begins maximized, and can be told to
//! behave as a real one was seen to.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{self, AtomEnum, ConnectionExt as _, EventMask, PropMode, Window as Id};
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

use crate::Display;

/// How it behaves.
#[derive(Clone, Copy, Default)]
pub struct Manages {
    /// A window is taken so long after it asked to be shown.
    pub after: Duration,
    /// A `_NET_WM_STATE` message is dropped, as the mutter of the owner dropped the one of `lico gui`: no maximized window, the size as it was asked for. One for a window that is not taken yet
    /// is dropped always.
    pub ignores_messages: bool,
    /// The state a window asks for before it is shown is not looked at.
    pub ignores_the_first_state: bool,
}

pub struct WindowManager {
    over: Arc<AtomicBool>,
    works: Option<JoinHandle<()>>,
}

impl WindowManager {
    /// Takes the display; returns when it has it.
    #[track_caller]
    pub fn on(display: &Display, manages: Manages) -> WindowManager {
        let over = Arc::new(AtomicBool::new(false));
        let (name, stop, (ready, is_ready)) = (display.name.clone(), over.clone(), mpsc::channel());
        let works = std::thread::spawn(move || {
            let mut at_work = AtWork::new(&name, manages);
            ready.send(()).unwrap();
            while !stop.load(Ordering::Relaxed) {
                at_work.turn();
            }
        });
        is_ready.recv().expect("the window manager has the display");
        WindowManager { over, works: Some(works) }
    }
}

impl Drop for WindowManager {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        let _ = self.works.take().unwrap().join();
    }
}

struct AtWork {
    conn: x11rb::rust_connection::RustConnection,
    size: (u32, u32),
    /// `_NET_WM_STATE` and the two states of it that maximize.
    state: u32,
    both: [u32; 2],
    manages: Manages,
    managed: HashSet<Id>,
    maximized: HashSet<Id>,
    /// The size an unmaximized window asked for last.
    asked: HashMap<Id, (u32, u32)>,
    /// When a window is taken, and whether it asked to be maximized.
    waiting: Vec<(Instant, Id, bool)>,
}

impl AtWork {
    fn new(name: &str, manages: Manages) -> AtWork {
        let (conn, number) = x11rb::connect(Some(name)).unwrap();
        let screen = &conn.setup().roots[number];
        let (root, size) = (screen.root, (screen.width_in_pixels.into(), screen.height_in_pixels.into()));
        let atom = |name: &str| conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
        let (state, both) = (atom("_NET_WM_STATE"), [atom("_NET_WM_STATE_MAXIMIZED_VERT"), atom("_NET_WM_STATE_MAXIMIZED_HORZ")]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        conn.change_window_attributes(root, &xproto::ChangeWindowAttributesAux::new().event_mask(mask)).unwrap().check().expect("no other window manager");
        AtWork { conn, size, state, both, manages, managed: HashSet::new(), maximized: HashSet::new(), asked: HashMap::new(), waiting: Vec::new() }
    }

    fn turn(&mut self) {
        let now = Instant::now();
        while let Some(at) = self.waiting.iter().position(|(due, ..)| *due <= now) {
            let (_, window, wants) = self.waiting.remove(at);
            self.managed.insert(window);
            if wants && !self.manages.ignores_the_first_state {
                self.maximize(window, true);
            }
            let _ = self.conn.map_window(window);
        }
        let _ = self.conn.flush();
        match self.conn.poll_for_event() {
            Ok(Some(event)) => self.takes(event),
            _ => std::thread::sleep(Duration::from_millis(5)),
        }
    }

    fn takes(&mut self, event: Event) {
        match event {
            Event::MapRequest(e) => {
                let wants = self.wants_all_of_it(e.window);
                self.waiting.push((Instant::now() + self.manages.after, e.window, wants));
            }
            Event::ConfigureRequest(e) if !self.maximized.contains(&e.window) => {
                self.asked.insert(e.window, (e.width.into(), e.height.into()));
                let _ = self.conn.configure_window(e.window, &xproto::ConfigureWindowAux::from_configure_request(&e));
            }
            Event::ClientMessage(e) if e.type_ == self.state && !self.manages.ignores_messages && self.managed.contains(&e.window) => {
                let [action, first, second, ..] = e.data.as_data32();
                if self.both.contains(&first) || self.both.contains(&second) {
                    let on = action == 1 || (action == 2 && !self.maximized.contains(&e.window));
                    self.maximize(e.window, on);
                }
            }
            _ => {}
        }
    }

    fn wants_all_of_it(&self, window: Id) -> bool {
        let said = self.conn.get_property(false, window, self.state, AtomEnum::ATOM, 0, 32).ok().and_then(|asked| asked.reply().ok());
        let states: Vec<u32> = said.iter().filter_map(|r| r.value32()).flatten().collect();
        self.both.iter().all(|one| states.contains(one))
    }

    /// What goes wrong here is a window that went away: no matter of ours.
    fn maximize(&mut self, window: Id, on: bool) {
        let place = |(width, height)| xproto::ConfigureWindowAux::new().x(0).y(0).width(width).height(height);
        if on && self.maximized.insert(window) {
            let _ = self.conn.configure_window(window, &place(self.size));
            let _ = self.conn.change_property32(PropMode::REPLACE, window, self.state, AtomEnum::ATOM, &self.both);
        } else if !on && self.maximized.remove(&window) {
            let _ = self.conn.configure_window(window, &place(self.asked.get(&window).copied().unwrap_or((1200, 800))));
            let _ = self.conn.delete_property(window, self.state);
        }
    }
}
