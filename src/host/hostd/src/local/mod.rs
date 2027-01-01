//! The adapter of the session kind `local` (M16-P06; the session itself is the component `lico-local` since M28-P06e): a Local LLM server on this machine as a session of its own.
//! What is left here is what only the host can do: the driver that plugs the component into the driver port (`driver.rs`), the surface through which the component reaches one
//! session and the host's tools (`HostSurface`), the keys in the person's keyring (`keys.rs`) and the command `lico local-key`. It is registered once, from the root; no module of the
//! cycle names it.

pub(crate) mod hosttools;
mod kept_there;
mod keys;
mod tunnel;

pub use keys::Keyring;

use lico_driver::{Driver, InputImage, Link, Opaque, Target};
use lico_llm_wire::{Message, ToolDef};
use lico_local::{Answer, Begin, Keys, Local, RecordAt, Surface};
use serde_json::{Map, Value};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use crate::core::Shared;
use crate::session::{Session, State};

/// `lico local-key set|clear ADDRESS:PORT`: the key of a model server, in the keyring only (LLM-05). The key comes on standard input and is never an argument. Returns the exit code.
pub fn key_command(args: &[String]) -> i32 {
    use std::io::{IsTerminal, Read};
    let usage = |why: &str| -> i32 {
        eprintln!("{why}\nusage: lico local-key set ADDRESS:PORT   (the key on standard input)\n       lico local-key clear ADDRESS:PORT");
        2
    };
    let (Some(action), Some(endpoint)) = (args.first().map(String::as_str), args.get(1)) else { return usage("a command and an endpoint are needed") };
    let Some(addr) = lico_driver::parse_endpoint(endpoint) else { return usage("the endpoint must be a loopback address with a port") };
    let failed = |e: crate::keyring::Error| {
        eprintln!("{}", e.action());
        e.exit_code()
    };
    match (action, args.len()) {
        ("set", 2) => {
            if std::io::stdin().is_terminal() {
                return usage("the key is read from standard input: pipe it in");
            }
            let mut key = Vec::new();
            let _ = std::io::stdin().lock().take(8193).read_to_end(&mut key);
            if key.last() == Some(&b'\n') {
                key.pop();
            }
            if key.is_empty() || key.len() > 8192 {
                crate::keyring::wipe_secret(&mut key);
                return usage("the key is 1 to 8192 bytes");
            }
            match keys::set(addr, key) {
                Ok(()) => {
                    println!("stored the key for {addr}");
                    0
                }
                Err(e) => failed(e),
            }
        }
        ("clear", 2) => match keys::clear(addr) {
            Ok(()) => {
                println!("removed the key for {addr}");
                0
            }
            Err(e) => failed(e),
        },
        _ => usage("unknown command"),
    }
}

/// The longest line of what the agent says: a paragraph is one line, and what is over the bound is nowhere to be seen (`M31-P07q`; it was `MAX_RECORD`).
const MAX_SAID: usize = lico_core::wire::MAX_INPUT_TEXT;

/// Registers the session kind `local` with the host, with the keys in the person's keyring (called once, from the root, like the terminal's and the browser's operations).
pub fn register() {
    lico_driver::register(Arc::new(Port::new(Arc::new(Keyring))));
    part_once();
}

/// The part of the record kept on another computer (`kept_there::KeptRecord`), given to the host once: by the executable, after the host's own parts, or by the first
/// test that makes a driver of a kind of its own. No module of the host names this adapter for it.
fn part_once() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| crate::hooks::register(Arc::new(kept_there::KeptRecord)));
}

/// The component `lico-local` on the driver port: the two downcasts of the host's handles, and the surface of the session.
struct Port {
    local: Local,
    kind: &'static str,
}

impl Port {
    fn new(keys: Arc<dyn Keys>) -> Port {
        Port { local: Local::new(keys), kind: "local" }
    }

    /// A driver of another kind name (a test registers its own, so that tests do not share one).
    #[cfg(test)]
    fn with_kind(keys: Arc<dyn Keys>, kind: &'static str) -> Port {
        part_once();
        Port { local: Local::new(keys), kind }
    }
}

impl Driver for Port {
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn accepts(&self, target: Option<&Target>) -> Result<(), &'static str> {
        self.local.accepts(target)
    }

    fn accepts_cwd(&self) -> bool {
        true
    }

    fn start(&self, shared: &Opaque, session: &Opaque) -> Result<Box<dyn Link>, &'static str> {
        let shared: Arc<Shared> = shared.clone().downcast().map_err(|_| "bad_request")?;
        let session: Arc<Mutex<Session>> = session.clone().downcast().map_err(|_| "bad_request")?;
        let (id, target, given, about, purged) = {
            let s = session.lock().unwrap();
            let title = s.settings.name.as_deref().or(s.auto_title.as_deref());
            let about = s.settings.target.as_ref().map(|t| kept_there::about(t, title, s.settings.cwd.as_deref()));
            (s.id.clone(), s.settings.target.clone(), s.codex_thread.clone(), about.unwrap_or_default(), s.purged)
        };
        if purged {
            return Err("busy");
        }
        let tmp_dir = crate::session_tmp::prepare(&shared, "local", &id);
        if let Some(ssh_host) = target.as_ref().and_then(|t| t.ssh_host.as_deref()) {
            let remote_addr = target.as_ref().map(|t| t.addr).ok_or("bad_request")?;
            let tun = tunnel::Tunnel::open(&shared, ssh_host, remote_addr, tmp_dir.as_deref())?;
            let tunnel_addr = Some(tun.local_addr());
            // the work is done on that computer, so the record of the conversation is kept in its home (M30-P01): the one the session was given by its name, or its own
            let name = given.clone().unwrap_or_else(|| id.clone());
            let kept_there::Opened { kept, fresh, notes, left_here } = kept_there::open(&shared, ssh_host, &name, given.is_some(), &about).map_err(|code| {
                let (line, word) = kept_there::refusal(ssh_host, code);
                line.iter().for_each(|line| note(&session, line));
                word
            })?;
            let show_earlier = {
                let mut s = session.lock().unwrap();
                if s.last_seq() < 0 {
                    // nothing was shown yet: no line of this conversation is written to a file of this computer, and what the record holds is shown when it
                    // holds something (M30-P02): the session was opened from its card, or the host ended before it could write down that the record is there
                    s.lines_in_memory();
                    s.unshown = true;
                }
                (s.unshown || s.looked.shown.is_some()).then(|| name.clone())
            };
            notes.iter().for_each(|line| note(&session, line));
            let record = Mutex::new(Some(RecordAt::Place(Box::new(kept))));
            let surface = HostSurface { shared: shared.clone(), session: session.clone(), id: id.clone(), tunnel_addr, record, show_earlier, forget_log: !left_here };
            let inner = self.local.start(Arc::new(surface)).inspect_err(|_| {
                if fresh {
                    kept_there::discard(&shared, ssh_host, &name);
                }
            })?;
            let mut told = session.lock().unwrap();
            told.unshown = false; // what the record held is on the screen, or it held nothing
            if told.codex_thread.is_none() {
                told.codex_thread = Some(name); // the record is there from now on: a later start that does not find it says so, and makes no empty one
                crate::flags::mark_dirty(); // and the registry keeps the name across a restart of the host
            }
            drop(told);
            return Ok(Box::new(TunneledLink { inner, tunnel: Mutex::new(Some(tun)) }));
        }
        let record = Mutex::new(Some(RecordAt::File(shared.cfg.registry_dir.join("local").join(format!("{id}.jsonl")))));
        self.local.start(Arc::new(HostSurface { shared, session, id, tunnel_addr: None, record, show_earlier: None, forget_log: false }))
    }
}

/// What the person and the model said, of the messages of a record, each with the time the record says of it: what a tab shows of an earlier conversation.
fn turns_of(messages: &[Message], times: &[Option<u64>]) -> Vec<(bool, String, Option<u64>)> {
    messages
        .iter()
        .zip(times.iter().copied().chain(std::iter::repeat(None)))
        .filter_map(|(m, at)| match m {
            Message::User(text) | Message::UserParts { text, .. } => Some((true, text.clone(), at)),
            Message::Assistant { text, .. } if !text.trim().is_empty() => Some((false, text.clone(), at)),
            _ => None,
        })
        .collect()
}

/// A line of the host for the window (`[...]`), cleaned.
fn note(session: &Mutex<Session>, text: &str) {
    let mut s = session.lock().unwrap();
    if !s.purged {
        crate::program::of_kind("codex").note(&mut s, text);
    }
}

struct TunneledLink {
    inner: Box<dyn Link>,
    tunnel: Mutex<Option<tunnel::Tunnel>>,
}

impl TunneledLink {
    fn drop_tunnel(&self) {
        if let Some(mut t) = self.tunnel.lock().unwrap().take() {
            t.close();
        }
    }
}

impl Link for TunneledLink {
    fn send_input(&mut self, request_id: &str, text: &str) -> Result<(), &'static str> {
        let tun_alive = self.tunnel.lock().unwrap().as_mut().map_or(false, |t| t.alive());
        if !tun_alive {
            return Err("ssh_unreachable");
        }
        self.inner.send_input(request_id, text)
    }

    fn takes_images(&self) -> bool {
        self.inner.takes_images()
    }

    fn send_input_with_images(&mut self, request_id: &str, text: &str, images: Vec<InputImage>) -> Result<(), &'static str> {
        let tun_alive = self.tunnel.lock().unwrap().as_mut().map_or(false, |t| t.alive());
        if !tun_alive {
            return Err("ssh_unreachable");
        }
        self.inner.send_input_with_images(request_id, text, images)
    }

    fn interrupt(&mut self) -> Result<(), &'static str> {
        self.inner.interrupt()
    }

    fn stop(&mut self) {
        self.inner.stop();
        self.drop_tunnel();
    }

    fn purge(&mut self) {
        self.inner.purge();
        self.drop_tunnel();
    }

    fn alive(&self) -> bool {
        self.inner.alive() && self.tunnel.lock().unwrap().as_mut().map_or(false, |t| t.alive())
    }

    fn choose(&mut self, token: &str, what: &str, value: &str) -> Result<(), &'static str> {
        self.inner.choose(token, what, value)
    }
}

/// One session of the host, as the component reaches it.
struct HostSurface {
    shared: Arc<Shared>,
    session: Arc<Mutex<Session>>,
    id: String,
    tunnel_addr: Option<SocketAddr>,
    /// Where the record is kept, until the component takes it: a file of this computer, or the place in the home of the computer the work is done on.
    record: Mutex<Option<RecordAt>>,
    /// The name of the record whose sayings this start shows: a session whose conversation is kept on another computer and is not on the screen (it was opened from
    /// its card, or the host was started again since it was shown).
    show_earlier: Option<String>,
    /// The record is kept on another computer, and a log an earlier Lico kept of the conversation on this computer goes once the record was read with it.
    forget_log: bool,
}

impl Surface for HostSurface {
    fn begin(&self) -> Result<Begin, &'static str> {
        let (target, cwd) = {
            let mut s = self.session.lock().unwrap();
            let target = s.settings.target.clone().ok_or("bad_request")?;
            s.model = Some(target.model.clone()); // what the status and the window header name
            (target, s.settings.cwd.clone())
        };
        let record = self.record.lock().unwrap().take().ok_or("busy")?;
        Ok(Begin { target, connect_addr: self.tunnel_addr, record, cwd })
    }

    /// What the record on another computer held is shown in a tab that does not show it yet: everything the person and the model said, each with the time the record
    /// says of it (a line of an earlier Lico says none and takes its neighbour's, `chats::show_whole`). No other place keeps the conversation, so nothing is left out.
    /// In a tab that shows it already (a log an earlier Lico kept on this computer), that log goes from the files of this computer: the record there holds the
    /// conversation, and the lines stay on the screen from memory.
    fn earlier(&self, messages: &[Message], times: &[Option<u64>]) {
        let mut s = self.session.lock().unwrap();
        if s.purged {
            return;
        }
        let looked = s.looked.shown.take();
        if let Some(name) = self.show_earlier.as_ref().filter(|_| s.unshown) {
            crate::chats::show_whole(&mut s, name, &turns_of(messages, times));
            s.unshown = false;
            return;
        }
        // a look showed the first of it without holding the record (`kept_there::looked_at`): what was said since, from another computer, is shown now
        if let (Some(name), Some(shown)) = (self.show_earlier.as_ref(), looked.filter(|shown| *shown < messages.len())) {
            let rest = turns_of(&messages[shown..], times.get(shown..).unwrap_or_default());
            if !rest.is_empty() {
                crate::chats::show_whole(&mut s, name, &rest);
            }
        }
        if self.forget_log && !s.keeps_lines_in_memory() {
            s.lines_in_memory();
        }
    }

    fn turn_start(&self, request_id: &str) {
        let mut s = self.session.lock().unwrap();
        if !s.purged {
            s.set_busy(true);
            s.advance_input(request_id, crate::session::InputState::Observed);
        }
    }

    fn note(&self, text: &str) {
        note(&self.session, text);
    }

    /// A line of what the model said, as every adapter records agent text.
    fn agent_line(&self, line: &str) {
        let mut s = self.session.lock().unwrap();
        if s.purged {
            return;
        }
        s.peer_turn.push_line(line);
        s.append(lico_text::leads::agent_record(line, MAX_SAID).into_bytes());
    }

    fn tools(&self, vision: bool) -> Vec<ToolDef> {
        hosttools::tool_defs(&self.shared, &self.id, vision)
    }

    fn call(&self, name: &str, arguments: &Map<String, Value>, vision: bool) -> Result<Answer, String> {
        hosttools::call(&self.shared, &self.id, name, arguments, vision)
    }

    /// No record of a program says what a model of the person's own used, so it is added to the sums of the day (M33-P21).
    fn used(&self, fresh: u64, again: u64, out: u64) {
        if let Some(state) = self.shared.cfg.registry_dir.parent() {
            lico_usage::turn_used(state, "local", lico_usage::Used { fresh, again, out, cache_write: 0 });
        }
    }

    /// What the window shows when a turn ends, the same steps as the provider adapters take: the end lines, the peer reply, the idle state, the deferred replies, the notice.
    fn finish(&self, ok: bool, lines: &[String]) {
        let (peer_done, name, cwd) = {
            let mut s = self.session.lock().unwrap();
            if s.purged {
                return;
            }
            for line in lines {
                crate::program::of_kind("codex").note(&mut s, line);
            }
            let peer_done = if ok {
                s.model_answered();
                let label = crate::transfer::session_label(&s);
                let id = s.id.clone();
                s.peer_turn.finish(&id, label)
            } else {
                let id = s.id.clone();
                s.peer_turn.drop_active(&id)
            };
            s.mark_finished();
            s.set_busy(false);
            if s.state == State::Running {
                crate::calls::flush_deferred(&mut s);
            }
            (peer_done, s.settings.name.clone(), s.settings.cwd.clone())
        };
        crate::calls::deliver_peer_reply(&self.shared, peer_done);
        crate::notify::on_turn_finished(&self.shared, &self.id, name.as_deref(), cwd.as_deref());
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/local/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/local/system_tests.rs"]
mod system_tests;
