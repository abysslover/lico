//! A session as the list and the header show it: what the host's status says about it, in the words a person reads.

use serde_json::Value;

use super::super::{clean, editor};
use super::icons::Icon;

#[path = "ctxrow.rs"]
pub(crate) mod ctxrow;
#[path = "memrow.rs"]
pub(crate) mod memrow;

#[derive(Clone, Default)]
pub struct Row {
    pub session: String,
    pub provider: String,
    pub held_by: String, // the name of another process that drives this session's conversation (M25-P30): the session is read-only here; empty when none does
    pub account: String,
    pub native: String, // the visible name of the provider's own default home when the session runs there (no account): `Native (~/.claude)`
    pub ssh_host: String,
    pub local_endpoint: String,
    pub model: String,
    pub chosen_model: String,
    pub effort: String, pub effort_own: bool, // `effort_own`: nobody chose it, the program says so
    pub tokens: Option<(u64, u64)>,
    /// How full the conversation is (M31-P07f): the tokens it holds and the size of its window, none while the program has not said it.
    pub fill: Option<(u64, Option<u64>)>,
    /// The contexts of the session, the one that goes on first, and who answered in each (M33-P59).
    pub contexts: Vec<super::super::contextlines::Stood>,
    pub state: String,
    pub state_at: u64,
    pub activity: String,
    pub generation: i64,
    pub tab_closed: bool,
    pub approvals: Vec<(i64, String)>,
    pub asks: Vec<i64>, // the ones of those that are the host's own question for an agent's request (cardview.rs), not the program's
    pub makes: Vec<i64>, // the ones of those that ask for a session to be made: there is no yes for the session to give to them
    pub reads: Vec<i64>, // the ones of those that ask to read the history of another session
    pub real_screens: Vec<i64>, // the ones of those that ask for time-bounded real-screen control
    pub screen_tools: Vec<i64>, // the ones of those that ask for one-shot capture or clipboard access
    pub broadcasts: Vec<i64>, // the ones of those that ask to broadcast a message to active sessions (one-shot only)
    pub fleets: Vec<i64>, // the ones of those that ask for a fleet-wide action (one-shot only)
    pub virtual_display: String, // `:N` when a private virtual display runs for this session, else empty
    pub issue: String,
    pub mode: String,
    pub background: u32,    // the background tasks that run, as the program says (Claude): 0 when none, or when it does not say
    pub waits: bool, // the agent works at nothing now and goes on by itself when what it started ends (M31-P10)
    pub(crate) goal: String, // of a Codex conversation (M31-P13): `active`, or why it stands still
    pub(crate) helpers: Vec<super::super::helpers::Helper>, // the sub-agents and the swarm of an agy conversation (M31-P07z)
    pub(crate) tasks: Vec<super::super::tasks::Task>, // what runs beside the conversation, and the last ones that ended (M31-P16)
    pub compaction: String, // `waits`: the conversation is made shorter when this turn ends; `runs`: it is being made shorter; else empty (M31-P07x)
    pub chosen_next: String, // the model and the effort chosen while a turn runs, which are used when it ends (M33-P05); empty when nothing waits
    pub renewal: String, // what Exit and Continue does now (M36-P02): `stays` in the program that runs, `late`: that one was asked to empty its conversation (agy: to shorten it) and has not said that it did, `answer`: so was agy, which waits for an answer of the person first; empty: the program starts again
    pub not_shortened: bool, // the last try to make the conversation of agy shorter failed, and nothing was changed (M36-P08)
    pub compacts_awaited: bool, // the program was asked for that and has not answered yet
    pub compacts_at: Option<u64>, // from how many tokens on the program makes the conversation shorter by itself, as the person set it there
    pub busy_since: u64,    // the host's start of the open turn (unix seconds), 0 when none
    pub last_event_at: u64, // when the provider last said anything
    pub stalled: bool,      // the host's own judgement: working, nothing to answer, and silent for its stall time
    pub cwd: String,        // the folder the person chose, empty for a scratch workspace
    pub workspace: Option<String>, // the folder whose tabs the session is shown among, as the host says it (none: an older host, M29-P19)
    pub name: String,       // the name the person gave it, or empty
    pub auto_title: String, // derived from the first user prompt when unnamed, or empty
    pub last_active_at: u64, // last input, provider output, or state transition timestamp
    pub finished_seq: Option<i64>, // sequence number of the last completed turn in this host run, if any
    pub worktree_branch: String,   // git branch when started in a Lico worktree, else empty
    pub worktree_repo: String,     // parent git repository root when started in a Lico worktree
    pub worktree_exists: bool,     // whether `<workspace_root>/worktrees/<session>` is still on disk
    pub memory_kb: u64,     // what the agent and all its descendants hold of their own (RssAnon + RssShmem), 0 until the host says
    pub rss_kb: u64,        // the same processes' VmRSS
    pub max_rss_kb: u64,    // the VmRSS of the largest single process of the tree: what the colour follows (the memory guard)
    pub processes: u32,
    pub weekly_remaining_pct: Option<u8>, // observed 7d allowance remaining (0..=100), None when unreported
    pub short_remaining_pct: Option<u8>,  // observed short-window (e.g. 5h) allowance remaining, None when unreported
    pub weekly_resets_at: Option<u64>,
    pub short_resets_at: Option<u64>,
}

/// What is left of a limit, in percent, that counts as nothing: an agent stops itself a little before the end.
const NEARLY_SPENT: u8 = 10;

/// The moment a limit comes back, in the person's own time: `16:44`, and with its date when it is another day.
pub fn back_at(now: u64, at: u64) -> String {
    let local = |secs: u64| lico_util::time::civil(secs as i64, lico_util::time::utc_offset(secs as i64));
    let (today, then) = (local(now), local(at));
    let clock = format!("{:02}:{:02}", then.hour, then.minute);
    if (today.year, today.month, today.day) == (then.year, then.month, then.day) { clock } else { format!("{}/{} {clock}", then.month, then.day) }
}

pub fn parse_usage_resets(usage: &Value) -> Option<(Option<u64>, Option<u64>)> {
    if !usage.is_object() {
        return None;
    }
    let w = usage["weekly_resets_at"].as_u64().filter(|&n| n > 0);
    let s = usage["short_resets_at"].as_u64().filter(|&n| n > 0);
    (w.is_some() || s.is_some()).then_some((w, s))
}

pub fn parse_usage_pair(usage: &Value) -> Option<(Option<u8>, Option<u8>)> {
    if !usage.is_object() {
        return None;
    }
    let w = usage["weekly_remaining_pct"].as_u64().map(|n| n.min(100) as u8);
    let s = usage["short_remaining_pct"].as_u64().map(|n| n.min(100) as u8);
    (w.is_some() || s.is_some()).then_some((w, s))
}

pub fn format_quota_badge(weekly: Option<u8>, short: Option<u8>) -> String {
    match (weekly, short) {
        (Some(w), _) if w < 5 => format!("7d CRITICAL {w}% left"),
        (Some(w), _) if w < 20 => format!("7d LOW {w}% left"),
        (Some(w), _) => format!("7d {w}% left"),
        (None, Some(s)) => format!("5h {s}% left"),
        (None, None) => String::new(),
    }
}

pub fn format_quota_detail(weekly: Option<u8>, short: Option<u8>) -> String {
    let mut parts = Vec::new();
    if let Some(w) = weekly {
        parts.push(if w < 5 { format!("7d CRITICAL {w}% left") } else if w < 20 { format!("7d LOW {w}% left") } else { format!("7d {w}% left") });
    }
    if let Some(s) = short {
        parts.push(format!("5h {s}% left"));
    }
    parts.join(" / ")
}

pub fn format_quota_list_tag(weekly: Option<u8>, short: Option<u8>) -> String {
    match (weekly, short) {
        (Some(w), _) if w < 20 => format!("  7d {w}%!"),
        (Some(w), _) => format!("  7d {w}%"),
        (None, Some(s)) => format!("  5h {s}%"),
        (None, None) => String::new(),
    }
}

/// The picture of a program: the ones of the New session wizard. The card of Chats and the tab of the strip draw the same one (`M29-P22`).
pub(crate) fn icon_of(provider: &str) -> Icon {
    match provider {
        "claude" => Icon::Claude,
        "local" => Icon::Local,
        "browser" => Icon::Browser,
        "agy" => Icon::Agy,
        _ => Icon::Codex,
    }
}

/// The colour of that picture, as the number a pixel holds.
pub(crate) fn icon_argb(provider: &str) -> u32 {
    match provider {
        "claude" => 0xFFF2_AA6B,
        "local" => 0xFFA8_B8CC,
        "browser" => 0xFF7F_B4F2,
        "agy" => 0xFFB8_A2F2,
        _ => 0xFF7A_E0B8,
    }
}

pub(crate) fn ago(now: u64, then: u64) -> String {
    let d = now.saturating_sub(then);
    match d {
        0..=59 => "<1m".to_string(), // coarse on purpose: a list that redraws every second would never let the client idle
        60..=3599 => format!("{}m", d / 60),
        _ => format!("{}h", d / 3600),
    }
}

/// The clock of an open turn, as a sentence part: "37 s", "2 m 05 s", "1 h 02 m".
pub fn clock_text(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs} s"),
        60..=3599 => format!("{} m {:02} s", secs / 60, secs % 60),
        _ => format!("{} h {:02} m", secs / 3600, secs % 3600 / 60),
    }
}

/// The same for the narrow list: "37s", "2m05s", "1h02m".
pub fn clock_compact(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs}s"),
        60..=3599 => format!("{}m{:02}s", secs / 60, secs % 60),
        _ => format!("{}h{:02}m", secs / 3600, secs % 3600 / 60),
    }
}

/// What stands in the place of the program that holds a conversation when the person archived it (`M31-P07o`): the session is read-only the same way.
pub const ARCHIVED: &str = "보관됨";

impl Row {
    /// The row of one entry of the host's status; none for a session without a provider (the synthetic ones are not shown here).
    pub fn of_status(entry: &Value) -> Option<Row> {
        entry["provider"].as_str()?;
        let text = |key: &str| entry[key].as_str().unwrap_or("").to_string();
        let number = |key: &str| entry[key].as_u64().unwrap_or(0);
        let approvals = entry["approvals"].as_array().into_iter().flatten().filter_map(|a| Some((a["approval_id"].as_i64()?, clean(a["prompt"].as_str()?)))).collect();
        let asks = entry["approvals"].as_array().into_iter().flatten().filter(|a| a["tool"].is_string()).filter_map(|a| a["approval_id"].as_i64()).collect();
        let makes = entry["approvals"].as_array().into_iter().flatten().filter(|a| a["tool"] == "create").filter_map(|a| a["approval_id"].as_i64()).collect();
        let reads = entry["approvals"].as_array().into_iter().flatten().filter(|a| a["tool"] == "history").filter_map(|a| a["approval_id"].as_i64()).collect();
        let real_screens = entry["approvals"].as_array().into_iter().flatten().filter(|a| a["tool"] == "computer").filter_map(|a| a["approval_id"].as_i64()).collect();
        let screen_tools = entry["approvals"].as_array().into_iter().flatten().filter(|a| matches!(a["tool"].as_str(), Some("capture" | "clipboard_read" | "clipboard_write"))).filter_map(|a| a["approval_id"].as_i64()).collect();
        let broadcasts = entry["approvals"].as_array().into_iter().flatten().filter(|a| a["tool"] == "broadcast").filter_map(|a| a["approval_id"].as_i64()).collect();
        let fleets = entry["approvals"].as_array().into_iter().flatten().filter(|a| a["tool"] == "fleet").filter_map(|a| a["approval_id"].as_i64()).collect();
        let state_at = number("state_at");
        let last_active_at = entry["last_active_at"].as_u64().unwrap_or(state_at).max(state_at);
        let tokens = entry["tokens"]
            .as_object()
            .and_then(|t| Some((t.get("input")?.as_u64()?, t.get("output")?.as_u64()?)));
        let fill = entry["context"]["used"].as_u64().filter(|&used| used > 0).map(|used| (used, entry["context"]["size"].as_u64().filter(|&size| size > 0)));
        Some(Row {
            contexts: super::super::contextlines::of(entry), fill, session: text("session"), provider: text("provider"), held_by: clean(entry["held_by"]["name"].as_str().unwrap_or(if entry["archived"] == true { ARCHIVED } else { "" })), account: text("account"), native: clean(&text("native")), ssh_host: clean(&text("ssh_host")), local_endpoint: clean(&text("local_endpoint")),
            model: clean(&text("model")), chosen_model: clean(&text("chosen_model")), effort: clean(&text(if entry["chosen_effort"].is_string() { "chosen_effort" } else { "effort" })), effort_own: !entry["chosen_effort"].is_string(), tokens,
            state: text("state"), state_at,
            activity: text("activity"), generation: entry["generation"].as_i64().unwrap_or(1),
            tab_closed: entry["tab_closed"].as_bool().unwrap_or(false),
            approvals, asks, makes, reads, real_screens, screen_tools, broadcasts, fleets,
            virtual_display: clean(&text("virtual_display")), issue: text("account_issue"), mode: text("mode"),
            renewal: text("renewal"), not_shortened: entry["not_shortened"] == true, compaction: text("compaction"), chosen_next: super::super::panel::choices_ui::Next::of(&entry["chosen_next"]).words(), compacts_awaited: entry["context"]["compacts_awaited"] == true, compacts_at: entry["context"]["compacts_at"].as_u64().filter(|&at| at > 0),
            goal: super::super::goal::of(entry), helpers: super::super::helpers::of(entry), tasks: super::super::tasks::of(entry), background: number("background") as u32, waits: entry["waiting"] == true, busy_since: number("busy_since"), last_event_at: number("last_event_at"), stalled: entry["stalled"].as_bool().unwrap_or(false),
            workspace: entry["workspace"].as_str().map(str::to_string), cwd: clean(&text("cwd")), name: clean(&text("name")), auto_title: clean(&text("auto_title")), last_active_at,
            finished_seq: entry["finished_seq"].as_i64().filter(|&n| n >= 0),
            worktree_branch: clean(entry["worktree"]["branch"].as_str().unwrap_or("")),
            worktree_repo: clean(entry["worktree"]["repo"].as_str().unwrap_or("")),
            worktree_exists: entry["worktree"]["exists"].as_bool().unwrap_or(false),
            memory_kb: entry["memory"]["private_kb"].as_u64().unwrap_or(0), rss_kb: entry["memory"]["rss_kb"].as_u64().unwrap_or(0), max_rss_kb: entry["memory"]["max_rss_kb"].as_u64().unwrap_or(0), processes: entry["memory"]["processes"].as_u64().unwrap_or(0) as u32,
            weekly_remaining_pct: entry["account_usage"]["weekly_remaining_pct"].as_u64().map(|n| n.min(100) as u8),
            short_remaining_pct: entry["account_usage"]["short_remaining_pct"].as_u64().map(|n| n.min(100) as u8),
            weekly_resets_at: entry["account_usage"]["weekly_resets_at"].as_u64().filter(|&n| n > 0),
            short_resets_at: entry["account_usage"]["short_resets_at"].as_u64().filter(|&n| n > 0),
        })
    }

    /// True when this session is a dedicated Global general session (no fixed working directory or git worktree).
    pub fn is_global(&self) -> bool {
        self.cwd.is_empty() && self.worktree_repo.is_empty()
    }

    pub fn header_line(&self, label: &str, now: u64, menu: bool, fallback_quota: Option<(Option<u8>, Option<u8>)>) -> String {
        let model = if self.model.is_empty() { "model not reported".to_string() } else { self.model.clone() };
        let issue = if self.issue.is_empty() { String::new() } else { format!(" | account: {}", lico_gui_primitives::words::known(&self.issue).unwrap_or(&self.issue)) };
        let issue = if self.held_by.is_empty() { issue } else { format!("{issue} | {}", self.read_only_text()) };
        let mode = match self.mode.as_str() {
            "auto" => " | mode: auto (permissions skipped)",
            "default" => " | mode: asks for approval",
            _ => "",
        };
        let extra = if menu {
            let title = self.display_title();
            let title_part = if title.is_empty() { String::new() } else { format!(" | {title}") };
            let ws = self.workspace_label();
            let dir_part = if ws.is_empty() { String::new() } else { format!(" | dir: {ws}") };
            let (w, s) = (
                self.weekly_remaining_pct.or_else(|| fallback_quota.and_then(|q| q.0)),
                self.short_remaining_pct.or_else(|| fallback_quota.and_then(|q| q.1)),
            );
            let badge = format_quota_badge(w, s);
            let quota_part = if badge.is_empty() { String::new() } else { format!(" | {badge}") };
            format!("{title_part}{dir_part}{quota_part}")
        } else {
            String::new()
        };
        if self.provider == "local" {
            return format!("Local | {model} | {}{extra}", self.state_with_clock(now)); // no account, and no provider permission mode: the host asks for the person's decision per tool
        }
        let who = if self.provider == "agy" && self.account.is_empty() { "agy".to_string() } else { format!("{} | {label}", self.provider) }; // an agy session of the person's own home has no account of Lico's
        format!("{who} | {model} | {}{}{mode}{issue}{extra}", self.state_with_clock(now), self.background_part())
    }

    /// What the status says of a conversation that another process drives (`M25-P30`): the one word the owner named, and who holds it.
    pub fn read_only_text(&self) -> String {
        format!("읽기 전용 ({})", self.held_by)
    }

    /// What a person can do about it: the line under that word. An archived conversation has none.
    pub fn read_only_note(&self) -> Option<&'static str> {
        match self.held_by.as_str() {
            "" | ARCHIVED => None,
            _ if self.provider == "codex" => Some("다른 창에서 열려 있습니다. 거기서 닫으면 1분쯤 뒤 여기서 이어 쓸 수 있습니다."), // its server lets a conversation go a minute after the last window (measured with 0.180.0)
            _ => Some("다른 창에서 열려 있습니다. 거기서 닫으면 여기서 이어 쓸 수 있습니다."),
        }
    }

    /// Explicit user name if set, else derived conversation title (`auto_title`), else empty.
    pub fn display_title(&self) -> &str {
        if !self.name.is_empty() {
            self.name.as_str()
        } else {
            self.auto_title.as_str()
        }
    }

    /// Working directory or `repo@branch` summary for the session header; empty for local scratch sessions.
    pub fn workspace_label(&self) -> String {
        if !self.ssh_host.is_empty() {
            return if self.cwd.is_empty() {
                format!("ssh:{}", self.ssh_host)
            } else {
                format!("ssh:{}:{}", self.ssh_host, self.cwd)
            };
        }
        if !self.worktree_branch.is_empty() {
            let repo = self.worktree_repo.trim_end_matches('/').rsplit('/').next().unwrap_or(self.worktree_repo.as_str());
            if !repo.is_empty() {
                return format!("{repo}@{}", self.worktree_branch);
            }
        }
        self.cwd.clone()
    }

    /// What a session is called: its explicit name, else its derived first-prompt title, else the last part of its parent repo or folder, else the start of its id.
    pub fn name(&self) -> String {
        let base = if !self.worktree_repo.is_empty() { self.worktree_repo.as_str() } else { self.cwd.as_str() };
        let folder = base.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        [self.name.as_str(), self.auto_title.as_str(), folder].into_iter().find(|t| !t.is_empty()).map_or_else(|| self.session.chars().take(7).collect(), str::to_string)
    }

    /// What the narrow list calls the session: its name, else the last part of its folder, else the start of its id; cut to `room`
    /// columns (with an ellipsis) and padded to them, so the states stay in a column.
    pub fn title(&self, room: usize) -> String {
        let chosen = self.name();
        let width = |c: char| if editor::wide(c) { 2 } else { 1 };
        let (mut shown, mut columns) = (String::new(), 0);
        let fits = chosen.chars().map(width).sum::<usize>() <= room;
        for c in chosen.chars() {
            if columns + width(c) > if fits { room } else { room - 1 } {
                shown.push('…');
                columns += 1;
                break;
            }
            shown.push(c);
            columns += width(c);
        }
        shown + &" ".repeat(room.saturating_sub(columns))
    }

    /// The short form for the narrow list: the full wording is in the header of the selected session.
    pub fn list_state_text(&self) -> String {
        match self.state_text().as_str() {
            "waiting for approval" => "approval".into(),
            other => other.to_string(),
        }
    }

    /// A turn is open: the host says the session works, or a request of its turn waits for a person. The work an interruption would cut short.
    pub fn holds_a_turn(&self) -> bool {
        self.state == "running" && (self.activity == "working" || !self.approvals.is_empty())
    }

    /// Seconds the open turn has been running: only while the host says the session works, and neither a person nor work of its own is waited for.
    pub fn working_for(&self, now: u64) -> Option<u64> {
        (self.state == "running" && self.activity == "working" && !self.waits && self.approvals.is_empty() && self.busy_since > 0).then(|| now.saturating_sub(self.busy_since))
    }

    /// Seconds without anything from the provider, once the host calls the working session stalled.
    pub fn silent_for(&self, now: u64) -> Option<u64> {
        self.working_for(now).filter(|_| self.stalled).map(|_| now.saturating_sub(self.last_event_at))
    }

    /// When the limit of the account comes back, for a turn that is silent while as good as nothing is left of it (M33-P23): an agent that waits for its limit in an open turn was called "working".
    /// The limit of the week holds longer and is looked at first; nothing when the account has enough left or no time is known.
    pub fn limit_until(&self, now: u64) -> Option<u64> {
        self.silent_for(now)?;
        let spent = |left: Option<u8>, back: Option<u64>| back.filter(|&at| at > now && left.is_some_and(|pct| pct <= NEARLY_SPENT));
        spent(self.weekly_remaining_pct, self.weekly_resets_at).or_else(|| spent(self.short_remaining_pct, self.short_resets_at))
    }

    /// The state with the clock of an open turn, for the header.
    pub fn state_with_clock(&self, now: u64) -> String {
        if let Some(at) = self.limit_until(now) {
            return format!("waits for the limit until {}", back_at(now, at));
        }
        match (self.working_for(now), self.silent_for(now)) {
            (Some(w), Some(q)) => format!("working {}, no output for {}", clock_text(w), clock_text(q)),
            (Some(w), None) => format!("working {}", clock_text(w)),
            _ => self.state_text(),
        }
    }

    /// ` | BG: 2`: the background tasks that run beside the turn, also of a session that is idle; nothing when there are none. After it what is to become of the conversation: a `/compact` that
    /// waits for the end of the turn, or runs (M31-P07x), or an emptying that the program has not confirmed (M36-P02), or a shortening that waits for the person or failed (M36-P08); before it the model and the effort chosen for the time after the turn (M33-P05).
    pub fn background_part(&self) -> String {
        if self.state != "running" { return String::new(); }
        let tasks = if self.background == 0 { String::new() } else { format!(" | BG: {}", self.background) };
        let compaction = match self.compaction.as_str() {
            "waits" => " | compacts after this turn",
            "runs" => " | compacting",
            _ => "",
        };
        let next = if self.chosen_next.is_empty() { String::new() } else { format!(" | {} after this turn", self.chosen_next) };
        let empties = match self.renewal.as_str() {
            "answer" => " | goes on after your answer",
            "late" if self.provider == "agy" => " | is being shortened",
            "late" => " | emptying not confirmed",
            _ if self.not_shortened => " | the context could not be shortened",
            _ => "",
        };
        format!("{tasks}{next}{compaction}{empties}")
    }

    /// The state and the age for the narrow list: the clock of an open turn in place of the coarse age.
    pub fn list_parts(&self, now: u64) -> (String, String) {
        if let Some(at) = self.limit_until(now) {
            return ("limit".into(), back_at(now, at));
        }
        match (self.working_for(now), self.silent_for(now)) {
            (_, Some(q)) => ("silent".into(), clock_compact(q)),
            (Some(w), None) => ("working".into(), clock_compact(w)),
            _ => (self.list_state_text(), ago(now, self.state_at)),
        }
    }

    /// What a person reads: the host's state, never a guess (waiting for approval beats working).
    pub fn state_text(&self) -> String {
        if self.state == "running" && !self.approvals.is_empty() {
            return "waiting for approval".into();
        }
        match (self.state.as_str(), self.activity.as_str()) {
            ("running", _) if self.waits => "waiting".into(),
            ("running", "working") => "working".into(),
            ("running", "idle") => "idle".into(),
            ("running", _) => "running".into(),
            (other, _) => other.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, cwd: &str) -> Row {
        Row { session: "s0123456789abcdef".into(), name: name.into(), cwd: cwd.into(), ..Default::default() }
    }

    #[test]
    fn the_list_calls_a_session_by_its_name_then_its_folder_then_its_id_and_every_title_has_the_same_width() {
        let columns = |t: &str| t.chars().map(|c| if editor::wide(c) { 2 } else { 1 }).sum::<usize>();
        let titles = [row("api", "/work/x"), row("", "/work/lico/"), row("", ""), row("a very long name indeed", ""), row("한글이름이긴경우", ""), row("", "/")];
        let shown: Vec<String> = titles.iter().map(|r| r.title(9)).collect();
        assert_eq!(shown[..3], ["api      ", "lico     ", "s012345  "]);
        assert_eq!(shown[3], "a very l…");
        assert_eq!(shown[4], "한글이름…");
        assert_eq!(shown[5], "s012345  ", "a folder that is the root has no name to show");
        assert!(shown.iter().all(|t| columns(t) == 9), "{shown:?}");
        let wt = Row { session: "s0123456789abcdef".into(), cwd: "/var/worktrees/s0123456789abcdef".into(), worktree_repo: "/work/lico".into(), worktree_branch: "feat/nav".into(), ..Default::default() };
        assert_eq!(wt.name(), "lico");
        assert_eq!(wt.workspace_label(), "lico@feat/nav");
        let auto = Row { session: "s0123456789abcdef".into(), cwd: "/work/lico".into(), auto_title: "fix sidebar click".into(), ..Default::default() };
        assert_eq!(auto.name(), "fix sidebar click");
        let named = Row { name: "explicit".into(), ..auto };
        assert_eq!(named.name(), "explicit");
    }

    #[test]
    fn a_status_entry_gives_the_folder_and_the_name_and_a_synthetic_session_no_row() {
        let entry = json_entry();
        let row = Row::of_status(&entry).unwrap();
        assert_eq!((row.cwd.as_str(), row.name.as_str(), row.provider.as_str()), ("/work/lico", "api", "claude"));
        assert!(Row::of_status(&serde_json::json!({"session": "s1", "state": "running"})).is_none());
    }

    fn json_entry() -> Value {
        serde_json::json!({"session": "s1", "provider": "claude", "cwd": "/work/lico", "name": "api", "state": "running"})
    }

    fn working(busy_since: u64, last_event_at: u64, stalled: bool) -> Row {
        Row {
            session: "s".into(), provider: "claude".into(), account: String::new(), model: "m".into(), state: "running".into(), state_at: 100, activity: "working".into(),
            generation: 1, approvals: Vec::new(), issue: String::new(), mode: String::new(), busy_since, last_event_at, stalled, ..Default::default()
        }
    }

    #[test]
    fn a_local_session_header_says_local_and_the_model_and_has_neither_an_account_nor_the_provider_mode_words() {
        let shown_row = || Row { session: "s".into(), provider: "local".into(), model: "llama3".into(), state: "running".into(), activity: "idle".into(), mode: "auto".into(), ..Default::default() };
        let row = shown_row();
        let header = row.header_line("no account", 0, false, None);
        assert!(header.starts_with("Local | llama3 | "), "{header}");
        assert!(!header.contains("mode") && !header.contains("account") && !header.contains("skipped"), "{header}");
        let shown = Row { name: "notes".into(), ..row.clone() }.header_line("no account", 0, true, None);
        assert!(shown.starts_with("Local | llama3 | ") && shown.contains("| notes"), "{shown}");
        // agy has an account of its own, not Lico's: no account in its header, and the mode words of the others
        let agy = Row { provider: "agy".into(), mode: "default".into(), ..shown_row() }.header_line("no account", 0, false, None);
        assert!(agy.starts_with("agy | llama3 | ") && !agy.contains("account") && agy.contains("mode: asks for approval"), "{agy}");
        // an agy session on an account of agy (M25-P11) says the account like the others
        let on_account = Row { provider: "agy".into(), account: "g1".into(), mode: "default".into(), ..shown_row() }.header_line("Google", 0, false, None);
        assert!(on_account.starts_with("agy | Google | llama3 | "), "{on_account}");
        // the other providers keep their header
        let claude = Row { provider: "claude".into(), ..row }.header_line("Work", 0, false, None);
        assert!(claude.starts_with("claude | Work | llama3 | ") && claude.contains("mode: auto (permissions skipped)"), "{claude}");
    }

    #[test]
    fn the_clock_of_an_open_turn_is_read_in_seconds_then_minutes_then_hours() {
        let spoken: Vec<String> = [0, 7, 59, 60, 125, 3599, 3600, 7385].iter().map(|n| clock_text(*n)).collect();
        assert_eq!(spoken, ["0 s", "7 s", "59 s", "1 m 00 s", "2 m 05 s", "59 m 59 s", "1 h 00 m", "2 h 03 m"]);
        let narrow: Vec<String> = [0, 7, 59, 60, 125, 3599, 3600, 7385].iter().map(|n| clock_compact(*n)).collect();
        assert_eq!(narrow, ["0s", "7s", "59s", "1m00s", "2m05s", "59m59s", "1h00m", "2h03m"]);
    }

    #[test]
    fn a_working_session_shows_its_clock_and_a_silent_one_says_so_in_the_header_and_the_list() {
        let row = working(1000, 1037, false);
        assert_eq!(row.state_with_clock(1037), "working 37 s");
        assert_eq!(row.list_parts(1037), ("working".to_string(), "37s".to_string()));
        let quiet = working(1000, 1000, true);
        assert_eq!(quiet.state_with_clock(1071), "working 1 m 11 s, no output for 1 m 11 s");
        assert_eq!(quiet.list_parts(1071), ("silent".to_string(), "1m11s".to_string()));
        // a stall flag from the host means nothing unless the session works
        let mut idle = working(0, 0, true);
        idle.activity = "idle".into();
        assert_eq!(idle.state_with_clock(5000), "idle");
        assert_eq!(idle.list_parts(5000), ("idle".to_string(), ago(5000, 100)));
    }

    #[test]
    fn a_silent_turn_with_nothing_left_of_its_limit_says_when_the_limit_comes_back() {
        let now = 1_798_000_000;
        let turn = |stalled, short, weekly| Row { short_remaining_pct: short, short_resets_at: Some(now + 60), weekly_remaining_pct: weekly, weekly_resets_at: Some(now + 3 * 86_400), ..working(now - 900, now - 800, stalled) };
        let (soon, later) = (back_at(now, now + 60), back_at(now, now + 3 * 86_400));
        let waits = turn(true, Some(4), Some(50));
        assert_eq!((waits.state_with_clock(now), waits.list_parts(now)), (format!("waits for the limit until {soon}"), ("limit".to_string(), soon)));
        assert_eq!(turn(true, Some(4), Some(0)).list_parts(now), ("limit".to_string(), later.clone()), "the limit of the week holds longer");
        assert!(later.contains('/') && later.ends_with(&back_at(now + 3 * 86_400, now + 3 * 86_400)), "another day is said with its date: {later}");
        assert_eq!(turn(false, Some(0), Some(0)).list_parts(now).0, "working", "it still says something");
        assert_eq!(turn(true, Some(60), Some(50)).list_parts(now).0, "silent", "enough is left: the silence has another cause");
        assert_eq!(turn(true, None, None).list_parts(now).0, "silent");
        assert_eq!(Row { short_resets_at: Some(now - 1), ..turn(true, Some(0), None) }.list_parts(now).0, "silent", "it is back already");
    }

    #[test]
    fn a_session_that_waits_for_a_person_has_no_clock_and_no_stall() {
        let mut row = working(1000, 1000, true);
        row.approvals = vec![(3, "run: ls".into())];
        assert_eq!(row.working_for(1100), None);
        assert_eq!(row.silent_for(1100), None);
        assert_eq!(row.state_with_clock(1100), "waiting for approval");
        assert_eq!(row.list_parts(1100).0, "approval");
    }

    #[test]
    fn an_agent_that_waits_for_its_own_work_waits_and_does_not_work() {
        let entry = |activity: &str| Row::of_status(&serde_json::json!({"session": "s1", "provider": "agy", "state": "running", "activity": activity, "busy_since": 1000, "background": 1, "waiting": true})).unwrap();
        for activity in ["working", "idle"] {
            let row = entry(activity);
            assert_eq!((row.state_with_clock(1100), row.background_part(), row.working_for(1100)), ("waiting".to_string(), " | BG: 1".to_string(), None), "{activity}");
            assert_eq!(row.list_parts(1100).0, "waiting");
        }
        let mut asks = entry("working");
        asks.approvals = vec![(3, "run: ls".into())];
        assert_eq!(asks.state_text(), "waiting for approval", "the person comes first");
    }

    #[test]
    fn a_status_without_the_clock_fields_is_a_session_that_does_not_work() {
        let mut row = working(0, 0, false);
        row.activity = "idle".into();
        assert_eq!((row.working_for(9), row.silent_for(9)), (None, None));
        let mut unreported = working(0, 0, false); // the host said working but gave no start: no clock is made up
        unreported.busy_since = 0;
        assert_eq!(unreported.working_for(9), None);
    }

    #[test]
    fn quota_badges_and_header_lines_show_reported_allowance_and_omit_unknown_usage() {
        assert_eq!(format_quota_badge(None, None), "");
        assert_eq!(format_quota_badge(Some(68), Some(91)), "7d 68% left");
        assert_eq!(format_quota_badge(Some(14), Some(80)), "7d LOW 14% left");
        assert_eq!(format_quota_badge(Some(3), None), "7d CRITICAL 3% left");
        assert_eq!(format_quota_badge(None, Some(85)), "5h 85% left");
        assert_eq!(format_quota_detail(Some(68), Some(91)), "7d 68% left / 5h 91% left");

        let mut r = Row::of_status(&serde_json::json!({
            "session": "s1", "provider": "claude", "account": "a1", "model": "sonnet",
            "state": "running", "activity": "idle", "mode": "auto", "cwd": "/work/lico",
            "auto_title": "Check weekly allowance",
            "account_usage": {"updated_at": 100, "weekly_remaining_pct": 68, "short_remaining_pct": 91}
        })).unwrap();
        assert_eq!(r.weekly_remaining_pct, Some(68));
        let h = r.header_line("Work", 200, true, None);
        assert!(h.contains("dir: /work/lico") && h.contains("7d 68% left"), "{h}");
        let bare = r.header_line("Work", 200, false, None);
        assert_eq!(bare, "claude | Work | sonnet | idle | mode: auto (permissions skipped)");
        r.weekly_remaining_pct = None;
        r.short_remaining_pct = None;
        assert!(!r.header_line("Work", 200, true, None).contains("left"));
    }
}
