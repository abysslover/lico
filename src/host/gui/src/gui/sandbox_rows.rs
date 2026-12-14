//! Pure data parsers and row formatters for the GUI Sandbox Runner (`M29-P04`, `SBX-05`).
//! Keeps JSON parsing, error-code translation, line clipping, and preview formatting testable without a display.

use serde_json::{json, Value};

use super::controls::{wrap_cols, Rect};
use super::sidebar_chats::chats_error_text;
use super::sidebar_render::clip_cols;

pub(crate) const LIST_ROWS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PromptKind {
    NewJob,
    PushPath,
    RunPrompt,
    PullDest,
}

impl PromptKind {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            PromptKind::NewJob => "prompt:new",
            PromptKind::PushPath => "prompt:push",
            PromptKind::RunPrompt => "prompt:run",
            PromptKind::PullDest => "prompt:pull",
        }
    }

    pub(crate) fn heading(self, job: &str) -> String {
        match self {
            PromptKind::NewJob => "New job ID (letters, digits, '.', '_', '-'):".to_string(),
            PromptKind::PushPath => format!("Push host file/dir into job '{job}' inbox (absolute path):"),
            PromptKind::RunPrompt => format!("Run headless prompt in job '{job}':"),
            PromptKind::PullDest => format!("Pull outbox from job '{job}' into destination directory:"),
        }
    }

    pub(crate) fn max_chars(self) -> usize {
        if self == PromptKind::NewJob { 64 } else { 4096 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TransferKind {
    Push,
    Pull,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Browse,
    Prompt(PromptKind),
    ConfirmTransfer { kind: TransferKind, job: String, path: String },
    ConfirmClean { job: String },
}

impl Mode {
    pub(crate) fn tag(&self) -> &'static str {
        match self {
            Mode::Browse => "browse",
            Mode::Prompt(k) => k.tag(),
            Mode::ConfirmTransfer { kind: TransferKind::Push, .. } => "confirm:push",
            Mode::ConfirmTransfer { kind: TransferKind::Pull, .. } => "confirm:pull",
            Mode::ConfirmClean { .. } => "confirm:clean",
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct SandboxGeom {
    pub new: Option<Rect>,
    pub push: Option<Rect>,
    pub run: Option<Rect>,
    pub inspect: Option<Rect>,
    pub tui: Option<Rect>,
    pub pull: Option<Rect>,
    pub clean: Option<Rect>,
    pub refresh: Option<Rect>,
    pub net: Option<Rect>,
    pub close: Option<Rect>,
    pub confirm: Option<Rect>,
    pub cancel: Option<Rect>,
    pub jobs: Vec<(usize, Rect)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PendingAction {
    New { profile: String, job: String, net: String },
    Push { profile: String, job: String, src: String },
    Run { profile: String, job: String, net: String, prompt: String },
    Pull { profile: String, job: String, dest: String },
    Clean { profile: String, job: String },
}

pub(crate) struct SandboxUi {
    pub profiles: Vec<ProfileRow>,
    pub prof_idx: usize,
    pub net: String,
    pub jobs: Vec<JobRow>,
    pub sel: usize,
    pub scroll: usize,
    pub pending_select: Option<String>,
    pub inspect: Option<InspectView>,
    pub mode: Mode,
    pub draft: String,
    pub status: String,
    pub error: Option<String>,
    pub output: String,
    pub busy_op: Option<&'static str>,
    pub req: u64,
    pub geom: SandboxGeom,
}

impl SandboxUi {
    pub(crate) fn new() -> Self {
        Self {
            profiles: Vec::new(),
            prof_idx: 0,
            net: "off".to_string(),
            jobs: Vec::new(),
            sel: 0,
            scroll: 0,
            pending_select: None,
            inspect: None,
            mode: Mode::Browse,
            draft: String::new(),
            status: "Loading sandbox profiles...".to_string(),
            error: None,
            output: String::new(),
            busy_op: None,
            req: 0,
            geom: SandboxGeom::default(),
        }
    }

    pub(crate) fn profile(&self) -> Option<&ProfileRow> {
        self.profiles.get(self.prof_idx)
    }

    pub(crate) fn selected_job(&self) -> Option<&JobRow> {
        self.jobs.get(self.sel)
    }

    pub(crate) fn clamp_scroll(&mut self) {
        if self.jobs.is_empty() {
            self.sel = 0;
            self.scroll = 0;
            return;
        }
        self.sel = self.sel.min(self.jobs.len() - 1);
        if self.sel < self.scroll {
            self.scroll = self.sel;
        } else if self.sel >= self.scroll + LIST_ROWS {
            self.scroll = self.sel + 1 - LIST_ROWS;
        }
    }

    pub(crate) fn begin_prompt(&mut self, kind: PromptKind, initial: String) {
        self.error = None;
        self.draft = initial;
        self.mode = Mode::Prompt(kind);
    }

    pub(crate) fn submit_prompt(&mut self, start_dir: &Option<String>) -> Option<PendingAction> {
        let Mode::Prompt(kind) = self.mode else { return None };
        let text = super::clean(self.draft.trim());
        match kind {
            PromptKind::NewJob => {
                if text.is_empty() {
                    self.error = Some("Enter a job ID.".to_string());
                    return None;
                }
                let prof_id = self.profile()?.id.clone();
                let net = self.net.clone();
                self.mode = Mode::Browse;
                self.draft.clear();
                self.pending_select = Some(text.clone());
                Some(PendingAction::New { profile: prof_id, job: text, net })
            }
            PromptKind::PushPath => {
                let job = self.selected_job()?.job_id.clone();
                if !text.starts_with('/') {
                    self.error = Some("Enter an absolute source path starting with '/'.".to_string());
                    return None;
                }
                self.error = None;
                self.draft.clear();
                self.mode = Mode::ConfirmTransfer { kind: TransferKind::Push, job, path: text };
                None
            }
            PromptKind::RunPrompt => {
                let job = self.selected_job()?.job_id.clone();
                if text.is_empty() {
                    self.error = Some("Enter a prompt to run inside the sandbox.".to_string());
                    return None;
                }
                let prof_id = self.profile()?.id.clone();
                let net = self.net.clone();
                self.mode = Mode::Browse;
                self.draft.clear();
                Some(PendingAction::Run { profile: prof_id, job, net, prompt: text })
            }
            PromptKind::PullDest => {
                let job = self.selected_job()?.job_id.clone();
                let dest = if text.is_empty() { default_pull_dir(start_dir, &job) } else { text };
                if !dest.starts_with('/') {
                    self.error = Some("Enter an absolute destination directory starting with '/'.".to_string());
                    return None;
                }
                self.error = None;
                self.draft.clear();
                self.mode = Mode::ConfirmTransfer { kind: TransferKind::Pull, job, path: dest };
                None
            }
        }
    }

    pub(crate) fn take_confirmed(&mut self) -> Option<PendingAction> {
        let prof_id = self.profile()?.id.clone();
        let mode = std::mem::replace(&mut self.mode, Mode::Browse);
        match mode {
            Mode::ConfirmTransfer { kind: TransferKind::Push, job, path } => Some(PendingAction::Push { profile: prof_id, job, src: path }),
            Mode::ConfirmTransfer { kind: TransferKind::Pull, job, path } => Some(PendingAction::Pull { profile: prof_id, job, dest: path }),
            Mode::ConfirmClean { job } => Some(PendingAction::Clean { profile: prof_id, job }),
            other => {
                self.mode = other;
                None
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProfileRow {
    pub id: String,
    pub label: String,
    pub default_net: String,
    pub default_job: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JobRow {
    pub job_id: String,
    pub tier: String,
    pub net: String,
    pub outbox: u64,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InspectView {
    pub job: String,
    pub inbox: Vec<String>,
    pub work: Vec<String>,
    pub outbox: Vec<String>,
    pub summary: Vec<String>,
    pub egress_lines: Vec<String>,
    pub egress_total: u64,
    pub egress_allow: u64,
    pub egress_deny: u64,
    pub verified: bool,
    pub verify_note: String,
}

fn str_list(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(super::clean))
        .collect()
}

pub(crate) fn parse_profiles(reply: &Value) -> Vec<ProfileRow> {
    reply["profiles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let id = super::clean(p["id"].as_str()?);
            if id.is_empty() {
                return None;
            }
            let label = super::clean(p["label"].as_str().filter(|s| !s.is_empty()).unwrap_or(&id));
            let default_net = super::clean(p["default_net"].as_str().unwrap_or("off"));
            let default_job = super::clean(p["default_job"].as_str().unwrap_or(""));
            Some(ProfileRow { id, label, default_net, default_job })
        })
        .collect()
}

pub(crate) fn parse_jobs(reply: &Value) -> Vec<JobRow> {
    reply["jobs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|j| {
            let job_id = super::clean(j["job_id"].as_str()?);
            if job_id.is_empty() {
                return None;
            }
            Some(JobRow {
                job_id,
                tier: super::clean(j["tier"].as_str().unwrap_or("-")),
                net: super::clean(j["net"].as_str().unwrap_or("off")),
                outbox: j["outbox"].as_u64().unwrap_or(0),
                path: super::clean(j["path"].as_str().unwrap_or("")),
            })
        })
        .collect()
}

pub(crate) fn parse_inspect(reply: &Value) -> Option<InspectView> {
    let ins = reply.get("inspect")?.as_object()?;
    let job = super::clean(ins.get("job").and_then(Value::as_str).unwrap_or(""));
    let egress = ins.get("egress").and_then(Value::as_object);
    Some(InspectView {
        job,
        inbox: ins.get("inbox").map(str_list).unwrap_or_default(),
        work: ins.get("work").map(str_list).unwrap_or_default(),
        outbox: ins.get("outbox").map(str_list).unwrap_or_default(),
        summary: ins.get("summary").map(str_list).unwrap_or_default(),
        egress_lines: ins.get("egress_lines").map(str_list).unwrap_or_default(),
        egress_total: egress.and_then(|e| e.get("total")).and_then(Value::as_u64).unwrap_or(0),
        egress_allow: egress.and_then(|e| e.get("allow")).and_then(Value::as_u64).unwrap_or(0),
        egress_deny: egress.and_then(|e| e.get("deny")).and_then(Value::as_u64).unwrap_or(0),
        verified: ins.get("verified").and_then(Value::as_bool).unwrap_or(false),
        verify_note: super::clean(ins.get("verify_note").and_then(Value::as_str).unwrap_or("")),
    })
}

pub(crate) fn inspect_json(ins: Option<&InspectView>) -> Value {
    match ins {
        None => Value::Null,
        Some(v) => json!({
            "job": v.job,
            "inbox": v.inbox,
            "work": v.work,
            "outbox": v.outbox,
            "summary": v.summary,
            "egress_lines": v.egress_lines,
            "egress": {"total": v.egress_total, "allow": v.egress_allow, "deny": v.egress_deny},
            "verified": v.verified,
            "verify_note": v.verify_note,
        }),
    }
}

pub(crate) fn next_net(current: &str) -> &'static str {
    match current {
        "off" => "allowlist",
        "allowlist" => "web",
        _ => "off",
    }
}

pub(crate) fn error_text(code: &str) -> String {
    match code {
        "config_insecure" => "sandboxes.json must be an owner-only regular file (0600, no symlink).".to_string(),
        "config_invalid" => "sandboxes.json could not be parsed as valid profile JSON.".to_string(),
        "runner_invalid" => "Configured runner executable is missing or has unsafe permissions.".to_string(),
        "unknown_profile" => "Selected sandbox profile is not configured.".to_string(),
        "path_forbidden" => "Transfer paths inside Lico state storage or with '..' are refused.".to_string(),
        "file_missing" => "Source file or directory was not found on this machine.".to_string(),
        "busy" => "Too many sandbox jobs are running at once; wait a moment and try again.".to_string(),
        "timeout" => "The sandbox command timed out.".to_string(),
        "runner_failed" => "The sandbox runner exited with a failure.".to_string(),
        "bad_request" => "Invalid sandbox request parameters.".to_string(),
        other => chats_error_text(other),
    }
}

pub(crate) fn job_row_line(job: &JobRow, cols: usize) -> String {
    let raw = format!("{}  [{}]  net={}  outbox={}", job.job_id, job.tier, job.net, job.outbox);
    clip_cols(&raw, cols.max(12))
}

pub(crate) fn inspect_lines(ins: &InspectView, cols: usize) -> Vec<String> {
    let cap = cols.max(16);
    let mut lines = Vec::new();
    let vstate = if ins.verified { "verified" } else { "not verified" };
    let vnote = if ins.verify_note.is_empty() { String::new() } else { format!(" ({})", ins.verify_note) };
    lines.extend(wrap_cols(&format!("Verify: {vstate}{vnote}"), cap));
    lines.extend(wrap_cols(&format!("Egress: total={} allow={} deny={}", ins.egress_total, ins.egress_allow, ins.egress_deny), cap));
    let outbox = if ins.outbox.is_empty() { "(empty)".to_string() } else { ins.outbox.join(", ") };
    lines.extend(wrap_cols(&format!("Outbox: {outbox}"), cap));
    let inbox = if ins.inbox.is_empty() { "(empty)".to_string() } else { ins.inbox.join(", ") };
    lines.extend(wrap_cols(&format!("Inbox: {inbox}"), cap));
    if !ins.summary.is_empty() {
        lines.extend(wrap_cols(&format!("Summary: {}", ins.summary.join(" ")), cap));
    }
    lines
}

pub(crate) fn output_preview(stdout: &str, stderr: &str, max_lines: usize) -> String {
    let combined = match (stdout.trim(), stderr.trim()) {
        ("", "") => return String::new(),
        (out, "") => out.to_string(),
        ("", err) => format!("stderr: {err}"),
        (out, err) => format!("{out}\nstderr: {err}"),
    };
    combined
        .lines()
        .map(super::clean)
        .filter(|l| !l.trim().is_empty())
        .take(max_lines.max(1))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn default_pull_dir(start_dir: &Option<String>, job: &str) -> String {
    let safe_job = if job.is_empty() { "default" } else { job };
    match start_dir {
        Some(dir) if dir.starts_with('/') => format!("{}/sandbox_out_{safe_job}", dir.trim_end_matches('/')),
        _ => format!("/tmp/sandbox_out_{safe_job}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parsers_and_formatters_cover_contract() {
        let profs = parse_profiles(&json!({"profiles": [{"id": "box", "label": "Sandbox Box", "default_net": "allowlist", "default_job": "demo"}]}));
        assert_eq!(profs.len(), 1);
        assert_eq!(profs[0].label, "Sandbox Box");
        assert_eq!(next_net("off"), "allowlist");
        assert_eq!(next_net("allowlist"), "web");
        assert_eq!(next_net("web"), "off");

        let jobs = parse_jobs(&json!({"jobs": [{"job_id": "j1", "tier": "hdd", "net": "off", "outbox": 2, "path": "/tmp/j1"}]}));
        assert_eq!(jobs.len(), 1);
        assert!(job_row_line(&jobs[0], 60).contains("j1  [hdd]  net=off  outbox=2"));

        let ins = parse_inspect(&json!({
            "inspect": {
                "job": "j1",
                "inbox": ["in.txt"],
                "work": ["run.log"],
                "outbox": ["out.txt (verified SHA-256)"],
                "summary": ["Done ok"],
                "egress_lines": ["total=2 allow=1 deny=1"],
                "egress": {"total": 2, "allow": 1, "deny": 1},
                "verified": true,
                "verify_note": "outbox verified SHA-256"
            }
        }))
        .unwrap();
        assert!(ins.verified);
        assert_eq!((ins.egress_total, ins.egress_allow, ins.egress_deny), (2, 1, 1));
        let lines = inspect_lines(&ins, 80);
        assert!(lines.iter().any(|l| l.contains("Verify: verified")));
        assert!(lines.iter().any(|l| l.contains("total=2 allow=1 deny=1")));
        assert!(error_text("path_forbidden").contains(".."));
        assert!(output_preview("line1\nline2\nline3", "", 2).lines().count() == 2);
    }
}
