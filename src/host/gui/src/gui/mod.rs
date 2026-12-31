//! The primary client (formerly candidate A2): winit, softbuffer and cosmic-text (shaping, font fallback).
//! With `--ui` it shows the first view; commands arrive on stdin for tests, see `handle_command`.

mod approval_modal;
mod browser_cues;
mod browser_strip;
#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/browser_strip_tests.rs"]
mod browser_strip_tests;
mod browser_view;
#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/browser_view_tests.rs"]
mod browser_view_tests;
mod call_column;
mod call_link;
mod call_view;
pub(crate) use lico_gui_primitives::{controls, scroll, theme, BACKGROUND, FONT_PX};
mod editor;
mod events;
mod fonts;
mod mention_popup;
mod slash;
mod newest; mod helpers; mod tasks; mod limits; mod look; mod drafts; mod goal; mod parted; mod pace;
mod menu; mod pane_cue; mod scroll_rows; mod long_line; mod turn_stop; mod back_button; #[cfg(test)] #[path = "../../../../../tests/host/gui/unit/gui/pane_cue_tests.rs"]
mod pane_cue_tests; // the menus; the agents' control of the panes (the cue, the switch, the stop key's words)
mod panel; mod provider_install_ui; mod migrate_ui; mod fleet_ui;
mod signin_ui; // a lost login: the key on the cards, the sign-in screen it opens and the way back (`M25-P23b`)
mod picture; mod drop_ui; // a pasted picture; what is dragged onto the window (`M29-P14`)
mod realbar;
#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/scroll_oracle.rs"]
mod scroll_oracle;
mod sidebar;
mod sidebar_calls;
mod sidebar_heal; // a listing the host did not answer is asked again (M25-P33)
mod sidebar_nav; mod dirmenu; use lico_gui_files::{archive, dirops, sidebar_tabs}; // the file operations of the Directories menu
mod chatbar; mod scrollbar; mod chatmenu; mod runnable; mod imagepeek; mod continue_ui; mod words_ui; mod services_ui; mod dashboard_ui; mod dashboard_host; mod numbers_ui; mod numbers_view; mod reports_view; mod reports_ui; mod question; mod auto_decide; mod overchat; mod cardscroll; mod marktip; mod contextlines; mod talktip; mod hovertip; mod board_ui; mod sandbox_ui; mod sandbox_rows; // the right-click menu of the chat: Model and Effort (`M25-P14c`); the window's side of continuing a conversation in another program (`M25-P19b`)
mod jobs; mod voice;
mod llm_find;
mod llm_rows;
mod local_rows;
mod pathbar;
mod openers;
mod reveal;
mod windowstate; mod lang_box; // the maximized start; the box of the language at the right end of the menu row
mod native_prompt;

mod chatcard; mod sidebar_chats; mod terminal_host; pub(crate) use lico_gui_terminal as terminal; // the Chats tab: the list and its fetch, and what a card says and draws
mod sidebar_render;
pub(crate) use lico_gui_transcript::{block_fold, blocks, times, tool_fold, transcript}; mod theme_host; mod lang_host; // when each line was written (`M24-P11a`), the blocks and the gutter (`M24-P11b`), a click selects a whole block and a second one folds it (`M24-P11c`)
mod transcript_host; mod tx_sel; #[cfg(test)] #[path = "../../../../../tests/host/gui/unit/gui/tx_sel_tests.rs"] mod tx_sel_tests;
mod ui;
mod update; pub use update::open_apart;
mod wire; mod state_line;

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::num::NonZeroU32;
use lico_os::unix::net::UnixStream;
use std::sync::Arc;
use std::thread;

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache};
use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{Ime, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use events::emit_ime;
pub(crate) use events::{key_letter, key_letter_cased};
#[cfg(test)]
pub(crate) use events::key_letter_parts;
use wire::{jint, jstr, json_escape};

const VISIBLE_LINES: usize = 40;
const LINE_HEX: usize = 88;
const LINE_CHARS: usize = 200;
const LINE_HEIGHT: usize = 18;
const NEUTRAL: u32 = 0xFF20_2020;

enum Ev {
    Sock(String), Theme(Option<bool>), // the desktop's answer to `system` (`M24-P11d`)
    Cmd(String),
    Tick, Fast, // once a second in the first view: ask the host for the sessions again; Fast: a frame showed lines whose times are not known, ask for them at once (`M25-P33`)
    Paste(picture::Pasted), // the answer to a paste key: the selection's text or a picture, or why there is none
    Drag(lico_screen::clipboard::drag::Signal), // something is dragged over the window, or was let go on it
    Async(panel::AsyncDone), // non-blocking host RPC result (e.g. SSH remote files, login status check, session start)
    Peek(imagepeek::Peeked), // the picture of the name under the pointer (`M31-P07g`)
    Host(update::Update), // the worker that brings the host to this build reports
    SockEnded(u64), // the reader of the host connection with this serial ended: the host is gone, or was replaced
    Voice(voice::VoiceEv),
}

struct View {
    lines: VecDeque<(i64, String)>, // (sequence number, text)
    surface: Option<Surface<Arc<Window>, Arc<Window>>>, // none in the first view, which owns one surface for the window
    buffer: Buffer,
    swash: SwashCache,
    session_rgb: u32,
    seq_rgb: u32,
}

struct SessionMeta {
    id: String,
    cursor: i64,
}

struct App {
    stale_pending: bool, // an input method still composing text that belonged to a session we left
    stale_empty: bool,
    pending_inputs: HashMap<String, (String, String)>,
    view_id: String,
    generation: i64,
    sent_count: u64,
    ed: editor::Editor, // the input box: the draft of the open session, the drafts of the others, what each was sent
    preedit: String,
    dirty: bool,
    quit: bool, // set by the menu or Ctrl+Q: the loop ends at the next turn
    meta: Vec<SessionMeta>,
    pending_show: Option<(String, Option<i64>)>,
    print_status: bool,
    window: Option<Arc<Window>>,
    context: Option<Context<Arc<Window>>>,
    view: Option<View>,
    font_system: Option<FontSystem>,
    sock: UnixStream,
    socket: String,
    serial: u64, // which connection to the host is current (a reader that ends for an older one says nothing)
    follow: bool, // the product window on the default socket: when the host goes away it looks for the host that took its place (it never starts one)
    updating: bool, // the worker that replaces the host is running: the end of the connection is its doing
    ended_meanwhile: bool, // the connection ended while the worker was running
    session: String,
    cursor: i64,
    dups: i64,
    gaps: i64,
    resyncs: i64,
    subscribed: bool,
    ui: ui::UiState,
    pace: pace::Pace, // when the next frame is drawn
}

/// Text from an agent is shown, never obeyed: control characters (escape, bell,
/// backspace, carriage return) and the bidirectional overrides are dropped.
fn clean(text: &str) -> String {
    clean_to(text, LINE_CHARS)
}

/// A line of a conversation, cleaned the same way and whole: it was cut at `LINE_CHARS`, and what came after could not be seen anywhere (`M31-P07q`).
fn clean_line(text: &str) -> String {
    clean_to(text, usize::MAX)
}

fn clean_to(text: &str, most: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}' | '\u{200E}' | '\u{200F}' | '\u{061C}'))
        .take(most)
        .collect()
}

fn fill_rect(buf: &mut [u32], width: usize, x: usize, y: usize, size: usize, color: u32) {
    for row in y..y + size {
        for col in x..(x + size).min(width) {
            if let Some(px) = buf.get_mut(row * width + col) {
                *px = color;
            }
        }
    }
}

impl App {
    fn send(&mut self, line: &str) {
        let _ = self.sock.write_all(line.as_bytes());
        let _ = self.sock.write_all(b"\n");
    }

    /// The host was replaced: a connection to the new one, a view of the open session attached again (from its latest screen: the new host's
    /// record is the one that counts), and the line that says what was done.
    fn reconnect(&mut self, line: String) {
        self.host_did(line);
        let (Ok(sock), Some(proxy)) = (UnixStream::connect(&self.socket), self.ui.proxy.clone()) else {
            self.host_says("The new host cannot be reached; close the window and run `lico gui` again.".to_string());
            return;
        };
        let Ok(reader) = sock.try_clone() else { return };
        self.serial += 1;
        spawn_reader(reader, proxy, self.serial);
        self.updating = false;
        self.ended_meanwhile = false;
        self.sock = sock;
        self.release_held();
        self.view_id.clear();
        self.subscribed = false;
        self.cursor = -1;
        for m in &mut self.meta {
            m.cursor = -1;
        }
        let open = self.session.clone();
        if !open.is_empty() {
            self.show(&open, None);
        }
        self.send("{\"op\":\"status\"}");
        self.sidebar_heal(); // a listing that failed while the host was being replaced is asked again (M25-P33)
    }

    /// The connection to the host ended. A window never starts, stops or replaces a host after its own start (an old window and a new one
    /// could otherwise replace each other's host for ever): it says so and looks for the host that took the place, on the same socket.
    fn on_sock_end(&mut self) {
        update::trace(&format!("socket ended: updating {}, follow {}", self.updating, self.follow));
        if self.updating {
            self.ended_meanwhile = true; // the worker of this window ended the host; it reports when it is done
            return;
        }
        if !self.follow {
            return;
        }
        self.host_says("The host was replaced; reconnecting...".to_string());
        if let Some(proxy) = self.ui.proxy.clone() {
            let socket = self.socket.clone();
            thread::spawn(move || {
                let update = if update::wait_for_host(&socket) {
                    update::Update::Replaced("The host was replaced; this window is attached to the new one.".to_string())
                } else {
                    update::Update::Stopped("The host is gone; close this window and run `lico gui` again.".to_string())
                };
                let _ = proxy.send_event(Ev::Host(update));
            });
        }
    }

    fn load_fonts(&mut self) {
        if self.font_system.is_none() {
            self.font_system = Some(fonts::system(self.ui.faces.plain));
            self.ui.fonts_gen += 1;
        }
    }

    fn present_neutral(&mut self) {
        // leave the compositor-visible window blank once the view is released
        if let (Some(window), Some(context)) = (&self.window, &self.context) {
            let size = window.inner_size();
            if let (Some(w), Some(h), Ok(mut surface)) =
                (NonZeroU32::new(size.width), NonZeroU32::new(size.height), Surface::new(context, window.clone()))
            {
                surface.resize(w, h).ok();
                if let Ok(mut buf) = surface.buffer_mut() {
                    buf.fill(NEUTRAL);
                    buf.present().ok();
                }
            }
        }
    }

    fn hide(&mut self) {
        self.part(); self.panel_close(); // a panel's text (a sign-in code) is never parked as a draft: the panel gives back the draft it took
        if !self.session.is_empty() {
            // a composition in progress is committed to the session it was typed for
            let pending = std::mem::take(&mut self.preedit);
            self.ed.park(&self.session, &pending);
            if !pending.is_empty() {
                // the input method keeps composing it (winit offers no reset without losing the
                // input context); the first commit it sends afterwards belongs to the old session
                self.stale_pending = true;
                self.stale_empty = false;
            }
        }
        if !self.view_id.is_empty() {
            let msg = format!("{{\"op\":\"view.detach\",\"view\":\"{}\"}}", self.view_id);
            self.send(&msg);
            self.view_id.clear();
        } else if self.subscribed && !self.session.is_empty() {
            let msg = format!("{{\"op\":\"unsubscribe\",\"session\":\"{}\"}}", self.session);
            self.send(&msg);
        }
        self.subscribed = false;
        if let Some(m) = self.meta.iter_mut().find(|m| m.id == self.session) {
            m.cursor = self.cursor; // navigation metadata survives; the view does not
        }
        if self.view.take().is_some() && !self.ui.enabled {
            self.present_neutral(); // the dropped view released its surface, glyph cache and lines
        }
        self.ui.composed = None; self.ui.hit_lines = Vec::new();
        self.ui.tx_rows.clear(); self.ui.tx_sel = None; self.ui.tx_drag_anchor = None;
        self.session.clear(); // nothing typed while no view is shown can be sent anywhere
        if self.ui.enabled {
            self.refresh_list();
        }
        lico_util::heap::trim_heap();
    }

    fn show(&mut self, id: &str, after: Option<i64>) {
        let Some(window) = self.window.clone() else {
            self.pending_show = Some((id.to_string(), after)); // applied once the window exists
            return;
        };
        self.hide(); self.ui.terminal.active = None; // a session takes the view; a terminal tab is shown again by its tab
        self.load_fonts();
        let Some(context) = self.context.as_ref() else { return };
        let surface = if self.ui.enabled { None } else { Some(Surface::new(context, window.clone()).expect("surface")) };
        let scale = self.ui.scale.max(1.0);
        let (fp, lh) = (self.font_px(), self.line_h());
        let fs = self.font_system.as_mut().expect("fonts");
        let buffer = Buffer::new(fs, Metrics::new(fp * scale, lh * scale));
        let rgb = 0xFF00_0000 | (u32::from_str_radix(id.get(1..7).unwrap_or("0"), 16).unwrap_or(0) & 0xFF_FFFF);
        self.view = Some(View {
            lines: VecDeque::new(), surface, buffer, swash: SwashCache::new(), session_rgb: rgb, seq_rgb: 0xFF00_0000,
        });
        self.session = id.to_string(); self.ui.oldest_known = -1; (self.ui.ask_mark, self.ui.ask_more) = (None, 0); self.come_back(id, after.is_none()); // what is above the first line is not known yet: the first scroll to the top asks
        self.card_forget(); // a card of this session has not been on screen yet
        let remembered = self.meta.iter().find(|m| m.id == id).map(|m| m.cursor).unwrap_or(-1);
        // an explicit cursor replays after it; otherwise ask for the latest screen
        self.cursor = after.unwrap_or(remembered);
        self.ed.resume(id);
        let msg = if after.is_none() {
            // a view is registered with the host and gets the latest screen first
            format!("{{\"op\":\"view.attach\",\"session\":\"{id}\",\"kind\":\"gui\",\"after\":{}}}", self.cursor)
        } else {
            format!("{{\"op\":\"subscribe\",\"session\":\"{id}\",\"after\":{}}}", self.cursor)
        };
        self.send(&msg);
        if self.ui.enabled {
            self.refresh_list();
        }
        // the first view waits for the snapshot before it draws: a frame without the lines is a frame thrown away
        self.dirty = !self.ui.enabled;
    }

    fn append_line(&mut self, seq: i64, hex: &str) {
        if self.ui.enabled {
            let hex = &hex[..hex.len().min(LINE_HEX)];
            return self.push_line(seq, format!("{seq:08} {hex}"));
        }
        let Some(view) = self.view.as_mut() else { return };
        let hex = &hex[..hex.len().min(LINE_HEX)];
        view.lines.push_back((seq, format!("{seq:08} {hex}")));
        while view.lines.len() > VISIBLE_LINES {
            view.lines.pop_front();
        }
        view.seq_rgb = 0xFF00_0000 | (seq as u32 & 0xFF_FFFF);
        self.cursor = seq;
        self.dirty = true; // drawn once when the event queue is drained
    }

    fn append_text(&mut self, seq: i64, text: &str) {
        if self.ui.enabled {
            return self.push_line(seq, clean_line(text));
        }
        let Some(view) = self.view.as_mut() else { return };
        view.lines.push_back((seq, clean_line(text)));
        while view.lines.len() > VISIBLE_LINES {
            view.lines.pop_front();
        }
        view.seq_rgb = 0xFF00_0000 | (seq as u32 & 0xFF_FFFF);
        self.cursor = seq;
        self.dirty = true;
    }

    fn on_snapshot_lines(&mut self, reply: &str) {
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(reply) {
            let snapshot = &parsed["snapshot"];
            if snapshot["text"] == true {
                for entry in snapshot["lines"].as_array().into_iter().flatten() {
                    if let (Some(seq), Some(text)) = (entry[0].as_i64(), entry[1].as_str()) {
                        self.append_text(seq, text);
                    }
                }
                return;
            }
        }
        let Some(start) = reply.find("\"lines\":[") else { return };
        let mut rest = &reply[start + 9..];
        while let Some(open) = rest.find('[') {
            let body = &rest[open + 1..];
            let Some(comma) = body.find(',') else { break };
            let Ok(seq) = body[..comma].parse::<i64>() else { break };
            let Some(q1) = body.find('"') else { break };
            let Some(q2) = body[q1 + 1..].find('"') else { break };
            let text = &body[q1 + 1..q1 + 1 + q2];
            self.append_line(seq, text.get(9..).unwrap_or(""));
            rest = &body[q1 + 1 + q2..];
        }
    }

    fn on_status(&mut self, line: &str) {
        self.host_answered();
        let mut rest = line;
        let mut meta = Vec::new();
        while let Some(i) = rest.find("\"session\":\"") {
            let after = &rest[i + 11..];
            let Some(end) = after.find('"') else { break };
            meta.push(SessionMeta { id: after[..end].to_string(), cursor: -1 });
            rest = &after[end..];
        }
        self.meta = meta;
    }

    fn on_sock_line(&mut self, line: &str) {
        if self.on_input_reply(line) || self.on_resume_reply(line) || self.on_reconnect_reply(line) || self.on_picture_reply(line) || self.on_clip_line(line) {
            return;
        }
        match jstr(line, "ev") {
            Some("rec") => {
                if self.view.is_none() || jstr(line, "session") != Some(self.session.as_str()) {
                    return;
                }
                let Some(seq) = jint(line, "seq") else { return };
                if seq <= self.cursor {
                    self.dups += 1;
                    return;
                }
                if self.cursor >= 0 && seq != self.cursor + 1 {
                    self.gaps += 1;
                }
                if line.contains("\"text\":") {
                    let parsed: Option<serde_json::Value> = serde_json::from_str(line).ok();
                    if let Some(text) = parsed.as_ref().and_then(|v| v["text"].as_str()) {
                        self.append_text(seq, text);
                    }
                } else if let Some(data) = jstr(line, "data") {
                    self.append_line(seq, data);
                }
            }
            Some("overflow") if jstr(line, "session") != Some(self.session.as_str()) || self.view.is_none() => {} // not our visible session
            Some("overflow") => {
                // the host dropped this stream: fetch a fresh snapshot instead of guessing
                self.subscribed = false;
                self.resyncs += 1;
                self.emit_state("overflow");
                let msg = format!("{{\"op\":\"subscribe\",\"session\":\"{}\",\"after\":{},\"snapshot\":true}}", self.session, self.cursor);
                self.send(&msg);
            }
            _ if line.contains("\"ok\":1") && line.contains("\"gap\":") => {
                self.subscribed = true;
                if let Some(view) = jstr(line, "view") { self.view_id = view.to_string(); }
                if let Some(generation) = jint(line, "generation") { self.generation = generation; }
                if line.contains("\"snapshot\":") && self.view.is_some() {
                    self.take_snapshot(line); // (`parted.rs`)
                    if let Some(snap) = line.find("\"snapshot\":").and_then(|i| jint(&line[i..], "seq")) {
                        self.cursor = snap;
                    }
                    self.apply_pending_search_jump();
                }
                self.emit_state("subscribed");
                self.dirty = true;
            }
            _ if line.contains("\"accounts\":[") && self.ui.enabled => self.ui_accounts(line),
            _ if line.contains("\"oldest\":") && line.contains("\"lines\":[") && !line.contains("\"sessions\":[") && self.ui.enabled => self.ui_history(line),
            _ if line.contains("\"stamps\":[") && self.ui.enabled => self.ui_stamps(line),
            _ if line.contains("\"sessions\":[") => {
                if self.ui.enabled {
                    self.ui_status(line);
                }
                self.on_status(line);
                if self.print_status {
                    println!("{line}");
                    let _ = std::io::stdout().flush();
                }
                self.print_status = false;
                self.emit_state("loaded");
            }
            _ => {}
        }
    }

    /// Draw a full page of distinct Hangul and then of distinct ideographs so the
    /// glyph caches reach a realistic worst case; the harness reads memory after.
    fn stress(&mut self) {
        for base in [0xAC00u32, 0x4E00u32] {
            let lines: VecDeque<(i64, String)> = (0..VISIBLE_LINES)
                .map(|row| (row as i64, (0..59).filter_map(|col| char::from_u32(base + (row * 59 + col) as u32)).collect()))
                .collect();
            let Some(view) = self.view.as_mut() else { return };
            view.lines = lines;
            self.draw();
        }
        self.emit_state("stressed");
    }

    fn handle_command(&mut self, line: &str, event_loop: &ActiveEventLoop) {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("show") => {
                if let Some(id) = words.next() {
                    let after = words.next().and_then(|a| a.parse().ok());
                    self.show(id, after);
                }
            }
            Some("hide") => {
                self.hide();
                self.emit_state("hidden");
            }
            Some("status") => self.emit_state("status"),
            Some("ui") => self.ui_dump(),
            Some("redraw") => {
                if let Some(window) = &self.window {
                    window.request_redraw(); // a frame with nothing changed: what it costs is what the dump's frame counters show
                }
            }
            Some("repaint") => {
                self.ui.composed = None; // the next frame is a full repaint, whatever the last one left
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            Some("lines") => {
                let shown: Vec<String> = self.view.iter().flat_map(|v| v.lines.iter()).map(|l| format!("\"{}\"", json_escape(&l.1))).collect();
                println!("{{\"ev\":\"lines\",\"lines\":[{}]}}", shown.join(","));
                let _ = std::io::stdout().flush();
            }
            Some("text") => emit_ime("text", self.ed.text()),
            Some("stress") => self.stress(),
            Some("hoststatus") => {
                self.print_status = true; self.ui.said.ask();
                self.send("{\"op\":\"status\"}");
            }
            Some("load") => { self.ui.said.ask(); self.send("{\"op\":\"status\"}") }
            Some("clock") => self.card_clock(words.next(), words.next()), // tests only
            Some("quit") => {
                if self.ui.enabled { self.flush_workspace_state(); }
                event_loop.exit();
            }
            _ => {}
        }
    }

    fn draw(&mut self) {
        let began = std::time::Instant::now();
        self.pace.begun(began);
        if self.ui.enabled {
            self.draw_ui();
            return self.pace.took(began.elapsed());
        }
        let prompt = format!("> {}[{}]", self.ed.text(), self.preedit);
        let (Some(window), Some(view), Some(fs)) = (&self.window, self.view.as_mut(), self.font_system.as_mut()) else {
            return;
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        let Some(surface) = view.surface.as_mut() else { return };
        if surface.resize(w, h).is_err() {
            return;
        }
        let (width, height) = (w.get() as usize, h.get() as usize);
        let mut text = String::from("      \u{d55c}\u{ae00} Lico session view");
        for line in &view.lines {
            text.push('\n');
            text.push_str(&line.1);
        }
        text.push('\n');
        text.push_str(&prompt);
        view.buffer.set_size(Some(width as f32), Some(height as f32));
        view.buffer.set_text(&text, &Attrs::new().family(Family::Monospace), Shaping::Advanced, None);
        view.buffer.shape_until_scroll(fs, true);
        let Ok(mut buf) = surface.buffer_mut() else { return };
        buf.fill(BACKGROUND);
        fill_rect(&mut buf, width, 0, 0, 16, view.session_rgb);
        fill_rect(&mut buf, width, 16, 0, 16, view.seq_rgb);
        let ink = Color::rgb(0xE0, 0xE0, 0xE0);
        view.buffer.draw(fs, &mut view.swash, ink, |x, y, gw, gh, color| {
            let alpha = color.a() as u32;
            for row in 0..gh as i32 {
                for col in 0..gw as i32 {
                    let (px, py) = (x + col, y + row);
                    if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height {
                        let idx = py as usize * width + px as usize;
                        let dst = buf[idx];
                        let mix = |s: u8, shift: u32| {
                            let d = (dst >> shift) & 0xFF;
                            (d + ((s as u32).wrapping_sub(d) as i32 * alpha as i32 / 255) as u32) & 0xFF
                        };
                        buf[idx] = 0xFF00_0000 | mix(color.r(), 16) << 16 | mix(color.g(), 8) << 8 | mix(color.b(), 0);
                    }
                }
            }
        });
        window.pre_present_notify();
        let _ = buf.present();
    }
}

impl ApplicationHandler<Ev> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title(if self.ui.markers || !self.ui.enabled { "Lico candidate A".to_string() } else { lico_host::ident::title() }) // the product window says version and commit; the measurement client keeps its marker title
            .with_inner_size(LogicalSize::new(1200.0, 800.0));
        if self.ui.maximized_requested {
            attrs = attrs.with_maximized(true).with_visible(false); // hidden until the state is set where a window manager reads it (windowstate.rs)
        }
        let window = Arc::new(event_loop.create_window(attrs).expect("window"));
        if self.ui.maximized_requested {
            windowstate::set_initial_maximized(&window);
            window.set_visible(true);
            window.set_maximized(true);
        }
        window.set_ime_allowed(true);
        self.ui.scale = window.scale_factor() as f32;
        self.context = Some(Context::new(window.clone()).expect("context"));
        if self.ui.enabled {
            self.load_fonts();
            self.ui.surface = self.context.as_ref().and_then(|c| Surface::new(c, window.clone()).ok());
        }
        if self.ui.enabled { self.ui.drag.listen(&window, self.ui.proxy.as_ref()); }
        self.window = Some(window);
        if self.ui.enabled {
            self.send("{\"op\":\"status\"}");
            self.send("{\"op\":\"account.list\"}");
            self.dirty = true;
        } else {
            self.present_neutral();
        }
        if let Some((id, after)) = self.pending_show.take() {
            self.show(&id, after);
        }
        println!("{{\"ev\":\"ready\",\"pid\":{}}}", std::process::id());
        let _ = std::io::stdout().flush();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        self.pace.event(&event, std::time::Instant::now());
        if self.ui.enabled && self.ui_window_event(&event) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                self.stop_voice(); if self.ui.enabled { self.flush_workspace_state(); }
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::ThemeChanged(theme) => self.on_window_theme(theme),
            WindowEvent::Resized(_) => {
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => self.typed_key(&event), // keys the input method did not take (space, digits, Latin text) arrive here
            WindowEvent::Ime(ime) => {
                self.lang_box_ime(&ime);
                match ime {
                    Ime::Preedit(text, _) => {
                        if self.stale_pending {
                            if text.is_empty() {
                                self.stale_empty = true; // a commit usually follows an empty preedit
                            } else if self.stale_empty {
                                self.stale_pending = false; // a new composition began: the old one ended without a commit
                            }
                        }
                        emit_ime("preedit", &text);
                        self.preedit = text;
                    }
                    Ime::Commit(text) if self.stale_pending => {
                        self.stale_pending = false; // the old composition finishing (whatever its text), not new typing
                        emit_ime("ignored", &text);
                    }
                    Ime::Commit(text) if self.ui.sandbox.is_none() && (self.browser_commit(&text) || self.terminal_commit(&text)) => {
                        emit_ime("commit", &text); // for the page: the address row keeps its own text
                        self.preedit.clear();
                    }
                    Ime::Commit(text) => self.ime_commit_text(&text),
                    Ime::Enabled => emit_ime("enabled", ""),
                    Ime::Disabled => emit_ime("disabled", ""),
                }
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Wait);
        self.take_dropped_files();
        self.put_arrived();
        if self.quit {
            self.stop_voice(); if self.ui.enabled { self.flush_workspace_state(); }
            event_loop.exit();
        }
        if let Some(until) = self.frame_held() {
            event_loop.set_control_flow(ControlFlow::WaitUntil(until)); // a conversation just opened is drawn once, when it is read (`parted.rs`)
        } else if self.dirty {
            if let Some(turn) = self.frame_turn(std::time::Instant::now()) {
                event_loop.set_control_flow(ControlFlow::WaitUntil(turn)); // too many frames: the next one waits its turn
            } else {
                self.dirty = false;
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Ev) {
        match event {
            Ev::Sock(line) => self.on_sock_line(&line),
            Ev::Cmd(line) => self.handle_command(&line, event_loop),
            Ev::Tick => self.ui_tick(), Ev::Fast => self.times_fast(), Ev::Theme(dark) => self.on_system_theme(dark),
            Ev::Paste(answer) => self.on_paste_answer(answer),
            Ev::Drag(signal) => self.on_drag(signal),
            Ev::Async(done) => self.on_async_done(done), Ev::Peek(peeked) => self.on_image_peek(peeked),
            Ev::Host(update::Update::Line(line)) => {
                self.host_says(line);
            }
            Ev::Host(update::Update::Stopped(line)) => {
                // the worker is done and nothing was replaced; if the connection ended meanwhile, the host that took its place is looked for
                self.host_says(line);
                self.updating = false;
                if std::mem::take(&mut self.ended_meanwhile) {
                    self.on_sock_end();
                }
            }
            Ev::Host(update::Update::Replaced(line)) => self.reconnect(line),
            Ev::SockEnded(serial) if serial == self.serial => self.on_sock_end(), Ev::SockEnded(_) => {}
            Ev::Voice(ev) => self.on_voice_event(ev),
        }
    }
}

pub fn run(args: Vec<String>) {
    let arg = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    // `lico gui` is the product: it finds (or starts) the host itself and shows the first view; the name the
    // measurement harness uses keeps the older bare view unless it is given --ui
    let product = args[0] == "lico-gui";
    let explicit = arg("--socket");
    let socket = explicit.clone().unwrap_or_else(update::ensure_host);
    // a host of another build is replaced by a worker once the window exists (the window shows at once and says so)
    let outdated = if explicit.is_none() { update::stale(&socket) } else { None };
    let host_notice = outdated.as_ref().map(|_| "Updating the host to this build...".to_string());
    let sock = match UnixStream::connect(&socket) {
        Ok(sock) => sock,
        Err(e) => {
            eprintln!("lico: cannot reach the host at {socket}: {e}");
            std::process::exit(3);
        }
    };
    let reader = sock.try_clone().expect("clone");
    let event_loop = EventLoop::<Ev>::with_user_event().build().expect("event loop");
    let proxy = event_loop.create_proxy();
    let proxy_for_ticks = proxy.clone();
    let proxy_for_paste = proxy.clone();
    let proxy_for_update = proxy.clone();
    spawn_reader(reader, proxy.clone(), 0);
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if proxy.send_event(Ev::Cmd(line)).is_err() {
                break;
            }
        }
        if !product {
            let _ = proxy.send_event(Ev::Cmd("quit".into())); // the measurement client ends with its input; the window of a person does not
        }
    });
    let ui_mode = product || args.iter().any(|a| a == "--ui");
    if ui_mode {
        let ticker = proxy_for_ticks; transcript_host::spawn_fast(ticker.clone());
        thread::spawn(move || loop {
            thread::sleep(std::time::Duration::from_millis(1000));
            if ticker.send_event(Ev::Tick).is_err() {
                break;
            }
        });
    }
    let windowed = args.iter().any(|a| a == "--windowed") || std::env::var_os("LICO_WINDOWED").is_some_and(|v| v == "1");
    let workbench = product || args.iter().any(|a| a == "--workbench");
    let mut app = App {
        stale_pending: false, stale_empty: false, pending_inputs: HashMap::new(), view_id: String::new(), generation: 1, sent_count: 0,
        ed: Default::default(), preedit: String::new(), dirty: false, quit: false, meta: Vec::new(), pending_show: None, print_status: false,
        window: None, context: None, view: None, font_system: None, sock, socket: socket.clone(), serial: 0, follow: explicit.is_none(), updating: outdated.is_some(), ended_meanwhile: false,
        session: String::new(), cursor: -1, dups: 0, gaps: 0, resyncs: 0, subscribed: false,
        ui: ui::UiState { enabled: ui_mode, markers: !product, workbench, maximized_requested: product && !windowed, menu: product || args.iter().any(|a| a == "--menu"), faces: fonts::Faces::new(!product && args.iter().any(|a| a == "--plain-fonts")), no_scroll_step: !product && args.iter().any(|a| a == "--no-scroll-step"), scale: 1.0, proxy: Some(proxy_for_paste), host_notice, ..Default::default() }, pace: Default::default(),
    };
    if let Some(path) = drafts::file().filter(|_| ui_mode) { app.drafts_read(path); }
    if let Some(seen) = outdated {
        let socket = socket.clone();
        thread::spawn(move || {
            let tell = |update: update::Update| {
                let _ = proxy_for_update.send_event(Ev::Host(update));
            };
            update::run(&socket, seen, &|| update::try_ensure_host().map_err(|(message, _)| message), &tell);
        });
    }
    event_loop.run_app(&mut app).expect("run");
}

/// The lines of the host's socket reach the loop as events, for as long as the connection lasts.
fn spawn_reader(reader: UnixStream, proxy: winit::event_loop::EventLoopProxy<Ev>, serial: u64) {
    thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if proxy.send_event(Ev::Sock(line)).is_err() {
                return;
            }
        }
        let _ = proxy.send_event(Ev::SockEnded(serial));
    });
}
