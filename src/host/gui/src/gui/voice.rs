//! On-demand live voice STT dictation client (`M33-P87`).
//!
//! Spawns a local JSONL stdio helper (`$XDG_CONFIG_HOME/lico/voice.json`, or `lico-stt --stream` on
//! `PATH` / `$HOME/bin`) only while toggled ON. When OFF, zero threads, timers, pipes, or child
//! processes exist, keeping idle GUI RSS and wake-ups unchanged.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use winit::event_loop::EventLoopProxy;

use super::{emit_ime, App, Ev};

const MAX_CONFIG_BYTES: u64 = 4096;
const MAX_LINE_BYTES: usize = 64 * 1024;
const MAX_STDERR_BYTES: usize = 512;
const STOP_GRACE: Duration = Duration::from_millis(400);
const STOP_POLL: Duration = Duration::from_millis(20);
const DEFAULT_PROGRAM: &str = "lico-stt";
const DEFAULT_ARG: &str = "--stream";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum VoicePhase {
    #[default]
    Off,
    Loading,
    Listening,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VoiceConfig {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VoiceCommand {
    Send,
    Clear,
    Undo,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VoiceEventKind {
    Status(VoicePhase),
    Partial(String),
    Final(String),
    Command(VoiceCommand),
    Error(String),
    Ended,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VoiceEv {
    pub gen: u64,
    pub kind: VoiceEventKind,
}

#[derive(Default)]
pub(crate) struct VoiceState {
    pub phase: VoicePhase,
    /// Uncommitted live dictation byte range inside `ed.text()`.
    pub span: Option<(usize, usize)>,
    span_target: Option<String>,
    /// Targets whose current composer draft contains voice-dictated text.
    draft_targets: std::collections::HashSet<String>,
    gen: u64,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    rx: Option<mpsc::Receiver<VoiceEv>>,
}

impl VoiceState {
    pub(crate) fn is_active(&self) -> bool {
        self.phase != VoicePhase::Off
    }

    pub(crate) fn mark_draft(&mut self, target: &str) {
        if !target.is_empty() {
            self.draft_targets.insert(target.to_string());
        }
    }

    pub(crate) fn has_draft(&self, target: &str) -> bool {
        !target.is_empty() && self.draft_targets.contains(target)
    }

    pub(crate) fn clear_draft(&mut self, target: &str) {
        self.draft_targets.remove(target);
    }

    pub(crate) fn take_draft(&mut self, target: &str) -> bool {
        self.draft_targets.remove(target)
    }

    pub(crate) fn label(&self) -> &'static str {
        match self.phase {
            VoicePhase::Off => "Voice input: off (click to dictate)",
            VoicePhase::Loading => "Voice input: loading...",
            VoicePhase::Listening => "Voice input: listening (click to stop)",
        }
    }

    pub(crate) fn ground(&self) -> u32 {
        match self.phase {
            VoicePhase::Off => 0xFF2C_2F34,
            VoicePhase::Loading => 0xFF6B_4E1D,
            VoicePhase::Listening => 0xFF1E_5A46,
        }
    }

    pub(crate) fn clear_span(&mut self) {
        self.span = None;
        self.span_target = None;
    }

    fn take_handle(&mut self) -> (Option<ChildStdin>, Option<Child>) {
        self.clear_span();
        self.phase = VoicePhase::Off;
        self.gen = self.gen.wrapping_add(1);
        self.rx = None;
        (self.stdin.take(), self.child.take())
    }
}

impl Drop for VoiceState {
    fn drop(&mut self) {
        let (stdin, child) = self.take_handle();
        drop(stdin);
        if let Some(mut c) = child {
            reap_child(&mut c);
        }
    }
}

fn reap_child(child: &mut Child) {
    let deadline = Instant::now() + STOP_GRACE;
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            Ok(None) => thread::sleep(STOP_POLL),
        }
    }
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file())
}

/// Resolves a binary name against `PATH`, sibling dir of `lico`, and `HOME`/`USERPROFILE` (`bin`, `.local/bin`, `.cargo/bin`).
pub(super) fn find_program(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('\0') || name.contains('\n') || name.contains('\r') {
        return None;
    }
    let has_sep = name.contains('/') || name.contains(std::path::MAIN_SEPARATOR);
    if has_sep {
        let p = PathBuf::from(name);
        return is_executable(&p).then_some(p);
    }
    let file_candidates: Vec<String> = if cfg!(windows) && !name.ends_with(".exe") {
        vec![format!("{name}.exe"), name.to_string()]
    } else {
        vec![name.to_string()]
    };
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            for cand in &file_candidates {
                let full = dir.join(cand);
                if is_executable(&full) {
                    return Some(full);
                }
            }
        }
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        for cand in &file_candidates {
            let full = exe_dir.join(cand);
            if is_executable(&full) {
                return Some(full);
            }
        }
    }
    let homes: Vec<PathBuf> = [std::env::var_os("HOME"), std::env::var_os("USERPROFILE")]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .collect();
    for home in homes {
        for bin in [home.join("bin"), home.join(".local").join("bin"), home.join(".cargo").join("bin")] {
            for cand in &file_candidates {
                let full = bin.join(cand);
                if is_executable(&full) {
                    return Some(full);
                }
            }
        }
    }
    None
}

fn config_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        let p = PathBuf::from(xdg);
        if p.is_absolute() {
            return Some(p.join("lico").join("voice.json"));
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("lico").join("voice.json"))
}

pub(super) fn load_config_from(path: &Path) -> Result<Option<VoiceConfig>, String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Cannot read voice config: {e}")),
    };
    if meta.file_type().is_symlink() {
        return Err("Voice config must not be a symlink".into());
    }
    if !meta.is_file() {
        return Err("Voice config must be a regular file".into());
    }
    if meta.len() > MAX_CONFIG_BYTES {
        return Err("Voice config exceeds 4 KiB limit".into());
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Cannot read voice config: {e}"))?;
    let val: serde_json::Value = serde_json::from_str(&raw).map_err(|_| "Voice config is not valid JSON".to_string())?;
    let program = val["program"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('\0') && !s.contains('\n') && !s.contains('\r'))
        .ok_or_else(|| "Voice config missing valid 'program'".to_string())?
        .to_string();
    let args = match val.get("args") {
        None | Some(serde_json::Value::Null) => Vec::new(),
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string).ok_or_else(|| "Voice config 'args' must be strings".to_string()))
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("Voice config 'args' must be an array".into()),
    };
    Ok(Some(VoiceConfig { program, args }))
}

pub(super) fn resolve_config() -> Result<VoiceConfig, String> {
    if let Some(path) = config_path() {
        if let Some(cfg) = load_config_from(&path)? {
            return Ok(cfg);
        }
    }
    Ok(VoiceConfig { program: DEFAULT_PROGRAM.into(), args: vec![DEFAULT_ARG.into()] })
}

pub(super) fn parse_voice_line(line: &str) -> Option<VoiceEventKind> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    match val["kind"].as_str()? {
        "status" => match val["state"].as_str()? {
            "loading" => Some(VoiceEventKind::Status(VoicePhase::Loading)),
            "listening" => Some(VoiceEventKind::Status(VoicePhase::Listening)),
            _ => None,
        },
        "partial" => Some(VoiceEventKind::Partial(val["text"].as_str()?.to_string())),
        "final" => Some(VoiceEventKind::Final(val["text"].as_str()?.to_string())),
        "command" => match val["action"].as_str()? {
            "send" => Some(VoiceEventKind::Command(VoiceCommand::Send)),
            "clear" => Some(VoiceEventKind::Command(VoiceCommand::Clear)),
            "undo" => Some(VoiceEventKind::Command(VoiceCommand::Undo)),
            _ => None,
        },
        "error" => Some(VoiceEventKind::Error(val["message"].as_str().unwrap_or("helper error").to_string())),
        _ => None,
    }
}

fn clean_utterance(raw: &str) -> String {
    let (norm, _) = lico_gui_editor::normalise(raw);
    norm.replace('\n', " ")
}

fn needs_space_before(text: &str, at: usize, incoming: &str) -> bool {
    if at == 0 || !text.is_char_boundary(at) {
        return false;
    }
    let Some(prev) = text[..at].chars().next_back() else { return false };
    let Some(first) = incoming.chars().next() else { return false };
    !prev.is_whitespace()
        && !first.is_whitespace()
        && !matches!(first, '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '}' | '\u{3002}' | '\u{ff0c}' | '\u{ff01}' | '\u{ff1f}')
}

fn clamped_span(text: &str, span: (usize, usize)) -> Option<(usize, usize)> {
    (span.0 <= span.1 && span.1 <= text.len() && text.is_char_boundary(span.0) && text.is_char_boundary(span.1)).then_some(span)
}

fn send_event(proxy: Option<&EventLoopProxy<Ev>>, tx: Option<&mpsc::Sender<VoiceEv>>, ev: VoiceEv) -> bool {
    if let Some(p) = proxy {
        p.send_event(Ev::Voice(ev)).is_ok()
    } else if let Some(t) = tx {
        t.send(ev).is_ok()
    } else {
        false
    }
}

fn read_capped_line<R: BufRead>(reader: &mut R, out: &mut Vec<u8>) -> std::io::Result<usize> {
    out.clear();
    let mut total = 0usize;
    loop {
        let avail = reader.fill_buf()?;
        if avail.is_empty() {
            return Ok(total);
        }
        let nl = avail.iter().position(|&b| b == b'\n');
        let take = nl.map_or(avail.len(), |i| i + 1);
        let room = MAX_LINE_BYTES.saturating_sub(out.len());
        if room > 0 {
            out.extend_from_slice(&avail[..take.min(room)]);
        }
        reader.consume(take);
        total += take;
        if nl.is_some() {
            return Ok(total);
        }
    }
}

impl App {
    pub(crate) fn voice_clear_span(&mut self) {
        self.ui.voice.clear_span();
        if self.ed.text().is_empty() {
            let target = self.prompt_target_id();
            self.ui.voice.clear_draft(&target);
        }
    }

    pub(crate) fn toggle_voice(&mut self) {
        if self.ui.voice.is_active() {
            self.stop_voice();
            self.ui.flash = Some("Voice input stopped.".into());
            self.dirty = true;
            return;
        }
        let cfg = match resolve_config() {
            Ok(c) => c,
            Err(msg) => {
                self.ui.flash = Some(msg);
                self.dirty = true;
                return;
            }
        };
        if let Err(msg) = self.start_voice_with(cfg) {
            self.ui.flash = Some(msg);
        }
        self.dirty = true;
    }

    pub(super) fn start_voice_with(&mut self, cfg: VoiceConfig) -> Result<(), String> {
        self.stop_voice();
        let bin = find_program(&cfg.program).ok_or_else(|| format!("Voice helper not found ({})", cfg.program))?;
        let mut child = Command::new(&bin)
            .args(&cfg.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start voice helper: {e}"))?;
        let stdin = child.stdin.take();
        let Some(stdout) = child.stdout.take() else {
            reap_child(&mut child);
            return Err("Voice helper stdout unavailable".into());
        };
        let stderr = child.stderr.take();
        let gen = self.ui.voice.gen.wrapping_add(1);
        self.ui.voice.gen = gen;
        self.ui.voice.phase = VoicePhase::Loading;
        self.ui.voice.clear_span();
        self.ui.voice.stdin = stdin;
        self.ui.voice.child = Some(child);

        let proxy = self.ui.proxy.clone();
        let tx = if proxy.is_none() {
            let (tx, rx) = mpsc::channel();
            self.ui.voice.rx = Some(rx);
            Some(tx)
        } else {
            self.ui.voice.rx = None;
            None
        };

        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::with_capacity(512);
            let mut saw_error = false;
            while let Ok(n) = read_capped_line(&mut reader, &mut buf) {
                if n == 0 {
                    break;
                }
                if let Ok(line) = std::str::from_utf8(&buf) {
                    if let Some(kind) = parse_voice_line(line) {
                        if matches!(kind, VoiceEventKind::Error(_)) {
                            saw_error = true;
                        }
                        if !send_event(proxy.as_ref(), tx.as_ref(), VoiceEv { gen, kind }) {
                            return;
                        }
                    }
                }
            }
            if !saw_error {
                if let Some(err) = stderr {
                    let mut raw = Vec::new();
                    let _ = err.take(MAX_STDERR_BYTES as u64).read_to_end(&mut raw);
                    let msg = String::from_utf8_lossy(&raw).trim().to_string();
                    if !msg.is_empty() {
                        let first = msg.lines().next().unwrap_or(&msg).to_string();
                        let _ = send_event(proxy.as_ref(), tx.as_ref(), VoiceEv { gen, kind: VoiceEventKind::Error(first) });
                    }
                }
            }
            let _ = send_event(proxy.as_ref(), tx.as_ref(), VoiceEv { gen, kind: VoiceEventKind::Ended });
        });
        Ok(())
    }

    pub(crate) fn stop_voice(&mut self) {
        let (stdin, child) = self.ui.voice.take_handle();
        drop(stdin);
        if let Some(mut c) = child {
            thread::spawn(move || reap_child(&mut c));
        }
        self.dirty = true;
    }

    pub(crate) fn on_voice_event(&mut self, ev: VoiceEv) {
        if ev.gen != self.ui.voice.gen {
            return;
        }
        match ev.kind {
            VoiceEventKind::Status(phase) => {
                if phase != VoicePhase::Off {
                    self.ui.voice.phase = phase;
                    self.dirty = true;
                }
            }
            VoiceEventKind::Partial(raw) => self.apply_voice_text(&raw, false),
            VoiceEventKind::Final(raw) => self.apply_voice_text(&raw, true),
            VoiceEventKind::Command(cmd) => self.apply_voice_command(cmd),
            VoiceEventKind::Error(msg) => {
                self.stop_voice();
                self.ui.flash = Some(format!("Voice: {msg}"));
                self.dirty = true;
            }
            VoiceEventKind::Ended => {
                if self.ui.voice.is_active() {
                    self.stop_voice();
                }
            }
        }
    }

    fn apply_voice_command(&mut self, cmd: VoiceCommand) {
        if self.read_only_by().is_some() || !self.edits_a_line() {
            return;
        }
        match cmd {
            VoiceCommand::Send => {
                self.voice_clear_span();
                if !self.ed.text().trim().is_empty() {
                    self.send_draft();
                }
            }
            VoiceCommand::Clear => {
                self.ed.clear();
                self.voice_clear_span();
                emit_ime("text", self.ed.text());
                self.dirty = true;
            }
            VoiceCommand::Undo => {
                self.ed.undo();
                self.voice_clear_span();
                emit_ime("text", self.ed.text());
                self.dirty = true;
            }
        }
    }

    fn apply_voice_text(&mut self, raw: &str, is_final: bool) {
        if self.read_only_by().is_some() || !self.edits_a_line() {
            if is_final {
                self.ui.voice.clear_span();
            }
            return;
        }
        let target = self.prompt_target_id();
        let active_span = if self.ui.voice.span_target.as_deref() == Some(target.as_str()) {
            self.ui.voice.span.and_then(|s| clamped_span(self.ed.text(), s))
        } else {
            None
        };
        let (from, to) = match active_span {
            Some(s) => s,
            None => {
                let at = self.ed.cursor().min(self.ed.text().len());
                let safe = if self.ed.text().is_char_boundary(at) { at } else { self.ed.text().len() };
                (safe, safe)
            }
        };
        let clean = clean_utterance(raw);
        let insert = if !clean.is_empty() && needs_space_before(self.ed.text(), from, &clean) {
            format!(" {clean}")
        } else {
            clean
        };
        if insert.is_empty() && from == to {
            if is_final {
                self.ui.voice.clear_span();
            }
            return;
        }
        if self.ed.replace_span(from, to, &insert) {
            let end = from + insert.len();
            if !insert.trim().is_empty() {
                self.ui.voice.mark_draft(&target);
            }
            if is_final {
                self.ui.voice.clear_span();
            } else {
                self.ui.voice.span = Some((from, end));
                self.ui.voice.span_target = Some(target);
            }
            emit_ime("text", self.ed.text());
            self.dirty = true;
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/voice_tests.rs"]
mod tests;
