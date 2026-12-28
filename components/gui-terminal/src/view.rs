//! The terminal tab in the window (`M23-P03`). A tab is one of the host's terminals (`terminal.*`, `terminal/` of the host): the window shows the newest screen the host told it, sends
//! the person's keys, text, paste and wheel, and follows its own size. The host keeps the shell and the emulator; the window keeps what it needs to paint (the last screen, the size
//! it told the host, the selection) and one blocking `terminal.watch` for the shown tab.
//!
//! Nothing polls: the next watch is sent after the paint of the screen the last one brought. A watch carries a **generation**: the host has no way to cancel one, so a scroll (which
//! asks at another offset) starts a new generation and the answer of the old one, when it comes, is dropped. While the view is scrolled back no live watch is sent (the view is a still
//! picture; typing or Shift+End returns to the live screen).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use lico_os::unix::net::UnixStream;

use lico_gui_primitives::controls::Controls;
use serde_json::{json, Value};

use super::keys::{self, Held, Lico, Logical, Routed};
use super::paint::text_request;
use super::screen::{self, Screen, Sel};

/// What the host answered, for one request the window made about a terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermJob {
    Open,
    OpenAndRun { command: String },
    List,
    Watch { tab: String, gen: u64 },
    Resize { tab: String, size: (u16, u16) },
    Input,
    /// Nothing to do with the answer (a close).
    Done,
    /// The text of a selection, for the clipboard.
    Text,
}

pub struct TTab {
    pub id: String,
    pub cwd: String,
    pub ssh_host: Option<String>,
    /// The title the list said (the screen's own is newer once there is one).
    pub title: String,
    pub screen: Screen,
    /// The change number of the screen, and the one the next watch asks with (0: answered at once).
    pub seq: u64,
    pub ask: u64,
    pub gen: u64,
    pub watching: bool,
    pub rearm: bool,
    /// How many rows the view is above the bottom.
    pub scroll: usize,
    /// The size the host has (the open's answer, a resize's, the screen's).
    pub size: (u16, u16),
    pub resizing: bool,
    pub painted: u64,
}

impl TTab {
    fn new(id: String, cwd: String, ssh_host: Option<String>, title: String, size: (u16, u16)) -> TTab {
        TTab { id, cwd, ssh_host, title, screen: Screen::default(), seq: 0, ask: 0, gen: 0, watching: false, rearm: false, scroll: 0, size, resizing: false, painted: 0 }
    }
}

/// What the tab row drew for one terminal tab: its id, the tab's box, its close box and the picture's box (none for a tab that was not drawn).
pub type TabGeom = (String, [f32; 4], [f32; 4], Option<[f32; 4]>);

#[derive(Default)]
pub struct TermState {
    pub tabs: Vec<TTab>,
    pub active: Option<String>,
    /// The host's list was asked for (once, when the window first has a host to ask).
    pub listed: bool,
    /// Where the grid is painted in the last frame of the window: x, y, width, height; and the cell (width as the font's advance, height of a line) and the grid it holds.
    pub rect: [i32; 4],
    pub cell: (f32, f32),
    pub grid: (u16, u16),
    /// The person's input waits here, in order, with the tab it is for: one request is in flight, and what is queued behind it for one tab is joined.
    pub queue: VecDeque<(String, Vec<u8>)>,
    pub input_inflight: bool,
    pub sel: Option<Sel>,
    pub dragging: bool,
    /// The shaped text of the grid: its own cache, so that a full screen does not push the window's labels out.
    pub labels: Controls,
    pub first_pixel: u32,
    /// Where the tab row drew each terminal tab in the last frame: the id, the tab's box and its close box (the dump says them; a test clicks there).
    pub tab_geom: Vec<TabGeom>,
}

/// Window-crate-free wheel scroll delta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollDelta {
    LineDelta(f32),
    PixelDelta(f64),
}

/// Host context needed to choose the starting SSH host and directory for a new terminal.
#[derive(Clone, Copy, Default, Debug)]
pub struct StartContext<'a> {
    pub sidebar_ssh: Option<&'a str>,
    pub sidebar_unreachable: bool,
    pub sidebar_cwd: &'a str,
    pub session_ssh: Option<&'a str>,
    pub session_provider: Option<&'a str>,
    pub session_cwd: Option<&'a str>,
    pub saved_cwd: &'a str,
}

/// Port trait decoupling `lico-gui-terminal` from the host window (`App` / `UiState`).
pub trait TermHost {
    fn term(&self) -> &TermState;
    fn term_mut(&mut self) -> &mut TermState;
    fn socket(&self) -> &str;
    fn spawn_call(&mut self, request: Value, timeout_s: u64, job: TermJob);
    fn spawn_watch(&mut self, request: Value, tab: String, gen: u64);
    fn copy_text(&mut self, text: String) -> bool;
    fn start_paste(&mut self, selection: &'static [u8]);
    fn set_flash(&mut self, msg: Option<String>);
    fn set_dirty(&mut self);
    fn obscured(&self) -> bool;
    fn overlay_open(&self) -> bool;
    fn preedit(&self) -> &str;
    fn on_activate(&mut self);
    fn on_drop(&mut self, clear_view: bool);
    fn with_pane_cue(&self, header: String, tab_id: &str) -> String;
}

/// The most bytes of input joined into one request while one is in flight, and the most one paste request carries (the host takes 64 KiB).
const JOIN: usize = 4096;
const CHUNK: usize = 32 * 1024;

/// Reads one reply line with no time limit (a watch waits for a change).
pub fn call_watch(socket: &str, request: Value) -> Value {
    let gone = || json!({"ok": 0, "error": "host_unreachable"});
    let Ok(mut conn) = UnixStream::connect(socket) else { return gone() };
    if conn.write_all(format!("{request}\n").as_bytes()).is_err() {
        return gone();
    }
    let mut reader = BufReader::new(conn);
    let mut line = String::new();
    if !matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
        return gone();
    }
    serde_json::from_str::<Value>(&line).unwrap_or_else(|_| gone())
}

fn base64_encode(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// What the window says for an error of `terminal.open`.
fn refusal(error: &str) -> String {
    match error {
        "tab_limit" => "eight terminals are open: close one first".into(),
        "shell_missing" => "no shell was found to start".into(),
        "spawn_failed" | "pty_failed" => "the shell could not be started".into(),
        other => format!("the terminal was not opened: {}", lico_gui_primitives::words::clause(other)),
    }
}

/// A folder that is there and answers: the window does not wait for one of the network that does not (`M31-P07w`).
fn answering_dir(dir: &str) -> bool {
    lico_reach::is_dir(std::path::Path::new(dir), lico_reach::GLANCE) == Some(true)
}

/// Resolves the local folder a terminal starts in from sidebar, active local session, or saved folder.
pub fn start_dir(ctx: &StartContext<'_>) -> Option<String> {
    let session = ctx.session_cwd.filter(|_| ctx.session_ssh.unwrap_or("").is_empty());
    let shown = Some(ctx.sidebar_cwd).filter(|_| ctx.sidebar_ssh.is_none() && !ctx.sidebar_unreachable);
    [shown, session, Some(ctx.saved_cwd)].into_iter().flatten().find(|d| !d.is_empty() && answering_dir(d)).map(str::to_string)
}

/// Resolves `(ssh_host, cwd)` for `Open terminal`: remote sidebar folder, local sidebar folder, selected SSH session's folder, or `start_dir`.
pub fn start_target(ctx: &StartContext<'_>) -> (Option<String>, Option<String>) {
    if let Some(host) = ctx.sidebar_ssh.filter(|_| !ctx.sidebar_unreachable) {
        return (Some(host.to_string()), (!ctx.sidebar_cwd.is_empty()).then(|| ctx.sidebar_cwd.to_string()));
    }
    if ctx.sidebar_ssh.is_none() && !ctx.sidebar_unreachable && !ctx.sidebar_cwd.is_empty() && answering_dir(ctx.sidebar_cwd) {
        return (None, Some(ctx.sidebar_cwd.to_string()));
    }
    if let (Some(host), Some(provider)) = (ctx.session_ssh.filter(|h| !h.is_empty()), ctx.session_provider) {
        if provider != "local" {
            return (Some(host.to_string()), ctx.session_cwd.filter(|c| !c.is_empty()).map(str::to_string));
        }
    }
    (None, start_dir(ctx))
}

/// The terminal view is the one shown: a terminal tab, and no session, call room or panel in front of it.
pub fn active(host: &impl TermHost) -> bool {
    !host.obscured() && host.term().active.is_some()
}

fn tab_mut<'a>(host: &'a mut impl TermHost, id: &str) -> Option<&'a mut TTab> {
    host.term_mut().tabs.iter_mut().find(|t| t.id == id)
}

pub fn shown_tab(host: &impl TermHost) -> Option<&TTab> {
    if !active(host) {
        return None;
    }
    let term = host.term();
    let id = term.active.as_deref()?;
    term.tabs.iter().find(|t| t.id == id)
}

fn call(host: &mut impl TermHost, request: Value, seconds: u64, job: TermJob) {
    host.spawn_call(request, seconds, job);
}

pub fn list(host: &mut impl TermHost) {
    if !host.socket().is_empty() {
        call(host, json!({"op": "terminal.list"}), 6, TermJob::List);
    }
}

/// A new terminal, on the person's own action only (the menu, the wizard): in `cwd`, or the person's home; the size of the grid as it was last painted.
pub fn open(host: &mut impl TermHost, cwd: Option<String>) {
    open_as(host, cwd, TermJob::Open);
}

/// The same, with the job that tells what the window does with the host's answer (`M23-P04b`: the open that types a line into the new shell).
pub fn open_as(host: &mut impl TermHost, cwd: Option<String>, job: TermJob) {
    let mut request = json!({"op": "terminal.open"});
    let (cols, rows) = host.term().grid;
    if cols > 0 && rows > 0 {
        (request["cols"], request["rows"]) = (json!(cols), json!(rows));
    }
    if let Some(dir) = cwd.filter(|d| lico_os::rooted(d)) {
        request["cwd"] = json!(dir);
    }
    call(host, request, 15, job);
}

/// Opens a terminal in `cwd` and sends `command` followed by CR once the host creates the tab (`M29-P04`).
pub fn open_and_run(host: &mut impl TermHost, cwd: Option<String>, command: String) {
    open_as(host, cwd, TermJob::OpenAndRun { command });
}

/// Opens an interactive SSH terminal tab targeting `ssh_host` (starting at `cwd` when given).
pub fn open_ssh(host: &mut impl TermHost, ssh_host: String, cwd: Option<String>) {
    let mut request = json!({"op": "terminal.open", "ssh_host": ssh_host});
    let (cols, rows) = host.term().grid;
    if cols > 0 && rows > 0 {
        (request["cols"], request["rows"]) = (json!(cols), json!(rows));
    }
    if let Some(dir) = cwd.filter(|d| *d == "~" || lico_os::rooted(d)) {
        request["cwd"] = json!(dir);
    }
    call(host, request, 15, TermJob::Open);
}

/// The menu's `New terminal tab` or toolbar `Open terminal`: follows `start_target` (SSH remote or local folder).
pub fn open_here(host: &mut impl TermHost, ctx: &StartContext<'_>) {
    match start_target(ctx) {
        (Some(ssh_host), cwd) => open_ssh(host, ssh_host, cwd),
        (None, cwd) => open(host, cwd),
    }
}

/// Shows a terminal: whatever was shown gives way (a panel, a session, a browser tab with its address draft parked), and the shown tab asks for its screen again.
pub fn activate(host: &mut impl TermHost, id: &str) {
    if tab_mut(host, id).is_none() {
        return;
    }
    host.on_activate();
    let t = host.term_mut();
    t.active = Some(id.to_string());
    (t.sel, t.dragging) = (None, false);
    t.queue.clear();
    if let Some(tab) = t.tabs.iter_mut().find(|x| x.id == id) {
        (tab.scroll, tab.ask, tab.watching, tab.rearm) = (0, 0, false, true);
        tab.gen += 1;
    }
    host.set_flash(None);
    host.set_dirty();
}

/// The tab is gone (closed by the person, or the host no longer has it): another terminal is shown if one is, else the first screen.
fn drop_tab(host: &mut impl TermHost, id: &str) {
    let shown = active(host) && host.term().active.as_deref() == Some(id);
    let mut next_tab = None;
    let mut clear_view = false;
    {
        let t = host.term_mut();
        t.tabs.retain(|tab| tab.id != id);
        if t.active.as_deref() == Some(id) {
            t.active = None;
            (t.sel, t.dragging) = (None, false);
            t.queue.retain(|(tab, _)| tab != id);
            if shown {
                match t.tabs.last().map(|tab| tab.id.clone()) {
                    Some(next) => next_tab = Some(next),
                    None => clear_view = true,
                }
            }
        }
    }
    if let Some(next) = next_tab {
        activate(host, &next);
    }
    host.on_drop(clear_view);
}

pub fn close_ui(host: &mut impl TermHost, id: &str) {
    if !host.socket().is_empty() {
        call(host, json!({"op": "terminal.close", "tab": id}), 8, TermJob::Done);
    }
    drop_tab(host, id);
}

/// The shell of a tab has ended (`M23-P03a`): the tab goes away by itself, the host is told to give the terminal's place back, and a person who did not end it with `exit` (a failure, a
/// signal) is told how it ended on the header's line.
fn ended(host: &mut impl TermHost, id: &str, exit: Option<i64>) {
    close_ui(host, id);
    match exit {
        Some(0) => {}
        Some(n) => host.set_flash(Some(format!("The terminal's shell ended (exit {n})."))),
        None => host.set_flash(Some("The terminal's shell ended.".into())),
    }
    host.set_dirty();
}

/// The host's answer to `terminal.open`: the tab is adopted and shown; its id, or none when the host refused (the person is told why).
fn opened(host: &mut impl TermHost, reply: &Value) -> Option<String> {
    if reply["ok"] != json!(1) {
        host.set_flash(Some(refusal(reply["error"].as_str().unwrap_or("refused"))));
        host.set_dirty();
        return None;
    }
    let id = reply["tab"].as_str().unwrap_or("").to_string();
    if id.is_empty() {
        return None;
    }
    let size = (reply["cols"].as_u64().unwrap_or(80) as u16, reply["rows"].as_u64().unwrap_or(24) as u16);
    if tab_mut(host, &id).is_none() {
        let ssh = reply["ssh_host"].as_str().map(str::to_string);
        host.term_mut().tabs.push(TTab::new(id.clone(), reply["cwd"].as_str().unwrap_or("").into(), ssh, String::new(), size));
    }
    activate(host, &id);
    Some(id)
}

/// The answers of the host to what this module asked.
pub fn on_async(host: &mut impl TermHost, job: TermJob, reply: Value) {
    let ok = reply["ok"] == json!(1);
    let error = reply["error"].as_str().unwrap_or("refused").to_string();
    match job {
        TermJob::Open => {
            opened(host, &reply);
        }
        TermJob::OpenAndRun { command } => {
            if opened(host, &reply).is_some() && !command.is_empty() {
                send(host, format!("{command}\r").into_bytes());
            }
        }
        TermJob::List => {
            host.term_mut().listed = true;
            let mut to_close = Vec::new();
            for row in reply["terminals"].as_array().filter(|_| ok).into_iter().flatten() {
                let id = row["tab"].as_str().unwrap_or("").to_string();
                if id.is_empty() || tab_mut(host, &id).is_some() {
                    continue;
                }
                if row["running"] == json!(false) {
                    to_close.push(id); // a shell that ended while no window was looking: its table place is given back, and it gets no tab
                    continue;
                }
                let size = (row["cols"].as_u64().unwrap_or(80) as u16, row["rows"].as_u64().unwrap_or(24) as u16);
                let ssh = row["ssh_host"].as_str().map(str::to_string);
                let mut tab = TTab::new(id, row["cwd"].as_str().unwrap_or("").into(), ssh, row["title"].as_str().unwrap_or("").into(), size);
                tab.screen.agent = screen::agent_word(row.get("agent"));
                host.term_mut().tabs.push(tab);
            }
            for id in to_close {
                close_ui(host, &id);
            }
            host.set_dirty();
        }
        TermJob::Watch { tab, gen } => {
            let Some(t) = tab_mut(host, &tab) else { return };
            if gen != t.gen {
                return; // the answer of a watch that was replaced (a scroll, or the tab shown again)
            }
            t.watching = false;
            let mut ended_exit = None;
            let mut dropped = false;
            match (ok, Screen::parse(&reply)) {
                (true, Some(screen)) => {
                    t.size = (screen.cols, screen.rows);
                    (t.seq, t.ask, t.scroll) = (screen.seq, screen.seq, screen.scroll);
                    t.rearm = screen.scroll == 0;
                    ended_exit = (!screen.running).then_some(screen.exit);
                    t.screen = screen;
                }
                _ if error == "unknown_tab" => dropped = true,
                _ => {}
            }
            if dropped {
                drop_tab(host, &tab);
            } else if let Some(exit) = ended_exit {
                ended(host, &tab, exit);
            }
            host.set_dirty();
        }
        TermJob::Resize { tab, size } => {
            if let Some(t) = tab_mut(host, &tab) {
                t.resizing = false;
                if ok {
                    t.size = size;
                }
            }
            host.set_dirty(); // the paint after the next screen may find another size to send
        }
        TermJob::Input => {
            {
                let term = host.term_mut();
                term.input_inflight = false;
                if !ok && matches!(error.as_str(), "terminal_ended" | "unknown_tab") {
                    term.queue.clear();
                }
            }
            pump(host);
        }
        TermJob::Done => {}
        TermJob::Text => {
            let text = reply["text"].as_str().filter(|_| ok).unwrap_or("").to_string();
            if text.is_empty() {
                host.set_flash(Some("Nothing to copy.".into()));
            } else {
                let n = text.lines().count().max(1);
                let ok_copy = host.copy_text(text);
                host.set_flash(Some(if ok_copy { format!("Copied {n} {}.", if n == 1 { "line" } else { "lines" }) } else { "Copy refused: more than 64 KiB selected.".into() }));
            }
            host.set_dirty();
        }
    }
}

/// After a frame is painted: ask for the host's list once, tell the host the size the grid has, and ask for the next change of the shown tab.
pub fn after_paint(host: &mut impl TermHost) {
    if host.socket().is_empty() {
        return;
    }
    if !host.term().listed {
        host.term_mut().listed = true; // (a list that fails is not asked for again until the person acts: nothing here repeats on its own)
        list(host);
    }
    if !active(host) {
        return;
    }
    let mut resize = None;
    let mut watch = None;
    {
        let term = host.term_mut();
        let (grid, active_id) = (term.grid, term.active.clone());
        if let Some(t) = term.tabs.iter_mut().find(|t| Some(&t.id) == active_id.as_ref()) {
            if grid.0 > 0 && t.size != grid && !t.resizing {
                t.resizing = true;
                resize = Some((t.id.clone(), grid));
            }
            if t.rearm && !t.watching {
                (t.watching, t.rearm) = (true, false);
                watch = Some((t.id.clone(), t.ask, t.gen, t.scroll));
            }
        }
    }
    if let Some((tab, size)) = resize {
        call(host, json!({"op": "terminal.resize", "tab": tab, "cols": size.0, "rows": size.1}), 8, TermJob::Resize { tab: tab.clone(), size });
    }
    if let Some((tab, ask, gen, scroll)) = watch {
        let request = json!({"op": "terminal.watch", "tab": tab, "seq": ask, "scroll": scroll});
        host.spawn_watch(request, tab, gen);
    }
}

// ------------------------------------------------------------------ input

/// What the program switched on in the shown tab.
fn modes(host: &impl TermHost) -> lico_vt::Modes {
    shown_tab(host).map(|t| t.screen.modes).unwrap_or_default().modes()
}

/// Bytes for the shell of the shown tab: typing returns to the live screen and ends a selection; joined with what already waits for the same tab, in order.
pub fn send(host: &mut impl TermHost, bytes: Vec<u8>) {
    let Some(t) = shown_tab(host) else { return };
    let (id, scrolled) = (t.id.clone(), t.scroll > 0);
    if bytes.is_empty() {
        return;
    }
    let shows = scrolled || host.term().sel.is_some(); // a key alone changes nothing here: what it does is drawn when the program answers
    if scrolled {
        scroll_to(host, 0);
    }
    {
        let term = host.term_mut();
        (term.sel, term.dragging) = (None, false);
        let joined = match term.queue.back_mut() {
            Some((tab, last)) if *tab == id && last.len() + bytes.len() <= JOIN => {
                last.extend_from_slice(&bytes);
                true
            }
            _ => false,
        };
        if !joined && term.queue.len() < 256 {
            term.queue.push_back((id, bytes));
        }
    }
    pump(host);
    if shows {
        host.set_dirty();
    }
}

fn pump(host: &mut impl TermHost) {
    if host.term().input_inflight || host.socket().is_empty() {
        return;
    }
    let Some((tab, bytes)) = host.term_mut().queue.pop_front() else { return };
    host.term_mut().input_inflight = true;
    let request = json!({"op": "terminal.input", "tab": tab, "data": base64_encode(&bytes)}); // the person's keys as they are: `text` is for the words of a program
    call(host, request, 8, TermJob::Input);
}

/// Moves the view `by` rows (positive: back in the history); the host answers at once at the new offset, and the live watch is not sent while the view is back.
pub fn scroll_by(host: &mut impl TermHost, by: isize) {
    let Some(t) = shown_tab(host) else { return };
    let most = t.screen.total.saturating_sub(usize::from(t.screen.rows));
    let to = (t.scroll as isize + by).clamp(0, most as isize) as usize;
    scroll_to(host, to);
}

fn scroll_to(host: &mut impl TermHost, to: usize) {
    let Some(id) = host.term().active.clone() else { return };
    if let Some(t) = tab_mut(host, &id).filter(|t| t.scroll != to) {
        (t.scroll, t.ask, t.watching, t.rearm) = (to, 0, false, true);
        t.gen += 1;
        host.set_dirty();
    }
}

/// `terminal_hotkey` with what it takes from the event: whether the key is the terminal's, and the effect.
pub fn handle_key(host: &mut impl TermHost, logical: Logical<'_>, text: Option<&str>, held: Held, repeat: bool) -> bool {
    let Some(tab) = shown_tab(host).map(|t| t.id.clone()) else { return false };
    if host.overlay_open() {
        return false; // a dropdown, a popup or an approval has the keys first
    }
    match keys::route(logical, text, held, &modes(host)) {
        Routed::Pass => false,
        Routed::Lico(action) => {
            if !repeat || matches!(action, Lico::HistoryUp | Lico::HistoryDown) {
                lico(host, action, &tab);
            }
            true
        }
        Routed::Send(bytes) => {
            if !host.preedit().is_empty() {
                return true;
            }
            send(host, bytes);
            true
        }
    }
}

pub fn lico(host: &mut impl TermHost, action: Lico, tab: &str) {
    let page = shown_tab(host).map_or(1, |t| usize::from(t.screen.rows).saturating_sub(1).max(1)) as isize;
    match action {
        Lico::Copy => copy(host),
        Lico::Paste => host.start_paste(b"CLIPBOARD"),
        Lico::PastePrimary => host.start_paste(b"PRIMARY"),
        Lico::Close => close_ui(host, tab),
        Lico::HistoryUp => scroll_by(host, page),
        Lico::HistoryDown => scroll_by(host, -page),
        Lico::HistoryEnd => scroll_to(host, 0),
    }
}

/// Ctrl+Shift+C: the selected text, asked of the host by absolute lines, goes to the clipboard when it comes.
fn copy(host: &mut impl TermHost) {
    let sel = host.term().sel.filter(|s| !s.is_point());
    let (Some(sel), Some(id)) = (sel, shown_tab(host).map(|t| t.id.clone())) else {
        host.set_flash(Some("Nothing selected: drag over the text first.".into()));
        host.set_dirty();
        return;
    };
    call(host, text_request(&id, sel), 8, TermJob::Text);
}

/// Text that the input method committed (Korean and the like): the shell's when a terminal is shown.
pub fn commit(host: &mut impl TermHost, text: &str, sandbox_open: bool) -> bool {
    if !active(host) || sandbox_open {
        return false;
    }
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    send(host, clean.into_bytes());
    true
}

/// The text of the person's own paste key, as the program asked for it (bracketed or not), in pieces the host takes.
pub fn paste(host: &mut impl TermHost, result: &Result<String, &'static str>) -> bool {
    if !active(host) {
        return false;
    }
    match result {
        Ok(text) => {
            let bytes = lico_vt::encode_paste(text, &modes(host));
            for piece in bytes.chunks(CHUNK) {
                send(host, piece.to_vec());
            }
        }
        Err(_) => host.set_flash(Some("Nothing to paste.".into())),
    }
    host.set_dirty();
    true
}

/// The cell of the shown screen under the pointer.
fn point(host: &impl TermHost, mouse: (f64, f64)) -> Option<(u16, u16)> {
    let t = shown_tab(host)?;
    let term = host.term();
    let [x0, y0, ..] = term.rect;
    let size = (t.screen.cols.min(term.grid.0), t.screen.rows.min(term.grid.1));
    screen::cell_at((mouse.0 as f32, mouse.1 as f32), (x0 as f32, y0 as f32), term.cell, size)
}

/// The wheel over the grid: a program that asked for the mouse gets the wheel itself, one report a step (three for Codex, which moves one line a report; measured with 0.180.0); on the alternate screen of another (a pager,
/// an editor) it is the arrow keys, as the usual terminals do; else, and while the person looks back, it moves in the history.
pub fn wheel(host: &mut impl TermHost, mouse: (f64, f64), delta: ScrollDelta) -> bool {
    let Some((col, row)) = point(host, mouse) else { return false };
    let lines = match delta {
        ScrollDelta::LineDelta(y) => (y * 3.0) as isize,
        ScrollDelta::PixelDelta(y) => (y / f64::from(host.term().cell.1.max(1.0))) as isize,
    };
    let (alt, back) = shown_tab(host).map_or((false, false), |t| (t.screen.modes.alt_screen, t.scroll > 0));
    let asked = modes(host);
    if asked.mouse != lico_vt::MouseMode::Off && !back && lines != 0 {
        let kind = if lines > 0 { lico_vt::MouseKind::WheelUp } else { lico_vt::MouseKind::WheelDown };
        let one = lico_vt::encode_mouse(lico_vt::MouseEvent { kind, col, row, mods: lico_vt::Mods::default() }, &asked);
        let steps = lines.unsigned_abs().div_ceil(3).min(10);
        let each = if shown_tab(host).and_then(|t| t.screen.agent) == Some("codex") { 3 } else { 1 };
        send(host, one.repeat(steps * each));
    } else if alt && lines != 0 {
        let key = if lines > 0 { lico_vt::Key::Up } else { lico_vt::Key::Down };
        let one = lico_vt::encode_key(key, lico_vt::Mods::default(), &asked);
        send(host, one.repeat(lines.unsigned_abs().min(10)));
    } else if lines != 0 {
        scroll_by(host, lines);
    }
    true
}

/// A press on the grid starts a selection (at the absolute line, so it stays on its text when the screen scrolls); the release ends it, and a click that did not move selects nothing.
pub fn mouse_button(host: &mut impl TermHost, mouse: (f64, f64), pressed: bool) -> bool {
    if pressed {
        let (Some((col, row)), Some(top)) = (point(host, mouse), shown_tab(host).map(|t| t.screen.top)) else { return false };
        let term = host.term_mut();
        term.sel = Some(Sel { anchor: (top + usize::from(row), col), focus: (top + usize::from(row), col) });
        term.dragging = true;
        host.set_dirty();
        return true;
    }
    if !host.term().dragging {
        return false;
    }
    let term = host.term_mut();
    term.dragging = false;
    if term.sel.is_some_and(|s| s.is_point()) {
        term.sel = None;
    }
    host.set_dirty();
    true
}

/// The pointer moved with the button held: the selection's far end follows it, and stays in the grid.
pub fn drag(host: &mut impl TermHost, mouse: (f64, f64)) {
    if !host.term().dragging {
        return;
    }
    let Some(top) = shown_tab(host).map(|t| t.screen.top) else { return };
    let Some((tcols, trows)) = shown_tab(host).map(|t| (t.screen.cols, t.screen.rows)) else { return };
    let term = host.term_mut();
    let [x0, y0, ..] = term.rect;
    let size = (tcols.min(term.grid.0), trows.min(term.grid.1));
    let (col, row) = screen::cell_near((mouse.0 as f32, mouse.1 as f32), (x0 as f32, y0 as f32), term.cell, size);
    let line = top + usize::from(row);
    if let Some(sel) = term.sel.as_mut() {
        sel.focus = (line, col);
    }
    host.set_dirty();
}
