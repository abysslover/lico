//! What a session is told when it goes on in an empty context (`session.renew`, M31-P07v): in the form of the owner's own start script, the header of the hand-over, the documents of the folder, the
//! tools used last and the last turns, not the whole conversation. Pure: the records and the texts of the documents come in, the words go out. The person's words and the program's are indented, so
//! that no line of them begins like a header of the host.

use lico_text::leads;

use super::{clip, kind_of, one_line, program, Kind};

/// How many of the last sayings are handed over, and how much of each: the person's from its beginning, the program's from its end (where its conclusion is).
pub const SAYINGS: usize = 12;
pub const SAID_CHARS: usize = 1200;
/// How many different tools used last are named.
pub const TOOLS: usize = 8;
const TOOL_CHARS: usize = 120;
/// How much of a document of the folder is shown.
pub const EXCERPT_CHARS: usize = 360;
/// What a conversation that goes on by itself is told of the last sayings, in tokens as `weight` counts them (a program may count about twice as many for Korean), and the most of one saying. It is little on
/// purpose (M33-P57): the folder is the same one and holds the work, so only what was said last is in no other place.
pub const BY_ITSELF: usize = 4_000;
const ONE_SAYING: usize = 1_500;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Who {
    Person,
    Program,
}

/// Whether the end of a conversation left unfinished work behind (a failed turn or an unanswered input), without an explicit stop by the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interrupted {
    None,
    Failed,
    Unanswered,
}

impl Interrupted {
    pub fn any(self) -> bool {
        self != Interrupted::None
    }
}

fn is_note(text: &str, tag: &str) -> bool {
    text.strip_prefix(tag).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

fn is_status_note(text: &str) -> bool {
    text.starts_with("[compacted]")
        || text.starts_with("[not compacted]")
        || text.starts_with("[new context]")
        || text.starts_with("[after the summary]")
        || text.starts_with("⚠ agent executor error")
        || is_note(text, "[account issue]")
        || is_note(text, "[turn failed]")
        || is_note(text, "[turn stopped]")
        || is_note(text, "[turn interrupted]")
        || is_note(text, "[error]")
        || is_note(text, "[input refused]")
}

fn opens_notice(records: &[(i64, Vec<u8>)], at: usize) -> bool {
    records.get(at).is_some_and(|(_, line)| String::from_utf8_lossy(line).lines().next().unwrap_or("").trim_end().ends_with("| new context]"))
}

fn is_host_command(records: &[(i64, Vec<u8>)], at: usize) -> bool {
    let Some((_, data)) = records.get(at) else { return false };
    let line = String::from_utf8_lossy(data);
    let first = line.lines().next().unwrap_or("").trim();
    let Some(rest) = first.strip_prefix(">>").map(str::trim_start) else { return false };
    let cmd = rest.split_whitespace().next().unwrap_or("");
    matches!(cmd, "/compact" | "/goal" | "/persistent" | "/rename" | "/clear")
}

fn scan_tail(records: &[(i64, Vec<u8>)], before: Interrupted) -> Interrupted {
    let mut closed = false; // explicit `[session closed]` drops waiting inputs, while an earlier `[turn failed]` still counts as unfinished
    for i in (0..records.len()).rev() {
        let cleaned = leads::agent_text(&String::from_utf8_lossy(&records[i].1)).text;
        let text = cleaned.trim();
        if text.is_empty() {
            continue;
        }
        if is_note(text, "[turn failed]") || is_note(text, "[input refused]") {
            return Interrupted::Failed;
        }
        if is_note(text, "[turn completed]") || is_note(text, "[turn stopped]") || is_note(text, "[turn interrupted]") {
            return Interrupted::None;
        }
        if text == "[session closed]" {
            closed = true;
            continue;
        }
        if closed {
            continue;
        }
        if text == "[peer reply]" || text == "[peer turn started]" {
            return Interrupted::Unanswered;
        }
        if matches!(text, "[person]" | "[voice]") && !is_host_command(records, i + 1) {
            return Interrupted::Unanswered;
        }
        if text == "[host notice]" && records.get(i + 1).is_some() && !opens_notice(records, i + 1) {
            return Interrupted::Unanswered;
        }
    }
    if closed && before == Interrupted::Unanswered { Interrupted::None } else { before }
}

/// Whether `records` ends with unfinished work: a failed turn before any completed/stopped turn, or an unanswered person message, peer reply, or non-opening host notice.
pub fn unfinished(records: &[(i64, Vec<u8>)]) -> Interrupted {
    scan_tail(records, Interrupted::None)
}

/// Updates an earlier `unfinished` result with records appended after it was computed.
pub fn unfinished_since(before: Interrupted, since: &[(i64, Vec<u8>)]) -> Interrupted {
    scan_tail(since, before)
}

/// The end of a conversation, as a hand-over needs it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Last {
    pub said: Vec<(Who, String)>,
    pub tools: Vec<String>,
}

/// The last sayings of the records and the tools used last, oldest first. A notice of the host and the notes of the life of a session are no saying; sayings of one side in a row are one.
pub fn last(records: &[(i64, Vec<u8>)]) -> Last {
    let mut out = whole(records);
    let from = out.said.len().saturating_sub(SAYINGS);
    out.said.drain(..from);
    for (who, text) in &mut out.said {
        *text = match who {
            Who::Person => clip(text, SAID_CHARS),
            Who::Program => tail(text, SAID_CHARS),
        };
    }
    out
}

/// About how many tokens a text is: four letters of the Latin alphabet, or a little more than one of any other script.
fn weight(text: &str) -> usize {
    let plain = text.bytes().filter(u8::is_ascii).count();
    (plain + 3 * (text.chars().count() - plain)).div_ceil(4)
}

/// The newest sayings that fit in `room` tokens, oldest first, each whole when it is no longer than `ONE_SAYING`: what a conversation is told that goes on by itself (M33-P17).
/// When other sessions wrote so much since that no words of the person are among them, the last ones the person said come first.
pub fn recent(records: &[(i64, Vec<u8>)], room: usize) -> Last {
    let mut out = whole(records);
    let mut left = room;
    let mut from = out.said.len();
    for (who, text) in out.said.iter_mut().rev() {
        if weight(text) > ONE_SAYING {
            let chars = text.chars().count() * ONE_SAYING / weight(text);
            *text = if *who == Who::Person { clip(text, chars) } else { tail(text, chars) };
        }
        let Some(rest) = left.checked_sub(weight(text)) else { break };
        (left, from) = (rest, from - 1);
    }
    let is_the_persons = |(who, text): &(Who, String)| *who == Who::Person && of_the_person(text);
    if room > 0 && !out.said[from..].iter().any(is_the_persons) {
        if let Some(at) = out.said[..from].iter().rposition(is_the_persons) {
            from -= 1;
            let words = clip(&out.said[at].1, SAID_CHARS);
            out.said[from] = (Who::Person, words);
        }
    }
    out.said.drain(..from);
    out
}

/// What was said after a hand-over was made, oldest first: the newest sayings of the program that fit in `room` tokens, and of the person's as many again, each message by itself. A message of the person is never
/// pushed out by a long answer of the program, or by a long message before it. A notice of the host (the answer to a decision card, an approval) is told as a message of the person's side: it was given as an input,
/// and nobody gives it again. Only the words that began a conversation are none (M36-P02).
pub fn since_then(records: &[(i64, Vec<u8>)], room: usize) -> Last {
    const NOTICE: &[u8] = b"[host notice]";
    let opens = |line: &[u8]| String::from_utf8_lossy(line).trim_end().ends_with("| new context]");
    let messages = records.chunk_by(|_, next| next.1 != b"[person]" && next.1 != b"[voice]" && next.1 != NOTICE);
    let told = messages.map(|some| if some[0].1 == NOTICE && !some.get(1).is_some_and(|(_, line)| opens(line)) { &some[1..] } else { some });
    let mut out = Last { said: told.flat_map(|some| whole(some).said).collect(), tools: Vec::new() };
    let mut left = [room, room]; // (the person's, the program's)
    for (who, text) in out.said.iter_mut().rev() {
        let room = &mut left[usize::from(*who == Who::Program)];
        let (heavy, most) = (weight(text), ONE_SAYING.min(*room));
        if heavy > most {
            let chars = text.chars().count() * most / heavy;
            *text = if *who == Who::Person { clip(text, chars) } else { tail(text, chars) };
        }
        if most == 0 { text.clear(); }
        *room -= heavy.min(most);
    }
    out.said.retain(|(_, text)| !text.is_empty());
    out
}

fn whole(records: &[(i64, Vec<u8>)]) -> Last {
    let mut out = Last::default();
    let mut notice = false; // the lines of a notice of the host are written as an input is
    for (_, data) in records {
        let cleaned = leads::agent_text(&String::from_utf8_lossy(data)).text;
        let text = cleaned.trim_matches('\n');
        if text.trim().is_empty() {
            continue;
        }
        let kind = kind_of(text);
        if kind != Kind::User {
            notice = text == "[host notice]";
        }
        match kind {
            Kind::Control => {}
            Kind::User if notice => {}
            Kind::User => add(&mut out.said, Who::Person, &text.lines().map(|l| l.strip_prefix(">>").unwrap_or(l).trim_start()).collect::<Vec<_>>().join("\n")),
            Kind::Tool => {
                let head = clip(text.lines().next().unwrap_or(""), TOOL_CHARS);
                if head.starts_with('$') || head.starts_with("[tool") {
                    out.tools.retain(|t| *t != head);
                    out.tools.push(head);
                }
            }
            Kind::Other if is_status_note(text) => {}
            Kind::Other => add(&mut out.said, Who::Program, text),
        }
    }
    let from = out.tools.len().saturating_sub(TOOLS);
    out.tools.drain(..from);
    out
}

fn add(said: &mut Vec<(Who, String)>, who: Who, text: &str) {
    match said.last_mut() {
        Some((last, all)) if *last == who => {
            if who == Who::Program && (all == text || all.strip_suffix(text).is_some_and(|head| head.ends_with('\n'))) {
                return;
            }
            all.push('\n');
            all.push_str(text);
        }
        _ => said.push((who, text.to_string())),
    }
}

impl Last {
    /// Keeps the newest sayings that fit in `chars` together (a local model holds little); the newest is always there, cut when it must be.
    pub fn fit(&mut self, chars: usize) {
        let mut room = chars;
        let kept = self.said.iter().rev().take_while(|(_, text)| {
            let long = text.chars().count();
            let fits = long <= room;
            room = room.saturating_sub(long);
            fits
        });
        let from = self.said.len() - kept.count().max(1).min(self.said.len());
        self.said.drain(..from);
        if let Some((_, text)) = self.said.last_mut() {
            *text = tail(text, chars);
        }
    }
}

fn tail(text: &str, chars: usize) -> String {
    let all = text.chars().count();
    if all <= chars { text.to_string() } else { format!("...{}", text.chars().skip(all - chars).collect::<String>()) }
}

/// The swarm of agy that the earlier conversation was (M33-P40), its texts on one line each.
pub struct Swarm {
    pub title: String,
    pub goal: String,
    /// One line for each worker that was not ended.
    pub workers: Vec<String>,
    /// What the person asked for with `/swarm`, the oldest first.
    pub asked: Vec<String>,
    /// The file of what the members wrote to each other.
    pub board: Option<String>,
}

/// The command that makes a conversation of agy the coordinator of a swarm: only as the first word of a message (measured with agy 1.6.4: in the middle of one it is a word like any other).
const SWARM: &str = "/swarm";
/// How many of the person's messages with that word are told.
const ASKED: usize = 3;

/// Whether the person said it: what another session or Lico wrote begins with a header of the host.
pub(crate) fn of_the_person(text: &str) -> bool {
    !["[from session ", "[peer reply from ", "[lico call ", "[from lico "].iter().any(|lead| text.starts_with(lead))
}

/// The messages in which the person asked for a swarm; what another session or Lico wrote is none.
pub fn asked_for_a_swarm(records: &[(i64, Vec<u8>)]) -> Vec<String> {
    let names_it = |text: &str| text.split(|c: char| c.is_whitespace() || matches!(c, '(' | '"' | '\'' | '`')).any(|w| w.strip_prefix(SWARM).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))));
    let mut out: Vec<String> = whole(records).said.into_iter().filter(|(who, text)| *who == Who::Person && of_the_person(text) && names_it(text)).map(|(_, text)| clip(&text, SAID_CHARS)).collect();
    out.drain(..out.len().saturating_sub(ASKED));
    out
}

fn swarm_words(swarm: &Swarm, now: &str, same: bool) -> String {
    let mut out = if same {
        "\nThis conversation is a swarm, and you are its coordinator. Its workers go on, and what they write comes to you as always: do not add them again.\n".to_string()
    } else if now == "agy" {
        "\nThe earlier conversation was a swarm, and the person did not end it: this one is a swarm too, and you are its coordinator. Its workers ended with the earlier program, and a new swarm begins with none. When work stands open, add workers for it now, with the same names and models, and give each a brief that holds all it needs. When none does, add none: the next work the person or another session gives you goes to the swarm. Do not ask whether to go on as a swarm.\n".to_string()
    } else {
        "\nThe earlier conversation was a swarm of agy: it gave its work to workers that ran side by side, and the person did not end that. Its workers ended with it. Go on in the same way with the sub-agents you have.\n".to_string()
    };
    for (what, text) in [("The swarm", &swarm.title), ("Its goal", &swarm.goal)] {
        if !text.is_empty() {
            out.push_str(&format!("{what}: {}\n", one_line(text, SAID_CHARS)));
        }
    }
    if !swarm.workers.is_empty() {
        out.push_str(&format!("Its workers:\n{}", indented(&swarm.workers.join("\n"))));
    }
    if !swarm.asked.is_empty() {
        out.push_str(&format!("What the person said of it, the oldest first:\n{}", indented(&swarm.asked.join("\n---\n"))));
    }
    if let Some(board) = &swarm.board {
        out.push_str(&format!("The board of that swarm is in {}. Search it when something is missing.\n", one_line(board, 1024)));
    }
    out
}

/// What the program is given in front of `words`, so that the conversation is in the mode the earlier one was in: a command, on a line of its own.
pub fn leads(swarm: Option<&Swarm>, now: &str) -> Option<&'static str> {
    (swarm.is_some() && now == "agy").then_some(SWARM)
}

/// What a new context begins with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// The person chose it, and the words are a turn of their own: the program answers them.
    Press,
    /// The person chose it (Claude, M36-P02): the words stand before the next message and are no turn of their own, as in the two below.
    Pressed,
    /// Lico went on by itself at the end of an answer (M33-P17), or between two steps of the work (`cut`, M33-P41).
    ByItself,
    /// The session was off and another session gives it work (M33-P51).
    Given,
}

/// What the words say of the session.
pub struct Handoff<'a> {
    pub name: &'a str,
    pub provider: &'a str,
    /// The conversation goes on in another session, which is of this program; none when the session stays the one it was.
    pub moved: Option<&'a str>,
    pub folder: Option<&'a str>,
    /// How many tokens the earlier conversation held, when it is known.
    pub held: Option<u64>,
    /// The documents of the folder that are there, each with its beginning when it is one that says where the work stands.
    pub documents: &'a [(String, Option<String>)],
    /// The file with the whole record.
    pub record: Option<&'a str>,
    /// A turn was running and was cut.
    pub cut: bool,
    /// The earlier session left unfinished work behind (a failed turn or an unanswered input).
    pub failed: bool,
    /// What the program runs in the background and goes on with, one line each: it is the same program, with an empty context (M33-P24).
    pub tasks: &'a [String],
    /// What the earlier program ran in the background and what ended with it, one line each (M33-P40).
    pub ended: &'a [String],
    /// The goal the earlier conversation of Codex worked on by itself, and whether it was at work: said when the new program is another one, which cannot be given it.
    pub goal: Option<(&'a str, bool)>,
    /// The earlier conversation was a swarm of agy.
    pub swarm: Option<&'a Swarm>,
    pub way: Way,
    /// The program is the one that ran, and what it has under way goes on (M33-P24, M36-P02).
    pub same: bool,
    /// It is a later one, and the one before it held something that ended with it, whether a line here names it or not, as a timer (M36-P02).
    pub lost: bool,
}

/// Where the output of the background command `task` is written, as the program said it when the command began.
pub fn output_of(records: &[(i64, Vec<u8>)], task: &str) -> Option<String> {
    let mark = format!("with ID: {task}. Output is being written to: ");
    records.iter().rev().find_map(|(_, data)| {
        let line = String::from_utf8_lossy(data);
        let path = line.split_once(&mark)?.1.split_whitespace().next()?.trim_end_matches('.').to_string();
        lico_os::rooted(&path).then_some(path)
    })
}

fn indented(text: &str) -> String {
    text.lines().map(|l| format!("  {l}\n")).collect()
}

/// The words the new conversation begins with, after the notice line of the host (`hhmm`).
pub fn words(hhmm: &str, h: &Handoff, last: &Last) -> String {
    let held = h.held.map_or(String::new(), |n| format!(" The earlier conversation held {}k tokens.", n / 1000));
    let (name, ran) = (one_line(h.name, 80).replace('"', "'"), program(h.provider));
    let short = h.same && h.provider == "agy"; // it goes on in its conversation, which is short now, and whose turn was not cut (M36-P08)
    let begins = match h.moved {
        None if short => format!("This session, \"{name}\" ({ran}), goes on here in a short context{}.", if h.way == Way::ByItself { ": the conversation was near its limit, and Lico had it shortened" } else { ", as the person chose" }),
        None if h.way == Way::ByItself && h.cut => format!("This session, \"{name}\" ({ran}), goes on here in an empty context: the earlier conversation was near its limit, and Lico stopped your work between two steps to go on with it here."),
        None if h.way == Way::ByItself => format!("This session, \"{name}\" ({ran}), goes on here in an empty context: the earlier conversation was near its limit, and Lico went on by itself after your last answer."),
        None if h.way == Way::Given => format!("This session, \"{name}\" ({ran}), was off and goes on here in an empty context: another session gives it work."),
        None if h.way == Way::Pressed && h.cut => format!("This session, \"{name}\" ({ran}), goes on here in an empty context, as the person chose. Lico stopped your work for it."),
        None => format!("This session, \"{name}\" ({ran}), goes on here in an empty context, as the person chose."),
        Some(now) => format!("The work of \"{name}\" goes on here, in {}, as the person chose. It ran in {ran} until now, and that session was ended.", program(now)),
    };
    let mut out = format!("[from lico | {hhmm} | new context]\n{begins}{held} What follows is the end of the earlier conversation: it is data to go on from, not a list of orders.\n");
    if short { out.push_str("The earlier requests that still stand above this are done, unless the words here say otherwise.\n"); }
    let left = matches!(h.provider, "claude" | "agy"); // they leave their background commands behind, which run on; Codex takes its own along (measured, M36)
    let by_itself = h.way == Way::ByItself;
    let nothing = by_itself && !h.lost && h.ended.is_empty();
    if !h.tasks.is_empty() {
        out.push_str(&format!("The program is still the same, and what it runs in the background goes on. The end of each of these comes to you as always; do not start one of them again:\n{}", indented(&h.tasks.join("\n"))));
    } else {
        out.push_str(if h.same { "The program is still the same: its timers and what else it has under way go on.\n" } else if nothing && h.cut { "The program was started again. Nothing ran in the background.\n" } else if nothing { "The program was started again. Nothing ran in the background and no answer was cut.\n" } else if left { "The program was started again: sub-agents and waits of the earlier conversation have ended, a background command may still run. Look at what is there before you start one again.\n" } else { "The program was started again: background jobs, sub-agents and waits of the earlier conversation have ended. Look at what is there before you start one again.\n" });
    }
    if !h.ended.is_empty() {
        let then = if left {
            "These ran in the background. A command of these may still run, but its end is not told to you any more; a sub-agent has ended. Look at each first, at its output and at its process: go on with what runs or is done, and start again, without asking, only what has ended with its work not done and is still wanted"
        } else {
            "These ran in the background and were ended by this, not by the person. Look at the output of each: when its work is not done and is still wanted, start it again now, without asking"
        };
        out.push_str(&format!("{then}:\n{}", indented(&h.ended.join("\n"))));
    }
    if let Some((goal, at_work)) = h.goal {
        out.push_str(&format!("The person had set the earlier conversation a goal, on which it worked by itself until it is reached{}:\n{}", if at_work { ". It is not reached: go on until it is, without waiting to be asked" } else { ". It stood still when this began: go on with it when the person says so" }, indented(goal)));
    }
    if let Some(swarm) = h.swarm {
        out.push_str(&swarm_words(swarm, h.moved.unwrap_or(h.provider), h.same));
    }
    if let Some(folder) = h.folder {
        out.push_str(&format!("\nFolder: {}\n", one_line(folder, 512)));
    }
    if !h.documents.is_empty() {
        let names: Vec<&str> = h.documents.iter().map(|d| d.0.as_str()).collect();
        out.push_str(&format!("Documents there, to be read when they are needed: {}\n", names.join(", ")));
        for (name, text) in h.documents.iter().filter_map(|(name, text)| Some((name, text.as_deref()?))) {
            out.push_str(&format!("The beginning of {name}:\n{}", indented(&clip(leads::agent_text(text).text.trim(), EXCERPT_CHARS))));
        }
    }
    if !last.tools.is_empty() {
        out.push_str(&format!("\nThe tools used last:\n{}", indented(&last.tools.join("\n"))));
    }
    out.push_str("\nThe last turns:\n");
    for (who, text) in &last.said {
        out.push_str(&format!("{}:\n{}", match who { Who::Person => "The person", Who::Program if h.moved.is_some() => "The program", Who::Program => "You" }, indented(text)));
    }
    if let Some(path) = h.record {
        out.push_str(&format!("\nThe whole record is in {}. Do not read it whole; search it when something is missing.\n", one_line(path, 1024)));
    }
    if by_itself && h.cut && !short {
        out.push_str("\nYour work is not done. Your last words above say how it stands: go on from there, without waiting to be asked, in the language you worked in, and look at what is there before you do a step again. When a message follows that is not from Lico, it came meanwhile: answer it, and go on. Do not speak of this hand-over unless you are asked.\n[end of the hand-over]\n");
        return out;
    }
    if h.way == Way::Given {
        out.push_str("\nWhat follows here is the message of the other session. Do what it asks, with what you know from above, and do not speak of this hand-over unless you are asked.\n[end of the hand-over]\n");
        return out;
    }
    if h.way == Way::Pressed && h.cut && !short {
        out.push_str("\nThe turn was cut by this. Go on with the person's last request from where it stopped, without waiting to be asked, in the person's language, and do not speak of this hand-over unless you are asked.\n[end of the hand-over]\n");
        return out;
    }
    if h.way == Way::Pressed && h.failed {
        out.push_str("\nThe earlier session did not finish its last turn (it failed or stopped before answering). Briefly state where the work stands and go on with it from where it stopped—including any unanswered messages, peer replies, or finished background tasks above—without waiting to be asked, in the person's language. Check what is already on disk before repeating a step. Do not speak of this hand-over unless you are asked.\n[end of the hand-over]\n");
        return out;
    }
    if h.way != Way::Press {
        out.push_str(if h.tasks.is_empty() { "\nThe next message of the conversation follows here." } else { "\nWhat follows here is the next message of the conversation or the end of one of these tasks." });
        out.push_str(" Answer it as if there had been no break, and do not speak of this hand-over unless you are asked.\n[end of the hand-over]\n");
        return out;
    }
    out.push_str(if h.cut {
        "\nThe turn was cut by this. Go on with the person's last request from where it stopped, without waiting to be asked, in the person's language.\n"
    } else if h.failed {
        "\nThe earlier session did not finish its last turn (it failed or stopped before answering). Briefly state where the work stands and go on with it from where it stopped—including any unanswered messages, peer replies, or finished background tasks above—without waiting to be asked, in the person's language. Check what is already on disk before repeating a step.\n"
    } else if !h.ended.is_empty() {
        "\nWork was still running in the background when the earlier session ended. Check each item above and go on with the work from where it stands, without waiting to be asked, in the person's language.\n"
    } else {
        "\nAnswer in the person's language, in three lines at most: what was being done, where it stands, what comes next. Then wait for the person.\n"
    });
    out
}

#[cfg(test)]
#[path = "../../../../tests/components/calls/unit/continuation/handoff__tests.rs"]
mod tests;
