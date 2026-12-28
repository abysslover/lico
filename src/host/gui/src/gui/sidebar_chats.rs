//! Full-pagination `[ Chats ]` sidebar tab (`session.chats`, zero top-N truncation) and 1-click
//! session resume (`session.resume` for disconnected tabs, `session.create` with `resume_id` for
//! external/closed `claude` and `codex` `.jsonl` transcripts) (`M07-P03`).
//!
//! `M22-P03`: the tab is ONE list of every past session of this machine, newest first (`session.chats` with `all`), whatever folder the Directories tab is on. A card names its folder
//! on its second line, and a click goes there at once (Home for a session without a folder). A selected ssh host keeps its own list (`all` is this machine's).

use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};

use super::chatcard::{self, folder_of, Shown, State};
use super::controls::{self, Action, Rect};
use super::panel::AsyncJob;
use super::sidebar::{norm_path, SidebarGeom, BOTS_PATH};
use super::sidebar_render::{clip_cols, tail_path};
use super::ui::{ctxrow, memrow};
use super::App;

#[derive(Clone, Debug)]
pub struct ChatEntry {
    pub provider: String,
    pub provider_session: String,
    pub account: Option<String>,
    pub account_label: Option<String>,
    pub ssh_host: Option<String>,
    pub cwd: Option<String>,
    pub global: bool,
    pub title: String,
    pub updated_at: u64,
    pub open_session: Option<String>,
    pub open_state: Option<String>,
    pub running_elsewhere: bool,
    pub subagents: u32, // how many sub-agents the conversation had (`M25-P27`)
    pub deleted: bool,  // the sub-agents of a conversation whose record is gone: nothing to open
    pub archived: bool, // put away by the person (`M31-P07o`): a click opens it to be read and starts nothing
}

#[derive(Clone, Default)]
pub struct ChatEntryGeom {
    pub index: usize,
    pub provider: String,
    pub provider_session: String,
    pub account: Option<String>,
    pub account_label: Option<String>,
    pub title: String,
    pub folder: Option<String>, // where the session is, short (`chatcard::folder_of`)
    pub open_session: Option<String>,
    pub open_state: Option<String>,
    pub running_elsewhere: bool,
    pub card: Shown, // what the card drew: the icon, the title and the folder as shown, the time and its colour class, the state and its memory level, where each part is
    pub rect: Rect,
}

#[derive(Default)]
pub struct ChatsSidebarState {
    pub scope_key: String,
    pub scope: String, // what the host said the list is of: `all` (this machine), `folder` or `global` (an ssh host's)
    pub items: Vec<ChatEntry>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
    pub pending_req: u64,
    pub loading: bool,
    pub error: Option<String>,
    pub load_count: u64,
    pub resume_pending_req: u64,
    pub gone: Vec<String>, // the sessions this window deleted: a list that was asked for before may still name one as the tab of a card
    pub entries_geom: Vec<ChatEntryGeom>,
}

impl ChatsSidebarState {
    /// A card names no tab that is gone.
    pub(super) fn leave_the_gone(&self, items: &mut [ChatEntry]) {
        for it in items.iter_mut().filter(|it| it.open_session.as_ref().is_some_and(|id| self.gone.contains(id))) {
            (it.open_session, it.open_state) = (None, None);
        }
    }
}

/// How many cards fit: below the controls row and the filter row (and, for an ssh host, the row that names its folder).
pub(super) fn calc_chats_ps(tab_y1: f32, hint_y: f32, lh: f32, s: f32, ssh: bool) -> usize {
    let list_top = tab_y1 + super::ui::toolbar::top_rows(s, lh).second + 2.0 * s + if ssh { lh + 5.0 * s } else { 0.0 };
    let nav_y = hint_y - 2.0 * lh - 4.0 * s;
    let avail = (nav_y - list_top).max(0.0);
    ((avail / chatcard::card_h(s, lh)).floor() as usize).clamp(3, 60)
}

/// What the sidebar says for a refused request: a host of another build does not know the operation, which is not a fault of the folder.
pub(super) fn chats_error_text(code: &str) -> String {
    match code {
        "chat_running_elsewhere" => "That chat is running in another terminal; it cannot be resumed from here. Use the + button for a new session.".into(),
        "archived" => "That conversation is archived. Right-click its card in Chats and take it out to go on with it.".into(),
        "unknown_op" => "This host is another build than this window and does not know chats; run `lico host stop`, then reopen the window.".into(),
        "record_not_found" => "That conversation is no longer on that computer.".into(),
        "record_format" => "That conversation has no note of its server and model on that computer, so it cannot be opened from here.".into(),
        "ssh_unreachable" => "That computer cannot be reached now.".into(),
        other => super::local_rows::record_refusal(other).map_or_else(|| lico_gui_primitives::words::sentence(other), str::to_string),
    }
}

/// What the window says when a conversation could not be put away or taken out.
fn put_away_error(code: &str) -> String {
    match code {
        "busy" => "It is at work now. Archive it when the answer is done.".into(),
        "bot_pinned" => "This is a pinned Bot, which always lives. Unpin it first.".into(),
        "unknown_op" => chats_error_text(code),
        other => format!("Could not change the archive: {}.", lico_gui_primitives::words::clause(other)),
    }
}

fn parse_chat_items(reply: &Value) -> Vec<ChatEntry> {
    reply["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|it| {
            let provider = it["provider"].as_str()?.to_string();
            let provider_session = it["provider_session"].as_str()?.to_string();
            let title = it["title"].as_str().unwrap_or(&provider_session).to_string();
            Some(ChatEntry {
                provider,
                provider_session,
                account: it["account"].as_str().map(str::to_string),
                account_label: it["account_label"].as_str().map(str::to_string),
                ssh_host: it["ssh_host"].as_str().map(str::to_string),
                cwd: it["cwd"].as_str().map(str::to_string),
                global: it["global"] == json!(true),
                title,
                updated_at: it["updated_at"].as_u64().unwrap_or(0),
                open_session: it["open_session"].as_str().map(str::to_string),
                open_state: it["open_state"].as_str().map(str::to_string),
                running_elsewhere: it["running_elsewhere"] == json!(true),
                subagents: it["subagents"].as_u64().unwrap_or(0).min(u64::from(u32::MAX)) as u32,
                deleted: it["deleted"] == json!(true),
                archived: it["archived"] == json!(true),
            })
        })
        .collect()
}

/// What a fetch of the list asks for (see `chats_target_scope`).
struct ChatsTarget {
    all: bool,
    global: bool,
    ssh_host: Option<String>,
    cwd: Option<String>,
    key: String,
}

impl ChatsSidebarState {
    pub fn total_pages(&self) -> usize {
        let step = self.page_size.max(1);
        self.total.div_ceil(step).max(1)
    }
}

impl App {
    /// What the list is of. This machine: every session, whatever the folder (`all`); one key, so that moving in Directories never fetches again. A selected ssh host keeps its own
    /// list (`all` is this machine's, the host refuses the field with an ssh host): Home, or the viewed folder, of that host.
    fn chats_target_scope(&self) -> Option<ChatsTarget> {
        let sb = &self.ui.sidebar;
        let q = sb.filter.trim();
        let Some(host) = sb.ssh_host.clone() else {
            return Some(ChatsTarget { all: true, global: false, ssh_host: None, cwd: None, key: format!("all||{q}") });
        };
        if sb.global_scope {
            let key = format!("global|{host}|{q}");
            return Some(ChatsTarget { all: false, global: true, ssh_host: Some(host), cwd: None, key });
        }
        let dir = if !sb.cwd.is_empty() {
            Some(sb.cwd.clone())
        } else {
            let (_, act_h, act_d) = self.active_session_scope();
            if act_h.as_deref() == Some(host.as_str()) { act_d } else { None }
        }?;
        let key = format!("dir|{host}|{}|{q}", norm_path(&dir));
        Some(ChatsTarget { all: false, global: false, ssh_host: Some(host), cwd: Some(dir), key })
    }

    /// The list is fetched when the sidebar starts, so that the Chats tab opens with it and nothing waits for a click (`M22-P03`).
    pub(crate) fn chats_prefetch(&mut self) {
        if self.ui.sidebar.chats.load_count == 0 && !self.ui.sidebar.chats.loading {
            self.chats_start_fetch(0, false);
        }
    }

    pub(crate) fn chats_sync_if_open(&mut self, force: bool) {
        if !self.sidebar_shown() || self.socket.is_empty() || self.ui.sidebar.tab != 1 {
            return;
        }
        let Some(ChatsTarget { key, .. }) = self.chats_target_scope() else {
            return;
        };
        if force || self.ui.sidebar.chats.load_count == 0 || self.ui.sidebar.chats.scope_key != key {
            self.chats_start_fetch(0, false);
        }
    }

    /// A session was made, named, opened, closed or deleted by anybody (another program's command, an agent, this window): the Chats list that is open is read again, on the page it shows (M31-P07i).
    pub(crate) fn chats_follow(&mut self) {
        if self.sidebar_shown() && self.ui.sidebar.tab == 1 && self.ui.sidebar.chats.load_count > 0 {
            self.chats_start_fetch(self.ui.sidebar.chats.page, false);
        }
    }

    pub(crate) fn chats_start_fetch(&mut self, page: usize, refreshed: bool) {
        if self.socket.is_empty() {
            return;
        }
        let Some(ChatsTarget { all, global: is_glob, ssh_host, cwd: cwd_opt, key: scope_key }) = self.chats_target_scope() else {
            return;
        };
        let limit = self.ui.sidebar.chats.page_size.max(12).clamp(1, 100);
        let offset = page.saturating_mul(limit);
        let mut req = json!({
            "op": "session.chats",
            "offset": offset as i64,
            "limit": limit as i64,
        });
        if all {
            req["all"] = json!(true);
            req["pages"] = json!(true); // the pages the browser remembers are listed among the chats (M22-P05c)
            req["agy"] = json!(true); // so are the conversations of `agy` (M23-P04b)
        } else if is_glob {
            req["global"] = json!(true);
        } else if let Some(ref c) = cwd_opt {
            req["cwd"] = json!(c);
        }
        if let Some(ref h) = ssh_host {
            req["ssh_host"] = json!(h);
        }
        let q = self.ui.sidebar.filter.trim();
        if !q.is_empty() {
            req["query"] = json!(q);
        }
        if refreshed {
            self.ui.sidebar.refresh_count += 1;
        }
        self.ui.sidebar.chats.scope_key = scope_key.clone();
        self.ui.sidebar.chats.page = page;
        self.ui.sidebar.chats.loading = true;
        self.ui.sidebar.chats.error = None;
        self.dirty = true;

        let has_proxy = self.ui.proxy.is_some();
        let req_id = self.spawn_host_call(req, 7, move |req_id| AsyncJob::SidebarChats {
            req_id,
            scope_key,
            page,
        });
        if has_proxy {
            self.ui.sidebar.chats.pending_req = req_id;
        }
    }

    pub(crate) fn chats_step_page(&mut self, delta: isize) {
        if delta == 0 {
            return;
        }
        let total_pages = self.ui.sidebar.chats.total_pages();
        let cur = self.ui.sidebar.chats.page.min(total_pages.saturating_sub(1));
        let next = (cur as isize + delta).clamp(0, total_pages.saturating_sub(1) as isize) as usize;
        if next != cur {
            self.chats_start_fetch(next, false);
        }
    }

    /// Moves Directories to the folder of a card: Home for a session without one. A card of an ssh host stays where it is (Directories is on that host already).
    fn chats_go_to_folder(&mut self, entry: &ChatEntry) {
        if entry.ssh_host.is_some() {
            return;
        }
        if entry.global {
            self.sidebar_select_global();
        } else if let Some(dir) = entry.cwd.clone().filter(|d| !d.is_empty()) {
            self.ui.sidebar.global_scope = false;
            self.sidebar_start_dir(None, &dir, false, false, false);
        }
    }

    pub(crate) fn chats_activate_entry(&mut self, idx: usize) {
        self.ui.sidebar.host_popup_open = false;
        self.ui.sidebar.filter_focused = false;
        let Some(entry) = self.ui.sidebar.chats.items.get(idx).cloned() else {
            return;
        };
        self.chats_activate(entry);
    }

    /// What a click on a card does, for the conversation the card stands for (the window `Search words` opens a hit the same way, `M25-P28e`).
    pub(crate) fn chats_activate(&mut self, entry: ChatEntry) {
        if entry.provider == "browser" {
            self.browser_open_page(&entry.provider_session); // a remembered page is no session: a click opens it in a new tab
            return;
        }
        if entry.deleted {
            self.ui.flash = Some("Deleted: there is nothing to open.".into()); // the record of the conversation is gone; its sub-agents are no chat to resume (`M25-P27`)
            self.dirty = true;
            return;
        }
        self.chats_go_to_folder(&entry); // at once: the card already knows where the session is, so Directories does not wait for the resume
        if entry.running_elsewhere && entry.open_session.is_none() {
            self.ui.flash = Some(chats_error_text("chat_running_elsewhere"));
            self.dirty = true;
            return;
        }
        if let Some(ref sid) = entry.open_session {
            self.tab_opened_again(sid);
            if let Some(row_state) = self.ui.rows.iter().find(|r| r.session == *sid).map(|r| r.state.clone()) {
                self.refresh_list();
                if row_state == "running" {
                    self.panel_close();
                    self.switch_to(sid);
                    self.ui.flash = Some("Switched to open session.".into());
                    self.dirty = true;
                    return;
                }
                if row_state == "disconnected" {
                    self.panel_close();
                    self.switch_to(sid);
                    if entry.provider != "agy" && !entry.archived {
                        self.resume_session(); // a conversation of agy opened from its card has no program until the first input (`M25-P32`)
                    }
                    return;
                }
            }
        }

        let mut req = json!({
            "op": "session.create",
            "kind": entry.provider,
            "mode": "auto", // every program starts in `auto`, `agy` too (`M25-P09`, the owner's words of 2026-11-26): the host answers its requests with the one-shot yes and says so; the program's own skip flag is not passed
            "resume_id": entry.provider_session,
        });
        if entry.provider == "local" {
            req = kept_there_request(&entry); // a Local LLM chat kept on another computer (`M30-P02`): no account and no mode, the computer is named and its note says the rest
        }
        if let Some(ref acc) = entry.account {
            req["account"] = json!(acc);
        }
        if (entry.provider == "agy" && entry.ssh_host.is_none()) || entry.archived {
            req["start"] = json!(false); // the host shows what was said from the program's store and starts the program at the first input (`M25-P32`)
        }
        let created_cwd = resume_folder(&entry);
        if let Some(ref c) = created_cwd {
            req["cwd"] = json!(c);
        }
        self.ui.flash = Some(if entry.archived { "Opening the archived conversation to be read...".into() } else if entry.provider == "local" { "Opening the conversation kept on that computer...".into() } else { format!("Resuming {} session...", entry.provider) });
        self.dirty = true;

        let reading = entry.archived;
        let local_created_cwd = if entry.ssh_host.is_some() { None } else { created_cwd };
        let has_proxy = self.ui.proxy.is_some();
        let req_id = self.spawn_host_call(req, 8, move |req_id| AsyncJob::ChatResume {
            req_id,
            created_cwd: local_created_cwd,
            reading,
        });
        if has_proxy {
            self.ui.sidebar.chats.resume_pending_req = req_id;
        }
    }

    /// The line `Archive` or `Take out of the archive` of a card's menu (`M31-P07o`).
    pub(crate) fn put_away(&mut self, (provider, conversation, archived): (String, String, bool)) {
        let request = json!({"op": "session.archive", "provider": provider, "provider_session": conversation, "archived": !archived});
        self.spawn_host_call(request, 15, move |_| AsyncJob::PutAway { archived: !archived });
    }

    /// The host's answer to `session.archive`: said in a line, and the list and the tabs are read again.
    pub(crate) fn on_put_away(&mut self, archived: bool, reply: &Value) {
        self.ui.flash = Some(match reply["ok"] == json!(1) {
            true if archived => "Archived: a click opens it to be read, and nothing is started.".into(),
            true => "Taken out of the archive.".into(),
            false => put_away_error(reply["error"].as_str().unwrap_or("unknown")),
        });
        self.send("{\"op\":\"status\"}");
        self.chats_start_fetch(self.ui.sidebar.chats.page, false);
        self.dirty = true;
    }

    pub(crate) fn on_chats_async(&mut self, job: AsyncJob, reply: Value) {
        let has_proxy = self.ui.proxy.is_some();
        match job {
            AsyncJob::SidebarChats { req_id, scope_key, page } => {
                if (has_proxy && self.ui.sidebar.chats.pending_req != req_id)
                    || self.ui.sidebar.chats.scope_key != scope_key
                {
                    return;
                }
                self.ui.sidebar.chats.pending_req = 0;
                self.ui.sidebar.chats.loading = false;
                if reply["ok"] != json!(1) {
                    self.ui.sidebar.chats.error = Some(reply["error"].as_str().unwrap_or("unknown").to_string()); // the code: it is said in words where it is drawn
                    self.dirty = true;
                    return;
                }
                let total = reply["total"].as_u64().unwrap_or(0) as usize;
                let mut items = parse_chat_items(&reply);
                self.ui.sidebar.chats.leave_the_gone(&mut items);
                self.ui.sidebar.chats.scope = reply["scope"].as_str().unwrap_or("").to_string();
                self.ui.sidebar.chats.total = total;
                self.ui.sidebar.chats.items = items;
                self.ui.sidebar.chats.page = page;
                self.ui.sidebar.chats.error = None;
                self.ui.sidebar.chats.load_count += 1;
                let tp = self.ui.sidebar.chats.total_pages();
                if page >= tp && total > 0 {
                    self.chats_start_fetch(tp - 1, false);
                    return;
                }
                self.dirty = true;
            }
            AsyncJob::ChatResume { req_id, created_cwd, reading } => {
                if has_proxy && self.ui.sidebar.chats.resume_pending_req != req_id {
                    return;
                }
                self.ui.sidebar.chats.resume_pending_req = 0;
                if reply["ok"] == json!(1) {
                    let id = reply["session"].as_str().unwrap_or("").to_string();
                    self.panel_close();
                    self.send("{\"op\":\"status\"}");
                    (self.ui.scroll, self.ui.scroll_cut) = (0, 0);
                    self.show(&id, None);
                    self.ui.tab_ensure_visible = true;
                    let gone = reply["folder_gone"] == json!(true);
                    self.persist_workspace(created_cwd.as_deref().filter(|_| !gone), Some("session"), Some(&id));
                    self.ui.flash = Some(if gone { "Its folder is not there any more: the conversation is open to be read." } else if reading { "Archived: to be read only." } else { "Resumed chat." }.into());
                    if self.ui.sidebar.tab == 1 {
                        self.chats_start_fetch(self.ui.sidebar.chats.page, false);
                    }
                } else {
                    let err = chats_error_text(reply["error"].as_str().unwrap_or("unknown"));
                    self.ui.flash = Some(format!("Could not resume chat: {err}"));
                }
                self.dirty = true;
            }
            _ => {}
        }
    }

    pub(super) fn insert_chats_json(&self, out: &mut Value) {
        let p = &self.ui.sidebar.chats;
        let entries: Vec<Value> = p
            .entries_geom
            .iter()
            .map(|e| {
                let mut v = json!({
                    "index": e.index,
                    "provider": e.provider,
                    "provider_session": e.provider_session,
                    "account": e.account,
                    "account_label": e.account_label,
                    "title": e.title,
                    "folder": e.folder,
                    "open_session": e.open_session,
                    "open_state": e.open_state,
                    "running_elsewhere": e.running_elsewhere,
                    "rect": e.rect,
                });
                e.card.add_to(&mut v);
                v
            })
            .collect();
        out["chats_scope"] = json!(p.scope);
        out["chats_total"] = json!(p.total);
        out["chats_page"] = json!(p.page + 1);
        out["chats_page_size"] = json!(p.page_size);
        out["chats_total_pages"] = json!(p.total_pages());
        out["chats_loading"] = json!(p.loading);
        out["chats_load_count"] = json!(p.load_count);
        out["chats_error"] = json!(p.error);
        out["chats_entries"] = json!(entries);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_chats_sidebar(
        &mut self,
        buf: &mut [u32],
        width: usize,
        height: usize,
        x_right: f32,
        tab_y1: f32,
        hint_y: f32,
        total_mem: &str,
        mut geom: SidebarGeom,
    ) {
        self.ui.sidebar.chats.entries_geom.clear();
        let s = self.ui.scale.max(1.0);
        let lh = self.line_h() * s;
        let char_w = self.char_w();
        let max_cols = ((x_right - 12.0 * s) / (char_w * s)).max(12.0) as usize;
        let mem_y = hint_y - lh;
        let rows = super::ui::toolbar::top_rows(s, lh); // the host row and the filter row are the second block, level with the icons at the right (`M24-P11g`)
        let mut y = tab_y1 + rows.gap;

        let ssh_host = self.ui.sidebar.ssh_host.clone();
        let global_scope = self.ui.sidebar.global_scope;
        let cwd = self.ui.sidebar.cwd.clone();
        let filter = self.ui.sidebar.filter.clone();
        let filter_focused = self.ui.sidebar.filter_focused;
        let unreachable = self.ui.sidebar.unreachable;
        let now = self.clock_now();
        let cur_session = self.session.clone();
        let states: Vec<State> = self.ui.sidebar.chats.items.iter().map(|it| chatcard::state_of(it, it.open_session.as_ref().and_then(|sid| self.ui.rows.iter().find(|r| &r.session == sid)), now)).collect();
        let contexts: Vec<Option<lico_memguard::Level>> = self.ui.sidebar.chats.items.iter().map(|it| self.ui.rows.iter().find(|r| Some(&r.session) == it.open_session.as_ref()).and_then(ctxrow::level)).collect();
        let losts: Vec<bool> = self.ui.sidebar.chats.items.iter().map(|it| it.account.as_deref().is_some_and(|a| self.signin_lost(a))).collect(); // the account of the card has lost its login (`M25-P23b`)

        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;

        let ink = Color::rgb(0xEA, 0xF0, 0xF7);
        let muted = Color::rgb(0x98, 0xA6, 0xB8);
        let dim = Color::rgb(0x5E, 0x6C, 0x7E);

        // 1. Controls row: `[Host: local v]`  `[R]`  `[+]`
        let plus_w = controls.width(fs, "+") + 12.0 * s;
        let ref_w = controls.width(fs, "R") + 12.0 * s;
        let new_rect = [x_right - 4.0 * s - plus_w, y, x_right - 4.0 * s, y + rows.row];
        let ref_rect = [new_rect[0] - 3.0 * s - ref_w, y, new_rect[0] - 3.0 * s, y + rows.row];
        let host_rect = [4.0 * s, y, (ref_rect[0] - 4.0 * s).max(40.0 * s), y + rows.row];

        let host_lbl = match &ssh_host {
            Some(h) => clip_cols(&format!("ssh:{h} v"), 20),
            None => "Host: local v".to_string(),
        };
        let host_fill = if self.ui.sidebar.host_popup_open || ssh_host.is_some() { 0xFF22_364E } else { 0xFF1A_2432 };
        controls.button(fs, swash, buf, width, height, host_rect, &host_lbl, host_fill, ink, Action::SidebarHost);
        controls.button(fs, swash, buf, width, height, ref_rect, "R", 0xFF1A_2432, ink, Action::SidebarRefresh);
        controls.button(fs, swash, buf, width, height, new_rect, "+", 0xFF21_364B, ink, Action::SidebarNewHere);
        geom.host_rect = Some(host_rect);
        geom.refresh_rect = Some(ref_rect);
        geom.new_here_rect = Some(new_rect);
        y += rows.row + rows.gap;

        // 2. Chats search/filter box
        let f_rect = [4.0 * s, y, x_right - 4.0 * s, y + rows.row];
        controls::fill(buf, width, height, f_rect, if filter_focused { 0xFF1E_2D42 } else { 0xFF16_1E29 });
        if filter_focused {
            controls::fill(buf, width, height, [f_rect[0], f_rect[3] - 1.0, f_rect[2], f_rect[3]], 0xFF56_B4FF);
        }
        let has_clear = filter_focused || !filter.is_empty();
        let clr_w = if has_clear { controls.width(fs, "\u{00d7}") + 10.0 * s } else { 0.0 };
        let f_text = if filter.is_empty() && !filter_focused {
            "Filter chats...".to_string()
        } else if filter_focused {
            format!("Filter: {filter}|")
        } else {
            format!("Filter: {filter}")
        };
        let f_col = if filter.is_empty() && !filter_focused { dim } else { ink };
        controls.text(fs, swash, buf, width, height, f_rect[0] + 6.0 * s, y + 0.5 * s, (f_rect[2] - clr_w - 2.0 * s) as i32, &f_text, f_col);
        let main_f_rect = [f_rect[0], f_rect[1], f_rect[2] - clr_w, f_rect[3]];
        controls.target(main_f_rect, Action::SidebarFilter);
        geom.filter_rect = Some(main_f_rect);
        if has_clear {
            let c_rect = [f_rect[2] - clr_w, f_rect[1], f_rect[2], f_rect[3]];
            controls.text(fs, swash, buf, width, height, c_rect[0] + 4.0 * s, y + 0.5 * s, c_rect[2] as i32, "\u{00d7}", muted);
            controls.target(c_rect, Action::SidebarFilterClear);
            geom.filter_clear_rect = Some(c_rect);
        }
        y = tab_y1 + rows.second + 2.0 * s; // under the block and its line

        // 3. An ssh host's list is of one folder (or Home) of that host: one row says which. This machine's list is of everything and has no row.
        if let Some(host) = &ssh_host {
            let r = [4.0 * s, y, x_right - 4.0 * s, y + lh + 2.0 * s];
            controls::fill(buf, width, height, r, 0xFF1A_293C);
            let place = ssh_place(global_scope, &cwd);
            let avail = (((r[2] - (r[0] + 8.0 * s)).max(32.0)) / (char_w * s)) as usize;
            controls.text(fs, swash, buf, width, height, r[0] + 7.0 * s, y + s, r[2] as i32, &tail_path(&format!("ssh:{host}:{place}"), avail), ink);
            y += lh + 5.0 * s;
        }

        // 5. Chats list cards
        let nav_y = mem_y - lh - 4.0 * s;
        let card_h = chatcard::card_h(s, lh);
        let chats_loading = self.ui.sidebar.chats.loading;
        let chats_err = self.ui.sidebar.chats.error.clone();
        let items = self.ui.sidebar.chats.items.clone();
        let total = self.ui.sidebar.chats.total;
        let page_idx = self.ui.sidebar.chats.page;
        let total_pages = self.ui.sidebar.chats.total_pages();

        if unreachable {
            controls.text(fs, swash, buf, width, height, 6.0 * s, y, x_right as i32, &super::sidebar_render::clip_said("SSH host unreachable.", max_cols), Color::rgb(0xF0, 0x76, 0x76));
        } else if chats_loading && items.is_empty() {
            controls.text(fs, swash, buf, width, height, 6.0 * s, y, x_right as i32, "Loading chats...", muted);
        } else if let Some(ref err) = chats_err.filter(|_| items.is_empty()) {
            super::sidebar_render::said_in_rows(controls, fs, swash, buf, (width, height), [6.0 * s, y, x_right, nav_y], lh, &chats_error_text(err), max_cols);
        } else if items.is_empty() {
            let msg = if filter.trim().is_empty() {
                "(no chats yet)"
            } else {
                "(no matching chats)"
            };
            controls.text(fs, swash, buf, width, height, 6.0 * s, y, x_right as i32, msg, dim);
        } else {
            let mut out_geom = Vec::new();
            for (idx, it) in items.iter().enumerate() {
                if y + card_h > nav_y + 2.0 * s {
                    break;
                }
                let r = [3.0 * s, y, x_right - 3.0 * s, y + card_h - 2.0 * s];
                let is_cur = it.open_session.as_deref().is_some_and(|sid| sid == cur_session);
                let fill = if is_cur {
                    0xFF1F_334B
                } else if idx % 2 == 0 {
                    0xFF15_1E29
                } else {
                    0xFF13_1B25
                };
                controls::fill(buf, width, height, r, fill);
                if is_cur {
                    controls::fill(buf, width, height, [r[0], r[1], r[0] + 3.0 * s, r[3]], 0xFF56_B4FF);
                }

                let state = states.get(idx).copied().unwrap_or(State::None);
                let context = contexts.get(idx).copied().flatten();
                let lost = losts.get(idx).copied().unwrap_or(false);
                let card = chatcard::draw_card(controls, fs, swash, buf, width, height, r, fill, it, state, context, lost, now, s, lh, char_w * s);

                controls.target(r, Action::SidebarChatEntry(idx));
                if let (true, Some(open)) = (context.is_some(), it.open_session.as_ref()) {
                    let c = card.layout.context;
                    controls.target([c[0] - 3.0 * s, r[1], c[2] + 2.0 * s, r[3]], Action::Context(open.clone())); // on top of the card: the square asks what is to be done about the conversation
                }
                if let (true, Some(account)) = (lost, it.account.as_ref()) {
                    controls.target(card.layout.key, Action::SignIn(account.clone())); // on top of the card: the key opens the sign-in of the account, not the chat
                }
                out_geom.push(ChatEntryGeom {
                    index: idx,
                    provider: it.provider.clone(),
                    provider_session: it.provider_session.clone(),
                    account: it.account.clone(),
                    account_label: it.account_label.clone(),
                    title: it.title.clone(),
                    folder: folder_of(it),
                    open_session: it.open_session.clone(),
                    open_state: it.open_state.clone(),
                    running_elsewhere: it.running_elsewhere,
                    card,
                    rect: r,
                });
                y += card_h;
            }
            self.ui.sidebar.chats.entries_geom = out_geom;
        }

        // 6. Full Pagination Footer (`<  Page X/Y (Total)  >`) + Memory Total Line
        if nav_y > tab_y1 + lh * 3.0 {
            let shown_p = page_idx.min(total_pages.saturating_sub(1));
            let has_prev = shown_p > 0;
            let has_next = shown_p + 1 < total_pages;
            let btn_w = controls.width(fs, "<") + 12.0 * s;
            let pv_rect = [4.0 * s, nav_y, 4.0 * s + btn_w, nav_y + lh];
            let nx_rect = [x_right - 4.0 * s - btn_w, nav_y, x_right - 4.0 * s, nav_y + lh];
            controls.button(
                fs,
                swash,
                buf,
                width,
                height,
                pv_rect,
                "<",
                if has_prev { 0xFF20_2E40 } else { 0xFF16_1E28 },
                if has_prev { ink } else { dim },
                Action::SidebarPage(-1),
            );
            controls.button(
                fs,
                swash,
                buf,
                width,
                height,
                nx_rect,
                ">",
                if has_next { 0xFF20_2E40 } else { 0xFF16_1E28 },
                if has_next { ink } else { dim },
                Action::SidebarPage(1),
            );
            let pg_lbl = format!("Page {}/{} ({total})", shown_p + 1, total_pages);
            let pg_w = controls.width(fs, &pg_lbl);
            let pg_x = ((x_right - pg_w) * 0.5).max(pv_rect[2] + 4.0 * s);
            controls.text(fs, swash, buf, width, height, pg_x, nav_y, (nx_rect[0] - 2.0 * s) as i32, &pg_lbl, muted);
            geom.prev_rect = Some(pv_rect);
            geom.next_rect = Some(nx_rect);
        }

        memrow::draw_total(controls, fs, swash, buf, width, height, [4.0 * s, mem_y, x_right - 2.0, nav_y], total_mem, muted);
        self.ui.sidebar.geom = geom;
    }
}

/// The folder a card's session is asked to start in: none for a Home chat; none too for a conversation of `agy` whose folder is gone, which the host brings back in a workspace of its
/// own (`M25-P05`: never in a folder the window picks by guess); the other providers keep the folder the card knows and the host refuses one that is gone, as it always did.
fn resume_folder(entry: &ChatEntry) -> Option<String> {
    let gone = entry.provider == "agy" && !entry.cwd.as_deref().is_some_and(|d| lico_reach::is_dir(std::path::Path::new(d), lico_reach::GLANCE) != Some(false));
    if entry.global || gone { None } else { entry.cwd.clone() }
}

/// The request that opens a Local LLM chat kept on another computer: its record by its name and the computer, nothing of the server (the host reads the note there).
fn kept_there_request(entry: &ChatEntry) -> Value {
    let mut request = json!({"op": "session.create", "kind": "local", "resume_id": entry.provider_session});
    if let Some(host) = &entry.ssh_host {
        request["ssh_host"] = json!(host);
    }
    request
}

/// The place an ssh host's list is of: the Bots address, the host's home (`~`) or its folder (M25-P18: the Bots address was `lico://home`).
fn ssh_place(global_scope: bool, cwd: &str) -> String {
    if global_scope { BOTS_PATH.to_string() } else if cwd.is_empty() { "~".to_string() } else { cwd.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_of_an_ssh_hosts_list_is_the_bots_address_the_hosts_home_or_its_folder() {
        assert_eq!((ssh_place(true, "/srv/x").as_str(), ssh_place(false, "").as_str(), ssh_place(false, "/srv/x").as_str()), ("lico://bots", "~", "/srv/x"));
    }

    #[test]
    fn a_card_is_resumed_in_its_folder_and_only_an_agy_conversation_whose_folder_is_gone_or_a_home_chat_asks_for_none() {
        let here = std::env::temp_dir().to_string_lossy().into_owned();
        let card = |provider: &str, cwd: &str, global: bool| ChatEntry {
            provider: provider.into(),
            provider_session: "c1".into(),
            account: None,
            account_label: None,
            ssh_host: None,
            cwd: Some(cwd.into()),
            global,
            title: String::new(),
            updated_at: 0,
            open_session: None,
            open_state: None,
            running_elsewhere: false,
            subagents: 0,
            deleted: false, archived: false,
        };
        assert_eq!(resume_folder(&card("agy", &here, false)), Some(here.clone()), "a folder that is there is the one");
        assert_eq!(resume_folder(&card("agy", "/no/such/folder/here", false)), None, "agy: the host gives a workspace of its own");
        assert_eq!(resume_folder(&card("claude", "/no/such/folder/here", false)), Some("/no/such/folder/here".into()), "the others ask for the folder the card knows, and the host refuses a gone one");
        assert_eq!(resume_folder(&card("codex", &here, true)), None, "a Bots chat has no folder");
    }

    #[test]
    fn a_host_that_does_not_know_the_operation_is_explained_and_other_codes_are_said_in_words() {
        let text = chats_error_text("unknown_op");
        assert!(text.contains("another build") && text.contains("lico host stop"), "{text}");
        assert_eq!(chats_error_text("folder_missing"), "That folder is not there any more.");
    }

    #[test]
    fn a_conversation_that_cannot_be_archived_is_said_in_words() {
        for code in ["busy", "bot_pinned", "unknown_op", "archive_unwritable"] {
            let words = put_away_error(code);
            assert!(words.ends_with('.') && !words.contains(code), "{code}: {words}");
        }
    }

    #[test]
    fn a_local_llm_chat_kept_on_another_computer_is_asked_for_by_its_record_and_that_computer_and_its_refusals_are_said_in_words() {
        let entry = parse_chat_items(&json!({"items": [{"provider": "local", "provider_session": "s-0123456789abcdef", "ssh_host": "far", "cwd": "/srv/x", "title": "t"}]})).remove(0);
        assert_eq!(kept_there_request(&entry), json!({"op": "session.create", "kind": "local", "resume_id": "s-0123456789abcdef", "ssh_host": "far"}), "no server, no model, no mode: the note there says them");
        for code in ["record_not_found", "record_format", "record_held", "record_unreadable", "ssh_unreachable", "remote_unsupported"] {
            let words = chats_error_text(code);
            assert!(words.ends_with('.') && words.len() > 30 && !words.contains(code), "{code}: {words}");
        }
    }
}
