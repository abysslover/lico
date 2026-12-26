//! Admin GUI modal for the generic Sandbox Runner (`M29-P04`, `SBX-05`).
//! Opens from `More -> Tools -> Sandbox Runner...`, drives socket-only `sandbox.*` ops asynchronously,
//! enforces explicit confirmation before `sandbox.put` / `sandbox.pull` and `sandbox.clean`,
//! and launches interactive TUI sessions in a Terminal tab via `sandbox.tui_cmd`.

use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::approval_modal::{darken_region, draw_centered_btn, ALLOW_LIVE, DIVIDER, MODAL_BG, READ_LIVE, SHADOW_BG};
use super::controls::{self, Action, Rect};
use super::events::{key_letter, key_letter_cased};
use super::jobs::AsyncJob;
use super::sandbox_rows::{self as rows, Mode, PendingAction, PromptKind, SandboxGeom, TransferKind, LIST_ROWS};
pub(crate) use super::sandbox_rows::SandboxUi;
use super::ui::rect;
use super::{clean, App};

const BORDER: u32 = 0xFF4A_D6A8;
const HEADER_BG: u32 = 0xFF14_2B26;
const SELECTED_BG: u32 = 0xFF1E_3B34;
const WARN_BG: u32 = 0xFF9E_3636;

const ACT_NEW: u8 = 1;
const ACT_PUSH: u8 = 2;
const ACT_RUN: u8 = 3;
const ACT_INSPECT: u8 = 4;
const ACT_TUI: u8 = 5;
const ACT_PULL: u8 = 6;
const ACT_CLEAN: u8 = 7;
const ACT_REFRESH: u8 = 8;
const ACT_NET: u8 = 9;
const ACT_CLOSE: u8 = 10;
const ACT_CONFIRM: u8 = 11;
const ACT_CANCEL: u8 = 12;

fn r_json(r: &Option<Rect>) -> Value {
    r.map_or(Value::Null, |r| json!(r))
}

impl App {
    pub(crate) fn sandbox_open(&mut self) {
        let mut s = SandboxUi::new();
        s.busy_op = Some("profiles");
        self.ui.sandbox = Some(s);
        self.spawn_sandbox("profiles", json!({"op": "sandbox.profiles"}), 10);
        self.dirty = true;
    }

    fn sandbox_close(&mut self) {
        self.ui.sandbox = None;
        let ours = |a: &Action| matches!(a, Action::ModalBackdrop | Action::SandboxAct(_) | Action::SandboxPick(_));
        self.ui.controls.hits.retain(|h| !ours(&h.action));
        self.dirty = true;
    }

    pub(crate) fn sandbox_text_mode(&self) -> bool {
        matches!(self.ui.sandbox.as_ref().map(|s| &s.mode), Some(Mode::Prompt(_)))
    }

    pub(crate) fn sandbox_put_text(&mut self, text: &str) -> bool {
        let Some(s) = self.ui.sandbox.as_mut() else { return false };
        let Mode::Prompt(kind) = s.mode else { return false };
        let cap = kind.max_chars();
        let mut added = false;
        for c in text.chars() {
            if !c.is_control() && !lico_util::shape::dropped(c as u32) && s.draft.chars().count() < cap {
                s.draft.push(c);
                added = true;
            }
        }
        if added {
            s.error = None;
            self.dirty = true;
        }
        true
    }

    pub(crate) fn sandbox_paste(&mut self, result: &Result<String, &'static str>) -> bool {
        if !self.sandbox_text_mode() {
            return false;
        }
        match result {
            Ok(text) => {
                let line: String = text.split(['\n', '\r']).next().unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if line.is_empty() {
                    if let Some(s) = self.ui.sandbox.as_mut() {
                        s.error = Some("Nothing to paste.".to_string());
                    }
                } else {
                    self.sandbox_put_text(&line);
                }
            }
            Err("too_large") => {
                if let Some(s) = self.ui.sandbox.as_mut() {
                    s.error = Some("Paste refused: more than 8 KiB.".to_string());
                }
            }
            Err(_) => {
                if let Some(s) = self.ui.sandbox.as_mut() {
                    s.error = Some("Nothing to paste.".to_string());
                }
            }
        }
        self.dirty = true;
        true
    }

    fn spawn_sandbox(&mut self, op: &'static str, request: Value, seconds: u64) {
        if let Some(s) = self.ui.sandbox.as_mut() {
            s.busy_op = Some(op);
            s.error = None;
            s.status = match op {
                "profiles" => "Loading sandbox profiles...".to_string(),
                "list" => "Refreshing job list...".to_string(),
                "new" => "Creating sandbox job...".to_string(),
                "put" => "Copying input into sandbox job...".to_string(),
                "run" => "Running sandbox task...".to_string(),
                "inspect" => "Inspecting sandbox job...".to_string(),
                "pull" => "Pulling sandbox outbox...".to_string(),
                "clean" => "Cleaning sandbox job...".to_string(),
                "tui_cmd" => "Opening sandbox TUI terminal...".to_string(),
                _ => "Working...".to_string(),
            };
        }
        let req_id = self.spawn_host_call(request, seconds, move |req_id| AsyncJob::Sandbox { req_id, op });
        if let Some(s) = self.ui.sandbox.as_mut() {
            s.req = req_id;
        }
        self.dirty = true;
    }

    fn sandbox_run_pending(&mut self, act: PendingAction) {
        match act {
            PendingAction::New { profile, job, net } => self.spawn_sandbox("new", json!({"op": "sandbox.new", "profile": profile, "job": job, "net": net}), 30),
            PendingAction::Push { profile, job, src } => self.spawn_sandbox("put", json!({"op": "sandbox.put", "profile": profile, "job": job, "src": src}), 60),
            PendingAction::Run { profile, job, net, prompt } => {
                self.spawn_sandbox("run", json!({"op": "sandbox.run", "profile": profile, "job": job, "net": net, "timeout_secs": 60, "prompt": prompt}), 70)
            }
            PendingAction::Pull { profile, job, dest } => self.spawn_sandbox("pull", json!({"op": "sandbox.pull", "profile": profile, "job": job, "dest": dest}), 60),
            PendingAction::Clean { profile, job } => self.spawn_sandbox("clean", json!({"op": "sandbox.clean", "profile": profile, "job": job, "all": true}), 30),
        }
    }

    fn sandbox_fetch_list(&mut self) {
        let Some(prof) = self.ui.sandbox.as_ref().and_then(|s| s.profile().map(|p| p.id.clone())) else { return };
        self.spawn_sandbox("list", json!({"op": "sandbox.list", "profile": prof}), 30);
    }

    fn sandbox_inspect(&mut self) {
        let Some((prof, job)) = self.ui.sandbox.as_ref().and_then(|s| Some((s.profile()?.id.clone(), s.selected_job()?.job_id.clone()))) else {
            if let Some(s) = self.ui.sandbox.as_mut() {
                s.error = Some("Select a job first.".to_string());
            }
            return;
        };
        self.spawn_sandbox("inspect", json!({"op": "sandbox.inspect", "profile": prof, "job": job}), 30);
    }

    fn sandbox_open_tui(&mut self) {
        let Some((prof, job, net)) = self.ui.sandbox.as_ref().and_then(|s| Some((s.profile()?.id.clone(), s.selected_job()?.job_id.clone(), s.net.clone()))) else {
            if let Some(s) = self.ui.sandbox.as_mut() {
                s.error = Some("Select a job first.".to_string());
            }
            return;
        };
        self.spawn_sandbox("tui_cmd", json!({"op": "sandbox.tui_cmd", "profile": prof, "job": job, "mode": "tui", "net": net}), 10);
    }

    pub(crate) fn on_sandbox_async(&mut self, req_id: u64, op: &'static str, reply: Value) {
        let has_proxy = self.ui.proxy.is_some();
        let Some(s) = self.ui.sandbox.as_mut() else { return };
        if has_proxy && s.req != 0 && s.req != req_id {
            return;
        }
        s.busy_op = None;
        if reply["ok"] != json!(1) {
            let code = reply["error"].as_str().unwrap_or("unknown");
            s.error = Some(rows::error_text(code));
            s.status = format!("Sandbox operation '{op}' failed.");
            self.dirty = true;
            return;
        }
        let code = reply["exit_code"].as_i64().unwrap_or(0);
        let preview = rows::output_preview(reply["stdout"].as_str().unwrap_or(""), reply["stderr"].as_str().unwrap_or(""), 6);
        match op {
            "profiles" => {
                s.profiles = rows::parse_profiles(&reply);
                s.prof_idx = 0;
                if let Some(p) = s.profiles.first() {
                    s.net = p.default_net.clone();
                    s.status = format!("Loaded profile '{}'.", p.label);
                    self.sandbox_fetch_list();
                    return;
                }
                s.jobs.clear();
                s.status = "No sandbox profiles configured in <state_dir>/sandboxes.json.".to_string();
            }
            "list" => {
                if code != 0 {
                    s.output = preview;
                    s.error = Some(format!("list exited with status {code}."));
                } else {
                    s.jobs = rows::parse_jobs(&reply);
                    if let Some(target) = s.pending_select.take() {
                        if let Some(idx) = s.jobs.iter().position(|j| j.job_id == target) {
                            s.sel = idx;
                        }
                    }
                    s.clamp_scroll();
                    s.status = format!("{} job(s) in profile.", s.jobs.len());
                }
            }
            "new" => {
                s.output = preview;
                if code != 0 {
                    s.error = Some(format!("new exited with status {code}."));
                } else {
                    s.status = format!("Created job '{}'.", reply["job"].as_str().unwrap_or(""));
                    self.sandbox_fetch_list();
                    return;
                }
            }
            "put" | "run" | "pull" => {
                s.output = preview;
                if code != 0 {
                    s.error = Some(format!("{op} exited with status {code}."));
                } else {
                    s.status = format!("Completed {op} for job '{}'.", reply["job"].as_str().unwrap_or(""));
                }
            }
            "inspect" => {
                s.output = preview;
                if code != 0 {
                    s.error = Some(format!("inspect exited with status {code}."));
                } else {
                    s.inspect = rows::parse_inspect(&reply);
                    s.status = format!("Inspected job '{}'.", reply["job"].as_str().unwrap_or(""));
                }
            }
            "clean" => {
                s.output = preview;
                if code != 0 {
                    s.error = Some(format!("clean exited with status {code}."));
                } else {
                    s.inspect = None;
                    s.status = format!("Cleaned job '{}'.", reply["job"].as_str().unwrap_or(""));
                    self.sandbox_fetch_list();
                    return;
                }
            }
            "tui_cmd" => {
                let command = reply["command"].as_str().unwrap_or("").to_string();
                if command.is_empty() {
                    s.error = Some("Host returned an empty sandbox TUI command.".to_string());
                } else {
                    self.sandbox_close();
                    let cwd = self.terminal_start_dir();
                    self.terminal_open_and_run(cwd, command);
                    return;
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn sandbox_prompt_start(&mut self, kind: PromptKind) {
        let start_dir = self.terminal_start_dir();
        let Some(s) = self.ui.sandbox.as_mut() else { return };
        if s.busy_op.is_some() {
            return;
        }
        if kind != PromptKind::NewJob && s.selected_job().is_none() {
            s.error = Some("Select or create a job first.".to_string());
            self.dirty = true;
            return;
        }
        if s.profile().is_none() {
            s.error = Some("No sandbox profile configured.".to_string());
            self.dirty = true;
            return;
        }
        let initial = match kind {
            PromptKind::NewJob => s.profile().map(|p| p.default_job.clone()).filter(|j| !j.is_empty()).unwrap_or_default(),
            PromptKind::PullDest => s.selected_job().map(|j| rows::default_pull_dir(&start_dir, &j.job_id)).unwrap_or_default(),
            _ => String::new(),
        };
        s.begin_prompt(kind, initial);
        self.dirty = true;
    }

    fn sandbox_act(&mut self, code: u8) {
        let busy = self.ui.sandbox.as_ref().is_some_and(|s| s.busy_op.is_some());
        match code {
            ACT_CLOSE => self.sandbox_close(),
            ACT_CANCEL => {
                if let Some(s) = self.ui.sandbox.as_mut() {
                    s.mode = Mode::Browse;
                    s.draft.clear();
                    s.error = None;
                }
            }
            ACT_CONFIRM => {
                let start_dir = self.terminal_start_dir();
                let next = match self.ui.sandbox.as_mut() {
                    Some(s) if matches!(s.mode, Mode::Prompt(_)) => s.submit_prompt(&start_dir),
                    Some(s) if matches!(s.mode, Mode::ConfirmTransfer { .. } | Mode::ConfirmClean { .. }) => s.take_confirmed(),
                    _ => None,
                };
                if let Some(act) = next {
                    self.sandbox_run_pending(act);
                }
            }
            _ if busy => {}
            ACT_REFRESH => self.sandbox_fetch_list(),
            ACT_NET => {
                if let Some(s) = self.ui.sandbox.as_mut() {
                    s.net = rows::next_net(&s.net).to_string();
                }
            }
            ACT_NEW => self.sandbox_prompt_start(PromptKind::NewJob),
            ACT_PUSH => self.sandbox_prompt_start(PromptKind::PushPath),
            ACT_RUN => self.sandbox_prompt_start(PromptKind::RunPrompt),
            ACT_INSPECT => self.sandbox_inspect(),
            ACT_TUI => self.sandbox_open_tui(),
            ACT_PULL => self.sandbox_prompt_start(PromptKind::PullDest),
            ACT_CLEAN => {
                if let Some(s) = self.ui.sandbox.as_mut() {
                    if let Some(job) = s.selected_job().map(|j| j.job_id.clone()) {
                        s.error = None;
                        s.mode = Mode::ConfirmClean { job };
                    } else {
                        s.error = Some("Select a job first.".to_string());
                    }
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    pub(crate) fn sandbox_key(&mut self, event: &KeyEvent) -> bool {
        let Some(mode) = self.ui.sandbox.as_ref().map(|s| s.mode.clone()) else { return false };
        let (ctrl, shift, alt) = (self.ui.mods.control_key(), self.ui.mods.shift_key(), self.ui.mods.alt_key());
        let letter = key_letter(event);
        if ctrl && !alt && letter == Some('q') {
            return false;
        }
        match mode {
            Mode::Prompt(_) => match &event.logical_key {
                Key::Named(NamedKey::Escape) if !event.repeat => self.sandbox_act(ACT_CANCEL),
                Key::Named(NamedKey::Enter) if !event.repeat => self.sandbox_act(ACT_CONFIRM),
                Key::Named(NamedKey::Backspace) => {
                    if let Some(s) = self.ui.sandbox.as_mut() {
                        s.draft.pop();
                        s.error = None;
                    }
                    self.dirty = true;
                }
                _ if ctrl && !shift && !alt && letter == Some('u') => {
                    if let Some(s) = self.ui.sandbox.as_mut() {
                        s.draft.clear();
                        s.error = None;
                    }
                    self.dirty = true;
                }
                _ if ctrl && !alt && letter == Some('v') => {
                    if !event.repeat {
                        self.start_paste(b"CLIPBOARD");
                    }
                }
                Key::Named(NamedKey::Insert) if shift && !ctrl => {
                    if !event.repeat {
                        self.start_paste(b"PRIMARY");
                    }
                }
                _ if !ctrl && !alt => {
                    let typed = event.text.as_deref().filter(|t| !t.is_empty()).map(str::to_string).or_else(|| match &event.logical_key {
                        Key::Character(c) => Some(c.to_string()),
                        Key::Named(NamedKey::Space) => Some(" ".to_string()),
                        _ => key_letter_cased(event, shift).map(|c| c.to_string()),
                    });
                    if let Some(t) = typed {
                        self.sandbox_put_text(&t);
                    }
                }
                _ => {}
            },
            Mode::ConfirmTransfer { .. } | Mode::ConfirmClean { .. } => {
                if !event.repeat {
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => self.sandbox_act(ACT_CANCEL),
                        Key::Named(NamedKey::Enter) => self.sandbox_act(ACT_CONFIRM),
                        _ if !ctrl && !alt && letter == Some('n') => self.sandbox_act(ACT_CANCEL),
                        _ if !ctrl && !alt && letter == Some('y') => self.sandbox_act(ACT_CONFIRM),
                        _ => {}
                    }
                }
            }
            Mode::Browse => {
                if ctrl || alt {
                    return true;
                }
                match &event.logical_key {
                    Key::Named(NamedKey::Escape) if !event.repeat => self.sandbox_act(ACT_CLOSE),
                    Key::Named(NamedKey::ArrowUp) => {
                        if let Some(s) = self.ui.sandbox.as_mut() {
                            s.sel = s.sel.saturating_sub(1);
                            s.clamp_scroll();
                        }
                        self.dirty = true;
                    }
                    Key::Named(NamedKey::ArrowDown) => {
                        if let Some(s) = self.ui.sandbox.as_mut() {
                            s.sel = (s.sel + 1).min(s.jobs.len().saturating_sub(1));
                            s.clamp_scroll();
                        }
                        self.dirty = true;
                    }
                    Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) if !event.repeat => {
                        let next = matches!(&event.logical_key, Key::Named(NamedKey::ArrowRight));
                        let changed = if let Some(s) = self.ui.sandbox.as_mut() {
                            if s.profiles.len() > 1 && s.busy_op.is_none() {
                                let n = s.profiles.len();
                                s.prof_idx = if next { (s.prof_idx + 1) % n } else { (s.prof_idx + n - 1) % n };
                                s.net = s.profiles[s.prof_idx].default_net.clone();
                                s.inspect = None;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if changed {
                            self.sandbox_fetch_list();
                        }
                    }
                    Key::Named(NamedKey::Enter) if !event.repeat => self.sandbox_act(ACT_INSPECT),
                    _ if !event.repeat => match letter {
                        Some('r') => self.sandbox_act(ACT_REFRESH),
                        Some('m') => self.sandbox_act(ACT_NET),
                        Some('n') => self.sandbox_act(ACT_NEW),
                        Some('u') => self.sandbox_act(ACT_PUSH),
                        Some('x') => self.sandbox_act(ACT_RUN),
                        Some('i') => self.sandbox_act(ACT_INSPECT),
                        Some('t') => self.sandbox_act(ACT_TUI),
                        Some('p') => self.sandbox_act(ACT_PULL),
                        Some('c') => self.sandbox_act(ACT_CLEAN),
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        true
    }

    pub(crate) fn sandbox_click(&mut self, action: &Action) -> bool {
        match action {
            Action::SandboxPick(i) => {
                if let Some(s) = self.ui.sandbox.as_mut() {
                    if *i < s.jobs.len() {
                        s.sel = *i;
                        s.clamp_scroll();
                    }
                }
                self.dirty = true;
                true
            }
            Action::SandboxAct(code) => {
                self.sandbox_act(*code);
                true
            }
            _ => false,
        }
    }

    pub(super) fn sandbox_json(&self) -> Value {
        let Some(s) = &self.ui.sandbox else { return Value::Null };
        let confirm = match &s.mode {
            Mode::ConfirmTransfer { kind, job, path } => json!({"kind": if *kind == TransferKind::Push { "push" } else { "pull" }, "job": job, "path": path}),
            Mode::ConfirmClean { job } => json!({"kind": "clean", "job": job}),
            _ => Value::Null,
        };
        json!({
            "open": true,
            "mode": s.mode.tag(),
            "busy": s.busy_op.is_some(),
            "busy_op": s.busy_op,
            "profile": s.profile().map(|p| p.id.clone()),
            "profiles": s.profiles.iter().map(|p| json!({"id": p.id, "label": p.label, "default_net": p.default_net, "default_job": p.default_job})).collect::<Vec<_>>(),
            "net": s.net,
            "jobs": s.jobs.iter().map(|j| json!({"job_id": j.job_id, "tier": j.tier, "net": j.net, "outbox": j.outbox, "path": j.path})).collect::<Vec<_>>(),
            "selected": (!s.jobs.is_empty()).then_some(s.sel),
            "selected_job": s.selected_job().map(|j| j.job_id.clone()),
            "draft": s.draft,
            "confirm": confirm,
            "inspect": rows::inspect_json(s.inspect.as_ref()),
            "status": s.status,
            "error": s.error,
            "output": s.output,
            "rects": {
                "new": r_json(&s.geom.new), "push": r_json(&s.geom.push), "run": r_json(&s.geom.run),
                "inspect": r_json(&s.geom.inspect), "tui": r_json(&s.geom.tui), "pull": r_json(&s.geom.pull),
                "clean": r_json(&s.geom.clean), "refresh": r_json(&s.geom.refresh), "net": r_json(&s.geom.net),
                "close": r_json(&s.geom.close), "confirm": r_json(&s.geom.confirm), "cancel": r_json(&s.geom.cancel),
                "jobs": s.geom.jobs.iter().map(|(i, r)| json!({"index": i, "rect": r})).collect::<Vec<_>>(),
            },
        })
    }

    pub(crate) fn draw_sandbox_modal(&mut self, buf: &mut [u32], size: (usize, usize), ys: [f32; 3]) {
        let Some(s_ref) = self.ui.sandbox.as_ref() else { return };
        let (width, height) = size;
        let [top, chat_top, hint_y] = ys;
        let scale = self.ui.scale.max(1.0);
        let lh = (self.line_h() * scale).floor().max(18.0);
        let char_w = self.char_w() * scale;
        darken_region(buf, width, height, 0, top.floor().max(0.0) as usize, width, hint_y.floor().max(0.0) as usize, 102);

        let modal_w = (820.0 * scale).min(width as f32 - (32.0 * scale).floor()).max(360.0 * scale).floor();
        let pad = (18.0 * scale).floor();
        let cols = (((modal_w - 2.0 * pad).max(160.0 * scale)) / char_w).max(24.0) as usize;

        let prof_label = s_ref.profile().map_or_else(|| "none".to_string(), |p| format!("{} ({})", p.label, p.id));
        let net = s_ref.net.clone();
        let title = clean(&format!("Sandbox Runner | {prof_label} | net: {net}"));
        let status_line = s_ref.error.as_deref().unwrap_or(&s_ref.status).to_string();
        let is_err = s_ref.error.is_some();
        let mode = s_ref.mode.clone();
        let draft = s_ref.draft.clone();
        let busy = s_ref.busy_op.is_some();
        let sel = s_ref.sel;
        let scroll = s_ref.scroll;
        let jobs = s_ref.jobs.clone();
        let cur_job = s_ref.selected_job().map(|j| j.job_id.clone()).unwrap_or_default();

        let detail_lines: Vec<String> = match &mode {
            Mode::Prompt(kind) => vec![clean(&kind.heading(&cur_job)), clean(&format!("> {draft}|"))],
            Mode::ConfirmTransfer { kind, job, path } => {
                let verb = if *kind == TransferKind::Push { "PUSH input from host into sandbox inbox" } else { "PULL sandbox outbox to host directory" };
                let mut v = vec![format!("Confirm {verb} (SBX-05):"), format!("Job: {job}")];
                v.extend(controls::wrap_cols(&clean(&format!("Path: {path}")), cols));
                v.push("Press Y / Enter / Confirm to run transfer, or N / Esc / Cancel.".to_string());
                v
            }
            Mode::ConfirmClean { job } => vec![format!("Confirm CLEAN (--all) for job '{job}'?"), "Removes sandbox job directory and artifacts. Press Confirm or Cancel.".to_string()],
            Mode::Browse => {
                if let Some(ins) = &s_ref.inspect {
                    rows::inspect_lines(ins, cols).into_iter().take(6).collect()
                } else if !s_ref.output.is_empty() {
                    s_ref.output.lines().take(5).map(clean).collect()
                } else {
                    vec!["Select a job or press New (N). Use Inspect (I), Open TUI (T), Push (U), Pull (P).".to_string()]
                }
            }
        };

        let status_wrapped: Vec<String> = controls::wrap_cols(&lico_gui_primitives::lang::say(&clean(&status_line)), cols).into_iter().take(2).collect();
        let shown_jobs = jobs.len().saturating_sub(scroll).min(LIST_ROWS).max(1);
        let (header_h, btn_h, gap) = ((lh + 12.0 * scale).floor(), (lh + 8.0 * scale).floor(), (10.0 * scale).floor());
        let footer_rows = if matches!(mode, Mode::Browse) { 2.0 } else { 1.0 };
        let modal_h = header_h + gap + (status_wrapped.len() + shown_jobs + detail_lines.len().max(2) + 2) as f32 * lh + gap * 3.0 + footer_rows * btn_h + (20.0 * scale).floor();
        let x0 = (((width as f32) - modal_w) * 0.5).floor().max(8.0);
        let x1 = (x0 + modal_w).min(width as f32 - 4.0).floor();
        let (ay0, ay1) = (top.floor(), hint_y.floor());
        let y0 = (ay0 + ((ay1 - ay0 - modal_h) * 0.35).floor()).max(ay0 + 4.0);
        let y1 = (y0 + modal_h).min(ay1 - 2.0).floor();
        let (mw, mh) = ((x1 - x0) as i32, (y1 - y0) as i32);
        let sh = (6.0 * scale).floor() as i32;
        rect(buf, width, height, x0 as i32 + sh, y0 as i32 + sh, mw, mh, SHADOW_BG);
        rect(buf, width, height, x0 as i32, y0 as i32, mw, mh, MODAL_BG);
        rect(buf, width, height, x0 as i32, y0 as i32, mw, header_h as i32, HEADER_BG);
        let bw = (2.0 * scale).round().max(2.0) as i32;
        for (bx, by, w, h) in [(x0 as i32, y0 as i32, mw, bw), (x0 as i32, y1 as i32 - bw, mw, bw), (x0 as i32, y0 as i32, bw, mh), (x1 as i32 - bw, y0 as i32, bw, mh)] {
            rect(buf, width, height, bx, by, w, h, BORDER);
        }

        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        controls.target([0.0, chat_top.min(top), width as f32, hint_y], Action::ModalBackdrop);
        controls.target([x0, y0, x1, y1], Action::ModalBackdrop);

        let (ink, muted, accent, err_ink) = (Color::rgb(0xEE, 0xF2, 0xF8), Color::rgb(0x98, 0xAC, 0xC2), Color::rgb(0x6E, 0xE8, 0xC0), Color::rgb(0xFF, 0x9C, 0x9C));
        let on = Color::rgb(0xF4, 0xF7, 0xFB);
        let clip = (x1 - pad) as i32;
        controls.text(fs, swash, buf, width, height, x0 + pad, (y0 + ((header_h - lh) * 0.5).floor()).max(y0), clip, &title, accent);

        let mut y = (y0 + header_h + gap).floor();
        for line in &status_wrapped {
            controls.text(fs, swash, buf, width, height, x0 + pad, y, clip, line, if is_err { err_ink } else { ink });
            y += lh;
        }
        y += gap * 0.5;

        let mut geom = SandboxGeom::default();
        if jobs.is_empty() {
            controls.text(fs, swash, buf, width, height, x0 + pad, y, clip, "(no sandbox jobs listed)", muted);
            y += lh;
        } else {
            for (idx, job) in jobs.iter().enumerate().skip(scroll).take(LIST_ROWS) {
                let r = [x0 + pad, y, x1 - pad, y + lh];
                if idx == sel {
                    rect(buf, width, height, r[0] as i32, r[1] as i32, (r[2] - r[0]) as i32, (r[3] - r[1]) as i32, SELECTED_BG);
                }
                controls.text(fs, swash, buf, width, height, x0 + pad, y, clip, &rows::job_row_line(job, cols), if idx == sel { accent } else { ink });
                controls.target(r, Action::SandboxPick(idx));
                geom.jobs.push((idx, r));
                y += lh;
            }
        }

        y += gap * 0.5;
        rect(buf, width, height, (x0 + pad) as i32, y as i32, (modal_w - 2.0 * pad) as i32, 1, DIVIDER);
        y += gap * 0.5;
        for line in &detail_lines {
            controls.text(fs, swash, buf, width, height, x0 + pad, y, clip, line, if matches!(mode, Mode::Browse) { muted } else { ink });
            y += lh;
        }

        let g = (8.0 * scale).floor();
        let btn_color = |active: bool, base: u32| if !active { 0xFF24_2C38 } else { base };
        let bottom = y1 - (14.0 * scale).floor();
        if matches!(mode, Mode::Browse) {
            let row2_y = (bottom - btn_h).floor();
            let row1_y = (row2_y - g - btn_h).floor();
            rect(buf, width, height, (x0 + pad) as i32, (row1_y - (6.0 * scale).floor()) as i32, (modal_w - 2.0 * pad) as i32, 1, DIVIDER);
            let w6 = ((modal_w - 2.0 * pad - 5.0 * g) / 6.0).floor();
            let row1 = [(ACT_NEW, "New", ALLOW_LIVE, &mut geom.new), (ACT_PUSH, "Push", READ_LIVE, &mut geom.push), (ACT_RUN, "Run", ALLOW_LIVE, &mut geom.run), (ACT_INSPECT, "Inspect", READ_LIVE, &mut geom.inspect), (ACT_TUI, "Open TUI", ALLOW_LIVE, &mut geom.tui), (ACT_PULL, "Pull", READ_LIVE, &mut geom.pull)];
            for (i, (act, label, fill, slot)) in row1.into_iter().enumerate() {
                let bx = (x0 + pad + i as f32 * (w6 + g)).floor();
                let r = [bx, row1_y, bx + w6, row1_y + btn_h];
                draw_centered_btn(controls, fs, swash, buf, width, height, r, label, btn_color(!busy, fill), on, lh, scale, Action::SandboxAct(act));
                *slot = Some(r);
            }
            let w4 = ((modal_w - 2.0 * pad - 3.0 * g) / 4.0).floor();
            let net_lbl = format!("Net: {net}");
            let row2 = [(ACT_NET, net_lbl.as_str(), READ_LIVE, &mut geom.net), (ACT_REFRESH, "Refresh", READ_LIVE, &mut geom.refresh), (ACT_CLEAN, "Clean", WARN_BG, &mut geom.clean), (ACT_CLOSE, "Close", READ_LIVE, &mut geom.close)];
            for (i, (act, label, fill, slot)) in row2.into_iter().enumerate() {
                let bx = (x0 + pad + i as f32 * (w4 + g)).floor();
                let r = [bx, row2_y, bx + w4, row2_y + btn_h];
                draw_centered_btn(controls, fs, swash, buf, width, height, r, label, btn_color(!busy || act == ACT_CLOSE, fill), on, lh, scale, Action::SandboxAct(act));
                *slot = Some(r);
            }
        } else {
            let by = (bottom - btn_h).floor();
            rect(buf, width, height, (x0 + pad) as i32, (by - (6.0 * scale).floor()) as i32, (modal_w - 2.0 * pad) as i32, 1, DIVIDER);
            let bw_btn = (140.0 * scale).floor();
            let cancel_r = [(x1 - pad - bw_btn).floor(), by, (x1 - pad).floor(), by + btn_h];
            let confirm_r = [cancel_r[0] - g - bw_btn, by, cancel_r[0] - g, by + btn_h];
            let cfill = if matches!(mode, Mode::ConfirmClean { .. }) { WARN_BG } else { ALLOW_LIVE };
            draw_centered_btn(controls, fs, swash, buf, width, height, confirm_r, "Confirm", cfill, on, lh, scale, Action::SandboxAct(ACT_CONFIRM));
            draw_centered_btn(controls, fs, swash, buf, width, height, cancel_r, "Cancel", READ_LIVE, on, lh, scale, Action::SandboxAct(ACT_CANCEL));
            geom.confirm = Some(confirm_r);
            geom.cancel = Some(cancel_r);
        }
        if let Some(s) = self.ui.sandbox.as_mut() {
            s.geom = geom;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::scroll_oracle::app as window;
    use super::rows::{JobRow, ProfileRow};
    use super::*;

    #[test]
    fn sbx05_push_and_pull_require_confirm_and_cancel_drops_transfer() {
        let mut a = window(1.0, false);
        let mut s = SandboxUi::new();
        s.profiles.push(ProfileRow { id: "box".into(), label: "Box".into(), default_net: "off".into(), default_job: "j1".into() });
        s.jobs.push(JobRow { job_id: "j1".into(), tier: "hdd".into(), net: "off".into(), outbox: 1, path: "/tmp/j1".into() });
        a.ui.sandbox = Some(s);

        a.sandbox_act(ACT_PUSH);
        assert!(matches!(a.ui.sandbox.as_ref().unwrap().mode, Mode::Prompt(PromptKind::PushPath)));
        assert!(a.sandbox_put_text("/tmp/input.txt"));
        a.sandbox_act(ACT_CONFIRM);
        assert_eq!(a.ui.sandbox.as_ref().unwrap().mode, Mode::ConfirmTransfer { kind: TransferKind::Push, job: "j1".into(), path: "/tmp/input.txt".into() });
        assert!(a.ui.sandbox.as_ref().unwrap().busy_op.is_none(), "confirm step does not run host call before user approves");
        a.sandbox_act(ACT_CANCEL);
        assert_eq!(a.ui.sandbox.as_ref().unwrap().mode, Mode::Browse);

        a.sandbox_act(ACT_PULL);
        assert!(matches!(a.ui.sandbox.as_ref().unwrap().mode, Mode::Prompt(PromptKind::PullDest)));
        assert!(a.sandbox_text_mode());
        let json_dump = a.sandbox_json();
        assert_eq!(json_dump["open"], json!(true));
        assert_eq!(json_dump["mode"], json!("prompt:pull"));
    }

    #[test]
    fn async_transitions_load_profiles_jobs_inspect_and_launch_tui() {
        let mut a = window(1.0, false);
        a.ui.sandbox = Some(SandboxUi::new());
        a.on_sandbox_async(1, "profiles", json!({"ok": 1, "profiles": [{"id": "box", "label": "Box", "default_net": "off", "default_job": "demo"}]}));
        a.on_sandbox_async(2, "list", json!({"ok": 1, "exit_code": 0, "stdout": "", "stderr": "", "jobs": [{"job_id": "demo", "tier": "hdd", "net": "off", "outbox": 1, "path": "/tmp/demo"}]}));
        a.on_sandbox_async(3, "inspect", json!({"ok": 1, "exit_code": 0, "stdout": "", "stderr": "", "inspect": {"job": "demo", "inbox": [], "work": [], "outbox": ["out.txt"], "summary": [], "egress_lines": [], "egress": {"total": 2, "allow": 1, "deny": 1}, "verified": true, "verify_note": "ok"}}));
        let dump = a.sandbox_json();
        assert_eq!(dump["selected_job"], json!("demo"));
        assert_eq!(dump["inspect"]["verified"], json!(true));
        a.on_sandbox_async(4, "tui_cmd", json!({"ok": 1, "command": "'/bin/echo' 'hi'"}));
        assert!(a.ui.sandbox.is_none(), "launching TUI closes the modal cleanly");
    }
}
