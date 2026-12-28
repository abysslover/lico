//! One terminal (M23-P02): a shell on a pty, the emulator (`lico-vt`) that reads what the shell writes, and a change number that a watch waits on. Two threads serve it: a reader
//! (polls the master, feeds the emulator, writes the emulator's answers back to the shell) and a waiter (the shell's end). Nothing here polls on a timer for a client: a watch
//! sleeps on the condition variable until the number moves.

use super::agent;
use super::encode;
use super::typed;
use super::pty::{self, Master, ReadResult, WriteError};
use lico_procs as procs;
use lico_util::base64::{base64_decode, base64_encode};
use lico_vt::Term;
use serde_json::{json, Value};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Lines of scrollback each terminal keeps (the component bounds it at about 10 MB in cells).
pub const SCROLLBACK: usize = 2000;
/// How long an input waits for the pty to take it.
pub const WRITE_PATIENCE: Duration = Duration::from_secs(2);
/// How long an agent's program has to show a text in its box before the text is `not_taken` and gets no Enter.
pub const SHOWN_WITHIN: Duration = Duration::from_secs(3);
/// After a close's hang-up, how long the shell's group has before it is killed.
pub const KILL_AFTER: Duration = Duration::from_secs(1);
/// After the shell ended, how long the reader waits for more output before it stops (a background program may still hold the pty).
const LINGER: Duration = Duration::from_millis(400);
const SIGHUP: i32 = 1;
const SIGKILL: i32 = 9;
const SIGCONT: i32 = 18;

pub struct State {
    pub term: Term,
    /// Moves whenever something a watch shows moved; starts at 1 so that a watch with `seq` 0 is answered at once.
    pub change: u64,
    pub running: bool,
    pub exit: Option<i32>,
}

pub struct Tab {
    pub id: String,
    pub cwd: String,
    pub shell: String,
    pub ssh_host: Option<String>,
    pub pid: u32,
    /// Seconds since the epoch.
    pub started: u64,
    start: String,
    master: Master,
    state: Mutex<State>,
    changed: Condvar,
    closed: AtomicBool,
    /// Nobody reads its pty (any more): the reader has ended, or it rests because another build of the host goes on with the terminal.
    unread: AtomicBool,
}

/// Starts `command` on a new pty of `cols` x `rows`. `cwd`, `shell`, and optional `ssh_host` are what the row shows (the command already has them).
pub fn start(id: String, command: Command, cwd: String, shell: String, ssh_host: Option<String>, cols: u16, rows: u16) -> Result<Arc<Tab>, &'static str> {
    let (master, slave) = pty::open_pair(cols, rows).map_err(|_| "pty_failed")?;
    #[cfg(windows)]
    let pid = { let () = slave; master.start(&command).map_err(|e| { eprintln!("terminal: {e}"); "spawn_failed" })?.id() };
    #[cfg(not(windows))]
    let pid = pty::spawn(command, slave).map_err(|_| "spawn_failed")?.id();
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let state = State { term: Term::with_scrollback(cols, rows, SCROLLBACK), change: 1, running: true, exit: None };
    serve(Tab { id, cwd, shell, ssh_host, pid, started, start: procs::start_time(pid).unwrap_or_default(), master, state: Mutex::new(state), changed: Condvar::new(), closed: AtomicBool::new(false), unread: AtomicBool::new(false) })
}

/// The two threads of a terminal: its reader, and the one that waits for the end of its shell (none for a shell that has ended).
fn serve(tab: Tab) -> Result<Arc<Tab>, &'static str> {
    let tab = Arc::new(tab);
    let reader = tab.clone();
    std::thread::Builder::new().name(format!("term-read-{}", tab.id)).spawn(move || {
        reader.read_loop();
        reader.unread.store(true, Ordering::SeqCst);
    }).map_err(|_| "spawn_failed")?;
    if tab.lock().running {
        let waiter = tab.clone();
        let wait = move || waiter.ended(procs::reap(waiter.pid).unwrap_or(-1)); // its code, or 128 plus the signal that ended it
        std::thread::Builder::new().name(format!("term-wait-{}", tab.id)).spawn(wait).map_err(|_| "spawn_failed")?;
    }
    Ok(tab)
}

/// The terminal that `Tab::hand_over` said, in the next build of the host (M31-P12): its shell and its pty are the same. A screen that this build cannot read begins empty; the shell goes on.
pub fn take_over(said: &Value) -> Option<Arc<Tab>> {
    let text = |key: &str| said[key].as_str().map(str::to_string);
    let master = Master::adopt(i32::try_from(said["fd"].as_i64()?).ok()?)?;
    let (cols, rows) = (u16::try_from(said["cols"].as_u64()?).ok()?, u16::try_from(said["rows"].as_u64()?).ok()?);
    let term = said["screen"].as_str().and_then(base64_decode).and_then(|bytes| Term::kept(&bytes)).unwrap_or_else(|| Term::with_scrollback(cols, rows, SCROLLBACK));
    let pid = u32::try_from(said["pid"].as_u64()?).ok().filter(|pid| *pid > 1)?;
    if said["running"] == true {
        lico_procs::note_provider(pid); // it ends with the host, as one that this build had started
    }
    let state = State { term, change: said["change"].as_u64()? + 1, running: said["running"].as_bool()?, exit: said["exit"].as_i64().map(|code| code as i32) };
    serve(Tab {
        id: text("id")?,
        cwd: text("cwd")?,
        shell: text("shell")?,
        ssh_host: text("ssh_host"),
        pid,
        started: said["started"].as_u64()?,
        start: text("start")?,
        master,
        state: Mutex::new(state),
        changed: Condvar::new(),
        closed: AtomicBool::new(false),
        unread: AtomicBool::new(false),
    })
    .ok()
}

impl Tab {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// All of the terminal for the next build of the host, once its reader rests (the gate `PIPES` is shut) or has ended; none when it does not by then.
    pub fn hand_over(&self, until: Instant) -> Option<Value> {
        while !self.unread.load(Ordering::SeqCst) {
            if Instant::now() >= until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let st = self.lock();
        let (cols, rows) = st.term.size();
        Some(json!({
            "id": self.id, "cwd": self.cwd, "shell": self.shell, "ssh_host": self.ssh_host, "pid": self.pid, "started": self.started, "start": self.start, "fd": self.master.number(),
            "change": st.change, "running": st.running, "exit": st.exit, "cols": cols, "rows": rows, "screen": base64_encode(&st.term.keep()),
        }))
    }

    fn ended(&self, code: i32) {
        #[cfg(windows)]
        self.master.close();
        let mut st = self.lock();
        st.running = false;
        st.exit = Some(code);
        st.change += 1;
        self.changed.notify_all();
    }

    fn feed(&self, bytes: &[u8]) {
        let reply = {
            let mut st = self.lock();
            st.term.feed(bytes);
            st.change += 1;
            self.changed.notify_all();
            st.term.take_reply()
        };
        // the emulator's answers (the cursor position, the device attributes) go back to the program as if typed; a program that does not read them cannot stop the reader
        if !reply.is_empty() {
            let _ = self.master.write(&reply, Duration::from_millis(200));
        }
    }

    fn read_loop(&self) {
        let mut buf = vec![0u8; 16 * 1024];
        let mut quiet_since: Option<Instant> = None;
        loop {
            if self.is_closed() {
                return;
            }
            if procs::PIPES.is_shut() {
                self.unread.store(true, Ordering::SeqCst);
                procs::rest();
            }
            if !self.master.wait_readable(200) {
                if !self.lock().running && quiet_since.get_or_insert_with(Instant::now).elapsed() >= LINGER {
                    return;
                }
                continue;
            }
            match self.master.read(&mut buf) {
                ReadResult::Data(n) => {
                    quiet_since = None;
                    self.feed(&buf[..n]);
                }
                ReadResult::Wait => {}
                ReadResult::End => return,
            }
        }
    }

    /// Sends `bytes` to the program. `terminal_ended` when the shell has ended, `busy` when the pty took nothing for `WRITE_PATIENCE`.
    pub fn input(&self, bytes: &[u8]) -> Result<usize, &'static str> {
        if self.is_closed() || !self.lock().running {
            return Err("terminal_ended");
        }
        match self.master.write(bytes, WRITE_PATIENCE) {
            Ok(()) => Ok(bytes.len()),
            Err(WriteError::Timeout) => Err("busy"),
            Err(WriteError::Closed) => Err("terminal_ended"),
        }
    }

    /// Sends the words of a program to the terminal. An agent in the foreground gets them as a paste, and the Enter at their end once they stand in its box (`typed`); `not_taken` when they do not
    /// come to stand there, and then no Enter is given. Everything else gets the bytes as they are.
    pub fn typed(&self, text: &str) -> Result<usize, &'static str> {
        let modes = self.lock().term.modes();
        let Some(typed) = self.agent().and_then(|_| typed::for_agent(text, &modes)) else { return self.input(text.as_bytes()) };
        let mut st = self.lock();
        let mut seen = st.change;
        drop(st);
        self.input(&typed.paste)?;
        if !typed.enter {
            return Ok(text.len());
        }
        let until = Instant::now() + SHOWN_WITHIN;
        st = self.lock();
        while st.change == seen || !typed.stands(&words(&st.term)) {
            seen = st.change;
            let left = until.saturating_duration_since(Instant::now());
            if self.is_closed() || !st.running {
                return Err("terminal_ended");
            }
            if left.is_zero() {
                return Err("not_taken");
            }
            st = self.changed.wait_timeout_while(st, left, |s| s.change == seen).unwrap_or_else(|e| e.into_inner()).0;
        }
        drop(st);
        self.input(b"\r").map(|_| text.len())
    }

    /// Sets the size of the pty (the program gets its window-size signal) and of the emulator; nothing happens, and no change is announced, when the size is the one it has.
    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), &'static str> {
        if self.lock().term.size() == (cols, rows) {
            return Ok(());
        }
        self.master.set_size(cols, rows).map_err(|_| "pty_failed")?;
        let mut st = self.lock();
        st.term.resize(cols, rows);
        st.change += 1;
        self.changed.notify_all();
        Ok(())
    }

    /// Hangs up the shell's group (and wakes it if it was stopped); after `KILL_AFTER` a group that is still there is killed. Wakes every watch. Done once.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        procs::signal_group(self.pid, &self.start, SIGHUP);
        procs::signal_group(self.pid, &self.start, SIGCONT);
        drop(self.lock()); // a watch that checked `closed` just before is waiting now, and the notice below reaches it
        self.changed.notify_all();
        #[cfg(windows)]
        self.master.close();
        let (pid, start) = (self.pid, self.start.clone()); // not the tab itself: its pty is freed as soon as its two threads end
        std::thread::spawn(move || {
            std::thread::sleep(KILL_AFTER);
            procs::signal_group(pid, &start, SIGKILL);
        });
    }

    /// The agent (`claude`, `codex` or `agy`) in the foreground of the pty now, or none (M23-P04a). Worked out when an answer is made, from the pty's foreground group and that
    /// group's command line; nothing is kept. Once the shell has ended the pty has no foreground group (the system takes it away with the session's leader, whatever program still
    /// holds the pty), so an ended terminal says none; the test `a_shell_that_ended_has_no_agent` holds the system to that.
    fn agent(&self) -> Option<&'static str> {
        if self.is_closed() {
            return None;
        }
        self.master.foreground_group().and_then(agent::of_group)
    }

    /// The row of the list.
    pub fn row(&self) -> Value {
        let st = self.lock();
        let (cols, rows) = st.term.size();
        let mut row = json!({
            "tab": self.id, "cwd": self.cwd, "shell": self.shell, "pid": self.pid, "title": st.term.title(), "cols": cols, "rows": rows, "running": st.running, "exit": st.exit,
            "started": self.started, "agent": self.agent(),
        });
        if let Some(host) = &self.ssh_host {
            row["ssh_host"] = json!(host);
        }
        row
    }

    /// Waits (with no timeout) until the change number is above `seq`, then tells the screen `scroll` rows above the bottom. A closed tab is `unknown_tab`.
    pub fn watch(&self, seq: u64, scroll: usize) -> Result<Value, &'static str> {
        let mut st = self.lock();
        loop {
            if self.is_closed() {
                return Err("unknown_tab");
            }
            if st.change > seq {
                return Ok(self.snapshot(&st, scroll));
            }
            st = self.changed.wait(st).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn snapshot(&self, st: &State, scroll: usize) -> Value {
        let view = st.term.view(scroll);
        let (cols, rows) = st.term.size();
        let lines: Vec<Value> = view.lines.iter().map(|l| encode::runs(l)).collect();
        json!({
            "tab": self.id, "seq": st.change, "cols": cols, "rows": rows, "title": st.term.title(),
            "cursor": view.cursor.map(|(r, c)| json!([r, c])),
            "modes": encode::modes(st.term.modes()),
            "scroll": view.scroll, "top": view.top, "total": view.total,
            "lines": lines, "wrapped": view.wrapped, "bells": st.term.bells(),
            "running": st.running, "exit": st.exit, "agent": self.agent(),
        })
    }

    /// The text from `a` to `b` (absolute line, column), either order, as the emulator reads it now.
    pub fn text(&self, a: (usize, u16), b: (usize, u16)) -> String {
        self.lock().term.text_between(a, b)
    }
}

/// What the screen shows now, as text.
fn words(term: &Term) -> String {
    let top = term.view(0).top;
    term.text_between((top, 0), (usize::MAX, u16::MAX))
}
