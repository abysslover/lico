//! `M25-P37b`: the slide switch on the tab of a Bot (the owner's words of 2026-12-01: a horizontal slide bar, not a toggle button, always seen, right of the tab's title and before its close
//! cross; slid to the right the session is pinned, slid back it is not).
//!
//! The host does the work (`bot.pin` of a session that is there moves it into the folder and keeps it alive, `bot.unpin` lets it go and moves it back, `ipc/bots_ops.rs`); this file is the window's
//! side of it: which tabs carry the switch, where it is drawn, what a click on it asks, what a refusal says, and in what order the pinned Bots stand among the tabs (first, the newest pin first; an
//! unpinned session does not go back to the place it had among the tabs, it takes the place of any other tab of its kind). The picture is drawn with the window's own boxes, so both themes and every
//! scale follow the other controls.

use serde_json::{json, Value};

use super::controls::{self, Action, Rect};
use super::ui::Row;
use super::App;

const CALL_SECONDS: u64 = 30; // a pin stops the program and brings it back in the folder: as long as the other calls that start a program

/// Whether the tab of the session carries the switch: a session of the Bots place (no folder, no worktree) and a pinned Bot. A local session is no Bot (it has no program of a provider to pin), and a
/// session in a folder that is no Bot's is not offered the switch (the tool `bot` is not offered to it either, `tools.rs`).
pub(crate) fn has_switch(row: &Row) -> bool {
    row.provider != "local" && (!row.bot.is_empty() || row.is_global())
}

pub(crate) fn is_pinned(row: &Row) -> bool {
    !row.bot.is_empty()
}

/// The sessions of `rows` that are pinned Bots, in the order of the tabs: the newest pin first (a pin made in the same second is told apart by the session's id, so the order never flickers).
pub(crate) fn pinned_first<'a>(rows: impl Iterator<Item = &'a Row>) -> Vec<String> {
    let mut pinned: Vec<(u64, &str)> = rows.filter(|r| is_pinned(r)).map(|r| (r.bot_pinned_at, r.session.as_str())).collect();
    pinned.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    pinned.into_iter().map(|(_, id)| id.to_string()).collect()
}

/// Where the switch is: `hit` the box a click is tested against (the whole height of the tab, a little wider than the picture, so that it is easy to hit), `track` the bar, `knob` the round part that
/// slides, to the right when the session is pinned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub hit: Rect,
    pub track: Rect,
    pub knob: Rect,
}

/// The width the switch takes on a tab at scale `s`: the bar and the gap that separates it from the title and from the cross.
pub(crate) fn room(s: f32) -> f32 {
    track_w(s) + 8.0 * s
}

fn track_w(s: f32) -> f32 {
    26.0 * s
}

/// The switch in the tab that spans `y0..y1`, with its right edge at `x1` (the left edge of the close cross, less the gap).
pub(crate) fn place(x1: f32, y0: f32, y1: f32, s: f32, pinned: bool) -> Place {
    let h = (14.0 * s).min((y1 - y0 - 4.0 * s).max(6.0));
    let cy = (y0 + y1) / 2.0;
    let track = [x1 - track_w(s), cy - h / 2.0, x1, cy + h / 2.0];
    let pad = 2.0 * s;
    let d = h - 2.0 * pad;
    let knob_x = if pinned { track[2] - pad - d } else { track[0] + pad };
    let knob = [knob_x, track[1] + pad, knob_x + d, track[3] - pad];
    Place { hit: [track[0] - 2.0 * s, y0, track[2] + 2.0 * s, y1], track, knob }
}

/// A box with round ends (a disc when it is as wide as high): one row of pixels at a time, each cut in by what the circle leaves out.
fn pill(buf: &mut [u32], width: usize, height: usize, r: Rect, colour: u32) {
    let h = r[3] - r[1];
    let radius = h / 2.0;
    let rows = h.ceil() as i32;
    for i in 0..rows {
        let y = r[1] + i as f32;
        let dy = (i as f32 + 0.5 - h / 2.0).abs().min(radius);
        let cut = radius - (radius * radius - dy * dy).sqrt();
        controls::fill(buf, width, height, [r[0] + cut, y, r[2] - cut, (y + 1.0).min(r[3])], colour);
    }
}

/// The bar of a session that is pinned is green (the colour of the tab's mark of a Bot), the bar of one that is not is grey; the knob is the light of the tab's text.
pub(crate) const ON: u32 = 0xFF3F_BF9F;
pub(crate) const OFF: u32 = 0xFF3A_4656;
pub(crate) const KNOB: u32 = 0xFFEC_F1F8;

pub(crate) fn draw(buf: &mut [u32], width: usize, height: usize, p: &Place, pinned: bool) {
    pill(buf, width, height, p.track, if pinned { ON } else { OFF });
    pill(buf, width, height, p.knob, KNOB);
}

/// What a click on the switch of `row` asks of the host: the Bot is let go when the session is pinned, else the session is pinned in `folder` (the folder the left side shows; none: the host takes the
/// folder the person used last).
pub(crate) fn request_for(row: &Row, folder: Option<&str>) -> Value {
    if is_pinned(row) {
        return json!({"op": "bot.unpin", "bot": format!("lico://bot/{}", row.bot)});
    }
    let mut request = json!({"op": "bot.pin", "session": row.session, "generation": row.generation});
    if let Some(dir) = folder.filter(|d| !d.is_empty()) {
        request["dir"] = json!(dir);
    }
    request
}

/// What the line after the header says when the host did not do it (`ui.flash`, until the next press), in a few words of the person's own.
pub(crate) fn words(pin: bool, code: &str) -> String {
    let what = if pin { "Pin" } else { "Unpin" };
    let why = match code {
        "busy" => "wait until the answer is done".to_string(),
        "bot_exists" => "this folder has a Bot already".to_string(),
        "folder_missing" => "open a folder on the left first".to_string(),
        "option_unavailable" => "a session in a git worktree or on another machine cannot move; it is not moved".to_string(),
        "session_exited" => "the session has ended".to_string(),
        "read_only" | "held" => "another program is driving this conversation".to_string(),
        "unknown_session" | "unknown_bot" => "the session is gone".to_string(),
        "stale_generation" | "generation_mismatch" => "the session has changed; try again".to_string(),
        "host_unreachable" | "host_timeout" => "the host did not answer in time".to_string(),
        other => lico_gui_primitives::words::clause(other),
    };
    format!("{what}: {why}")
}

impl App {
    /// The folder the left side shows, for a pin: the folder the Directories list is on, on this machine (also while the Bots entry above it is the one lit: the list below still shows a folder, and
    /// the owner's words are that a pin goes into the current directory); none when the side is hidden, is on an ssh host or has no folder.
    fn bot_folder(&self) -> Option<String> {
        let sb = &self.ui.sidebar;
        (self.sidebar_shown() && sb.ssh_host.is_none() && !sb.cwd.is_empty()).then(|| sb.cwd.clone())
    }

    /// A click on the switch of a tab (`Action::BotSwitch`); false for any other action.
    pub(crate) fn bot_switch_click(&mut self, action: &Action) -> bool {
        let Action::BotSwitch(id) = action else { return false };
        let Some(row) = self.ui.rows.iter().find(|r| &r.session == id).cloned() else { return true };
        let request = request_for(&row, self.bot_folder().as_deref());
        let reply = self.host_call_within(request, CALL_SECONDS);
        self.dirty = true;
        if reply["ok"] != json!(1) {
            self.ui.flash = Some(words(!is_pinned(&row), reply["error"].as_str().unwrap_or("unknown")));
            return true;
        }
        self.send("{\"op\":\"status\"}"); // the tab slides and takes its place when the host's list says so
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(session: &str, provider: &str, cwd: &str, bot: &str, at: u64) -> Row {
        Row { session: session.into(), provider: provider.into(), cwd: cwd.into(), bot: bot.into(), bot_pinned_at: at, generation: 4, ..Default::default() }
    }

    #[test]
    fn the_switch_is_on_the_tabs_of_the_bots_place_and_of_the_pinned_bots_and_on_no_other() {
        assert!(has_switch(&row("a", "claude", "", "", 0)), "a session of the Bots place");
        assert!(has_switch(&row("b", "codex", "", "", 0)) && has_switch(&row("c", "agy", "", "", 0)), "of any program; the host says what it cannot move yet");
        assert!(has_switch(&row("d", "claude", "/w/api", "0123456789ab", 5)), "a pinned Bot, in its folder");
        assert!(!has_switch(&row("e", "claude", "/w/api", "", 0)), "a session in a folder that is no Bot's");
        assert!(!has_switch(&row("f", "local", "", "", 0)), "a local session is no Bot");
        let worktree = Row { worktree_repo: "/w/repo".into(), ..row("g", "claude", "", "", 0) };
        assert!(!has_switch(&worktree), "a worktree session has no Bots place to go back to");
    }

    #[test]
    fn the_pinned_bots_stand_first_the_newest_pin_first_and_the_rest_keep_no_place() {
        let rows = vec![row("s1", "claude", "", "", 0), row("s2", "claude", "/a", "bbbbbbbbbbbb", 20), row("s3", "claude", "/b", "cccccccccccc", 30), row("s4", "claude", "/c", "dddddddddddd", 20)];
        assert_eq!(pinned_first(rows.iter()), vec!["s3", "s2", "s4"], "newest pin first; the same second by the id of the session");
        assert!(pinned_first(rows[..1].iter()).is_empty());
    }

    #[test]
    fn a_click_asks_the_host_to_pin_in_the_folder_on_the_left_or_to_let_the_bot_go() {
        let free = row("s1", "claude", "", "", 0);
        assert_eq!(request_for(&free, Some("/w/api")), json!({"op": "bot.pin", "session": "s1", "generation": 4, "dir": "/w/api"}));
        assert_eq!(request_for(&free, None), json!({"op": "bot.pin", "session": "s1", "generation": 4}), "no folder shown: the host takes the folder the person used last");
        assert_eq!(request_for(&free, Some("")), json!({"op": "bot.pin", "session": "s1", "generation": 4}), "an empty folder is no folder");
        let pinned = row("s2", "claude", "/w/api", "0123456789ab", 5);
        assert_eq!(request_for(&pinned, Some("/elsewhere")), json!({"op": "bot.unpin", "bot": "lico://bot/0123456789ab"}), "the folder on the left does not matter for letting go");
    }

    #[test]
    fn a_refusal_says_in_a_line_what_the_person_can_do_and_an_unknown_one_says_its_code() {
        for code in ["busy", "bot_exists", "folder_missing", "option_unavailable", "session_exited", "read_only", "unknown_session", "stale_generation", "host_timeout"] {
            let line = words(true, code);
            assert!(line.starts_with("Pin: ") && !line.contains(code), "{code}: {line}");
        }
        assert_eq!(words(false, "busy"), "Unpin: wait until the answer is done");
        assert_eq!(words(true, "odd_code"), "Pin: something went wrong (odd_code)");
    }

    #[test]
    fn the_switch_lies_in_the_tab_between_the_title_and_the_cross_and_the_knob_in_its_bar_at_every_scale() {
        for s in [1.0f32, 1.5, 2.0] {
            let (y0, y1) = (4.0 * s, 26.0 * s);
            let x1 = 300.0 * s;
            let (off, on) = (place(x1, y0, y1, s, false), place(x1, y0, y1, s, true));
            assert_eq!(off.track, on.track, "the bar stays; only the knob slides");
            assert!(off.track[2] <= x1 && off.track[2] - off.track[0] == 26.0 * s, "{s}: the bar ends where the room ends");
            assert!(off.track[1] >= y0 && off.track[3] <= y1, "{s}: the bar is in the tab");
            assert!(off.hit[1] == y0 && off.hit[3] == y1 && off.hit[0] < off.track[0] && off.hit[2] > off.track[2], "{s}: the box of a click is the whole height of the tab");
            for p in [off, on] {
                assert!(p.knob[0] >= p.track[0] && p.knob[2] <= p.track[2] && p.knob[1] >= p.track[1] && p.knob[3] <= p.track[3], "{s}: the knob is in the bar");
                assert!((p.knob[2] - p.knob[0] - (p.knob[3] - p.knob[1])).abs() < 0.01, "{s}: a round knob");
            }
            assert!(on.knob[0] > off.knob[0], "{s}: pinned is the right");
            assert!(room(s) > off.track[2] - off.track[0], "{s}: the room keeps a gap beside the bar");
        }
    }

    #[test]
    fn the_bar_is_green_when_pinned_and_grey_when_not_and_the_knob_is_on_the_side_of_the_state() {
        let (w, h) = (60usize, 24usize);
        let at = |pinned: bool| {
            let mut buf = vec![0xFF13_1A23u32; w * h];
            let p = place(50.0, 2.0, 22.0, 1.0, pinned);
            draw(&mut buf, w, h, &p, pinned);
            (buf, p)
        };
        let (on, pon) = at(true);
        let (off, poff) = at(false);
        let px = |buf: &[u32], x: f32, y: f32| buf[(y as usize) * w + x as usize];
        let (cy, left, right) = (pon.track[1] + (pon.track[3] - pon.track[1]) / 2.0, pon.track[0] + 4.0, pon.track[2] - 4.0);
        assert_eq!((px(&on, left, cy), px(&on, right, cy)), (ON, KNOB), "pinned: the bar on the left, the knob on the right");
        assert_eq!((px(&off, left, cy), px(&off, right, cy)), (KNOB, OFF), "not pinned: the knob on the left, the bar on the right");
        assert_ne!(pon.knob, poff.knob);
    }
}
