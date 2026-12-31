//! `M33-P11`: a line of the conversation that says that another session wrote (or, M33-P14, that this one wrote to another) is a link to the Call tab of the two sessions, at that message. The chat keeps the one line (who, when, how much), so
//! that a long message never fills it; the whole text is read in the tab. The line itself seldom carries the number of the call, so the call is the one between this session and the session the line
//! names; and the message in it is the one of that session with the same size and the nearest time.
//! The right-click menu of the chat has the calls of the session as well (`chatmenu.rs`).

use super::panel::sendto::{extract_call_id7, header_look, Look};
use super::transcript::{ROLE_BOX_BOT, ROLE_BOX_TOP, ROLE_PEER_BG, ROLE_USER_BG, STYLE_USER};
use super::App;

/// What the line of a message says of it: the short id of the session that wrote (none when the person had it said), when, and how much
/// (of the words of the person: `VIA` when they were said in the conversation of one of the two, nothing when they were said in the Call tab).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    pub peer: Option<String>,
    pub minute: i32,
    pub size: String,
}

const VIA: &str = "via";

fn minute_of(clock: &str) -> Option<i32> {
    let (h, m) = clock.split_once(':')?;
    Some(h.parse::<i32>().ok()? * 60 + m.parse::<i32>().ok()?)
}

fn short_id(word: &str, first: char) -> bool {
    word.len() == 7 && word.starts_with(first) && word[1..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The message a header line stands for; none for a line that is no header of a session.
pub(crate) fn spot_of(line: &str) -> Option<Spot> {
    if !matches!(header_look(line)?, Look::Session(_) | Look::Sent(_)) {
        return None;
    }
    let body = line.strip_suffix(']')?;
    let by_the_person = [">> [\u{21c4} call '", ">> [lico call '"].iter().any(|lead| line.starts_with(lead)); // (what the person had said in the call: it names a session that did not write it)
    let peer = body.split('(').filter_map(|part| part.split_once(')')).map(|(word, _)| word).find(|word| short_id(word, 's') && !by_the_person).map(str::to_string);
    let parts: Vec<&str> = body.split(" | ").collect();
    let at = parts.iter().position(|p| p.len() == 5 && minute_of(p).is_some())?;
    let said = if body.contains("| from 'Owner' (c") { "" } else { VIA };
    let size = parts[at + 1..].iter().find(|p| p.contains(" B") || p.contains("iB")).map_or(String::new(), |p| p.to_string());
    Some(Spot { peer, minute: minute_of(parts[at])?, size: if by_the_person { said.into() } else { size } })
}

/// The head of what the person said in a call, as the Call tab writes it: `>> [Owner | 14:02]`.
fn person_spot(line: &str) -> Option<Spot> {
    let (who, clock) = line.strip_prefix(">> [")?.strip_suffix(']')?.rsplit_once(" | ")?;
    (clock.len() == 5).then_some(())?;
    Some(Spot { peer: None, minute: minute_of(clock)?, size: if who.contains(" via ") { VIA.into() } else { String::new() } })
}

/// What the person said in a call is theirs, also after a message of an agent (whose card would go on over it), and each message is a block of its own.
pub(crate) fn the_person_speaks(call: &mut [(usize, i64, String, u16)]) {
    let mut theirs = false;
    for at in 0..call.len() {
        let first = person_spot(&call[at].2).is_some();
        theirs = first || theirs && call[at].2.starts_with(">>") && header_look(&call[at].2).is_none();
        if theirs {
            if first && at > 0 && call[at - 1].3 & ROLE_PEER_BG != 0 {
                call[at - 1].3 |= ROLE_BOX_BOT; // the card before it ends here
            }
            call[at].3 = STYLE_USER | ROLE_USER_BG | if first { ROLE_BOX_TOP } else { 0 };
        }
    }
}

/// The time between two clock times, over midnight as well.
fn apart(a: i32, b: i32) -> i32 {
    let d = (a - b).abs();
    d.min(1440 - d)
}

/// Which of the messages of a call `spot` stands for: of the same session, the same size within a minute or two; else the nearest time; the later of two that are alike.
pub(crate) fn nearest(spot: &Spot, heads: &[(usize, Spot)]) -> Option<usize> {
    heads
        .iter()
        .filter(|(_, h)| spot.peer.is_none() || h.peer == spot.peer)
        .min_by_key(|(line, h)| {
            let far = apart(h.minute, spot.minute);
            let rank = match (far <= 2, h.size == spot.size) {
                (true, true) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (false, false) => 3,
            };
            (rank, far, std::cmp::Reverse(*line))
        })
        .map(|(line, _)| *line)
}

impl App {
    /// The calls of a session, the one that runs first and then the newest first: the id of the call, and the name of the other session.
    pub(crate) fn calls_of(&self, session: &str) -> Vec<(String, String)> {
        let mut found: Vec<_> = self.ui.sidebar.calls.summaries.iter().filter(|c| c.session_a == session || c.session_b == session).collect();
        found.sort_by_key(|c| std::cmp::Reverse((c.active, c.updated_at)));
        found.into_iter().map(|c| (c.call_id.clone(), if c.session_a == session { c.label_b.clone() } else { c.label_a.clone() })).collect()
    }

    /// The short ids whose lines are links in this conversation: the calls of the session and the sessions it talked to.
    pub(crate) fn call_marks(&self) -> Vec<String> {
        let mine = self.ui.sidebar.calls.summaries.iter().filter(|c| c.session_a == self.session || c.session_b == self.session);
        mine.flat_map(|c| [&c.call_id, if c.session_a == self.session { &c.session_b } else { &c.session_a }]).map(|id| id.chars().take(7).collect()).collect()
    }

    /// The header of the block of another session that holds the line `raw_idx`.
    fn header_over(&self, raw_idx: usize) -> Option<String> {
        let view = self.view.as_ref()?;
        for i in (0..=raw_idx).rev() {
            let (_, line) = view.lines.get(i)?;
            if !([">>", "<<"].contains(&line.as_str()) || line.starts_with(">> ") || line.starts_with("<< ")) {
                return None;
            }
            if header_look(line).is_some() {
                return Some(line.clone());
            }
        }
        None
    }

    /// The row of the session that wrote the line `raw_idx` of the call in front, whose folder the names in it are of; for a line of the person, or none, the first of the two that is there.
    pub(crate) fn call_speaker(&self, raw_idx: Option<usize>) -> Option<&super::ui::Row> {
        let id = self.ui.calls.active_call.as_ref()?;
        let summary = self.ui.sidebar.calls.summaries.iter().find(|c| &c.call_id == id);
        let detail = self.ui.calls.details.get(id);
        let (a, b) = detail.map(|d| (&d.session_a, &d.session_b)).or_else(|| summary.map(|c| (&c.session_a, &c.session_b)))?;
        let who = raw_idx.and_then(|raw| self.header_over(raw)).and_then(|head| spot_of(&head)).and_then(|spot| spot.peer);
        let row = |of: &String| self.ui.rows.iter().find(|r| &r.session == of);
        let wrote = |of: &&String| who.as_deref().is_some_and(|peer| of.starts_with(peer));
        [a, b].into_iter().find(wrote).and_then(row).or_else(|| row(a)).or_else(|| row(b))
    }

    /// A stationary click on line `raw_idx` of a conversation: when the line, or the header over it, says that another session wrote, the Call tab of the two opens at that message.
    pub(crate) fn try_jump_call_from_line(&mut self, raw_idx: usize) -> bool {
        if self.active_call_open() || self.ui.panel.is_some() || self.session.is_empty() {
            return false;
        }
        let Some(head) = self.header_over(raw_idx) else { return false };
        let Some(mut spot) = spot_of(&head) else { return false };
        let named = extract_call_id7(&head);
        let calls = &self.ui.sidebar.calls.summaries;
        let found = calls.iter().find(|c| named.is_some_and(|id| c.call_id.starts_with(id))).or_else(|| {
            let peer = spot.peer.as_deref()?;
            let other = |c: &&super::sidebar_calls::CallSummaryItem| (c.session_a == self.session && c.session_b.starts_with(peer)) || (c.session_b == self.session && c.session_a.starts_with(peer));
            calls.iter().filter(other).max_by_key(|c| c.updated_at)
        });
        let Some(id) = found.map(|c| c.call_id.clone()) else { return false };
        if matches!(header_look(&head), Some(Look::Sent(_))) {
            spot.peer = Some(self.session.chars().take(7).collect()); // the line names whom it was sent to; in the call it is a message of this session
        }
        self.ui.sel = None;
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.open_call_tab(&id);
        self.ui.calls.go_to = Some(spot);
        self.go_to_message();
        self.ui.flash = Some("Opened Call Room.".into());
        true
    }

    /// The message that was clicked stands at the top of the tab, marked; the place is looked for again when the host has sent the call (what is held may be older than the message).
    pub(crate) fn go_to_message(&mut self) {
        let (Some(spot), Some(view)) = (self.ui.calls.go_to.as_ref(), self.view.as_ref()) else { return };
        let heads: Vec<(usize, Spot)> = view.lines.iter().enumerate().filter_map(|(i, (_, line))| Some((i, spot_of(line).or_else(|| person_spot(line))?))).collect();
        let Some(first) = nearest(spot, &heads) else { return };
        let len = view.lines.len();
        let last = view.lines.iter().skip(first + 1).position(|(_, line)| !(line == ">>" || line.starts_with(">> ")) || line.starts_with(">> [")).map_or(len, |n| first + 1 + n) - 1;
        let (rows, cols) = (self.ui.fill.0.saturating_sub(2), self.ui.fill.1); // (two rows of what was before it: the first row of a frame may be cut)
        let (mut used, mut end) = (0, first);
        while end < len && used < rows.max(8) {
            used += super::ui::display_cols(&view.lines[end].1).div_ceil(cols.max(20)).max(1);
            end += 1;
        }
        if used > rows.max(8) && end > first + 1 {
            end -= 1; // (the last one would push the head of the message off the screen)
        }
        (self.ui.scroll, self.ui.scroll_cut) = (len - end, 0);
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.sel = Some((first, last));
        self.ui.composed = None;
        self.dirty = true;
    }

    /// The line of the chat's menu: the only call opens, of several the menu asks which.
    pub(crate) fn calls_choose(&mut self, at: (f32, f32)) {
        let calls = self.calls_of(&self.session.clone());
        match calls.as_slice() {
            [] => {}
            [(id, _)] => self.open_call_tab(&id.clone()),
            many => self.ui.chatmenu = Some(super::chatmenu::ChatMenu::of_calls(at, &many[..many.len().min(MOST)])),
        }
        self.dirty = true;
    }
}

/// How many calls the menu shows: the newest ones (the others are reached from their lines in the conversation).
const MOST: usize = 12;

/// Whether the text of a row on the screen names one of `marks`: it is then a link.
pub(crate) fn names_a_call(text: &str, marks: &[String]) -> bool {
    (text.contains(">> [") || text.contains("<< [")) && marks.iter().any(|m| text.contains(&format!("({m})")) || text.contains(&format!("| call {m} ")))
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/call_link_tests.rs"]
mod tests;
