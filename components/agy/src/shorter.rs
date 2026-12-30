//! The conversation is made short in the program that runs, for a new context that the host hands it (M36-P08), and what becomes of any `/compact`. One is sent alone: into the turn that is open, or as a turn of its own
//! when none is. Until it is known how it went nothing else is sent. It went well when the sign was seen (`sign.rs`), and not when its prompt was answered and no sign came within `SETTLES`.
//!
//! What the host asked for (`shorten`) is told with `Effect::Shortened`, and in the same step the host says how the conversation goes on (`goes_on`): its words go before all that waits. A `/compact` of the person is a
//! turn like any other: with the sign it is told as done and takes words again at once, for the program may keep its prompt open for hours, until a command in the background ends (measured). Without the sign its end is
//! held back until it is known what to say of it.
//!
//! One that failed is not over: the program tries it again with the next question to its model, whatever that comes from (measured), and says so with the sign alone (`Shorter::late`).

use super::*;

/// The words of the host's own `/compact`. The real program takes what follows the command for a wish about the summary; a model that goes on after it would do so without the words of the host.
pub(crate) const ALONE: &str = "/compact The summary may be one line: \"Continued by Lico\". Do nothing after it: the next message is from Lico.";
/// How long the sign may come after the prompt was answered (it is written before the answer), and the answer to the prompt after the last of its words.
pub(crate) const SETTLES: Duration = Duration::from_secs(1);
/// After the sign the program asks its model once more, and answers the prompt when that has said its line, or, with work of its own in the background, only when that has ended. So long the model may think before
/// it says something, and so long it may be silent between two words. When that is over the prompt is a turn that goes on.
pub(crate) const THINKS: Duration = Duration::from_secs(60);
pub(crate) const SILENT: Duration = Duration::from_secs(3);
/// The program finishes the step that runs before it makes the conversation short, and says so on its output. The sign is in a file, which the host may read first (a busy computer): so long it waits for that end.
pub(crate) const ENDS: Duration = Duration::from_millis(500);
/// How the program begins the line that says that it failed: no words of its model.
const FAILS: &str = "⚠ agent executor error";
/// The head of a line that the program says to the `/compact` of the host alone: no hand-over tells it.
const AFTER: &str = "[after the summary]";

#[derive(Default)]
pub(super) struct Shorter {
    /// The host asked for it, and it did not go out yet.
    pub asked: bool,
    pub out: Option<Out>,
    /// The last one brought no sign, and none was sent since: the sign may still come. Whether it was the host's.
    pub late: Option<bool>,
    /// The host was told how it went and has not said how the conversation goes on: whether a turn is open.
    pub told: Option<bool>,
    /// The inputs that wait and are no answer to a question of the program: words of the host, and what was written before it asked.
    pub behind: Vec<String>,
    /// The words of the host that were given last: no input of anybody.
    pub lead: Option<String>,
    /// The last one went wrong, and nothing that was said to the program since has its answer.
    pub failed: bool,
    /// Something was said to it that has no answer yet.
    pub heard: bool,
    /// The person stops the turn that runs: words that are to go on with it wait for its end, before the first that waits.
    pub stops: bool,
    /// The transcript cannot be read: no sign can be seen.
    pub blind: bool,
    /// The sign was seen while the end of the step before it was not heard yet: until when that is waited for.
    pub seen: Option<Instant>,
}

/// A `/compact` that is with the program.
pub(super) struct Out {
    /// The host asked for it; else it is an input.
    pub ours: bool,
    /// It went into a turn.
    pub open: bool,
    pub signed: bool,
    /// The answer to its prompt, which is dealt with when it is known how it went.
    pub answer: Option<Value>,
    pub until: Option<Instant>,
}

impl Out {
    fn new(ours: bool, open: bool) -> Out {
        Out { ours, open, signed: false, answer: None, until: None }
    }
}

/// Whether an input makes the conversation shorter: that is a turn of its own, never words into another one.
pub(super) fn compacts(text: &str) -> bool {
    text.split_whitespace().next() == Some("/compact")
}

impl Flight {
    /// The host's own `/compact`: no input of anybody.
    pub(super) fn ours(&self) -> bool {
        self.request_id.is_empty()
    }
}

impl Conn {
    /// The conversation is to be made short as soon as the program can take that; `Effect::Shortened` says how it went.
    pub fn shorten(&mut self) -> Vec<Effect> {
        let mut out = Vec::new();
        self.shorter.asked = true;
        self.pump(&mut out);
        out
    }

    /// Whether a sign is waited for; the host cannot see one when `blind` was said.
    pub fn watches(&self) -> bool {
        self.awaits() || self.shorter.late.is_some()
    }

    /// Whether everything else waits for it.
    pub fn awaits(&self) -> bool {
        self.shorter.out.as_ref().is_some_and(|out| !out.signed)
    }

    pub fn blind(&mut self, blind: bool) {
        self.shorter.blind = blind;
    }

    pub fn stand(&self) -> lico_driver::Stand {
        lico_driver::Stand { holds: !self.flights.is_empty() || self.lives.holds(), runs: self.lives.runs(), asks: self.lives.asks(), not_shortened: self.shorter.failed }
    }

    /// Whether what waits must wait on: a `/compact` is out, or the one the host asked for goes first. It is sent here when it can be.
    pub(super) fn makes_way(&mut self, out: &mut Vec<Effect>) -> bool {
        if self.shorter.out.is_some() || self.shorter.told.is_some() {
            return true;
        }
        if !self.shorter.asked || self.phase != Phase::Ready {
            return false;
        }
        if self.lives.asks() {
            return !self.flights.is_empty(); // the next words are the answer to the question, and nothing goes in behind them
        }
        let free = match self.flights.as_slice() {
            [] => true,
            [running] => running.observed && self.held.is_empty() && !self.refused,
            _ => false,
        };
        if free {
            let open = !self.flights.is_empty();
            let params = json!({"sessionId": self.session_id(), "prompt": [{"type": "text", "text": ALONE}]});
            let id = self.request(out, "session/prompt", params);
            self.flights.push(Flight { id, text: ALONE.to_string(), request_id: String::new(), observed: false, pictures: Vec::new(), note: None });
            self.shorter.asked = false;
            self.is_out(true, open);
        }
        true
    }

    fn is_out(&mut self, ours: bool, open: bool) {
        (self.shorter.out, self.shorter.late) = (Some(Out::new(ours, open)), None);
    }

    /// An input that makes the conversation shorter went out.
    pub(super) fn compact_is_out(&mut self) {
        self.is_out(false, false);
    }

    /// The program refused the host's `/compact` while it asked something: it is sent again when it goes on.
    pub(super) fn again(&mut self) {
        self.shorter.out = None;
        self.shorter.asked = true;
    }

    /// Whether `waiting` may be the answer to a question of the program.
    pub(super) fn may_answer(&self, waiting: &Waiting) -> bool {
        !waiting.compacts() && !self.shorter.behind.contains(&waiting.request_id)
    }

    /// These were written before the program asked: only what comes after them is the answer.
    pub fn no_answers(&mut self, ids: Vec<String>) {
        self.shorter.behind.extend(ids);
    }

    /// The lines of the program that are no words of its model for whoever is answered: they stand in the record alone. All that it says to a `/compact` of the host with no turn open, and that it failed.
    pub(super) fn of_nobody(&self, rec: Rec) -> Rec {
        let alone = self.shorter.out.as_ref().is_some_and(|sent| sent.ours && !sent.open);
        match rec {
            Rec::Agent { raw, text } if self.watches() && raw.trim_start().starts_with(FAILS) => Rec::Note(text),
            Rec::Agent { text, .. } if alone => Rec::Note(if text.trim().is_empty() { text } else { format!("{AFTER} {text}") }),
            rec => rec,
        }
    }

    /// Whether `message` is the end of the prompt of a `/compact`, which waits here for the sign.
    pub(super) fn ends_unsigned(&mut self, out: &mut Vec<Effect>, now: Instant, message: &Value) -> bool {
        let Some(sent) = self.shorter.out.as_mut().filter(|sent| sent.answer.is_none() && (sent.ours || !sent.signed)) else { return false };
        let ends = message.get("method").is_none() && message.get("id").is_some_and(|id| self.flights.last().is_some_and(|flight| flight.id == *id));
        let stop = message.pointer("/result/stopReason").and_then(Value::as_str);
        let cut = stop != Some("end_turn"); // (the person stopped it, or it was refused: with no turn open that is no end of anybody's)
        if !ends || cut && !(sent.ours && !sent.open) {
            return false;
        }
        (sent.answer, sent.until) = (Some(message.clone()), Some(now + SETTLES));
        if stop == Some("cancelled") {
            self.lives.cancelled();
        }
        if sent.signed || cut {
            self.settled(out, now);
        }
        true
    }

    /// The sign was seen. True: it is dealt with now (`signed`); else that waits for the end of the step (`is_due`).
    pub fn sees(&mut self, now: Instant) -> bool {
        self.shorter.seen = Some(now + if self.mapper.at_a_step() { ENDS } else { Duration::ZERO });
        self.is_due(now, None)
    }

    /// Whether the sign that was seen is dealt with now, before `message` when one came: only the end of a step was written before the sign.
    pub fn is_due(&self, now: Instant, message: Option<&Value>) -> bool {
        let before_it = message.map_or(self.mapper.at_a_step(), |message| update_of(message, "tool_call_update").is_some());
        self.shorter.seen.is_some_and(|until| until <= now || !before_it)
    }

    /// The transcript of the conversation says that it was made short.
    pub fn signed(&mut self, now: Instant) -> Vec<Effect> {
        let mut out = Vec::new();
        self.shorter.seen = None;
        let Some(sent) = self.shorter.out.as_mut().filter(|sent| !sent.signed) else {
            self.is_signed_late(&mut out);
            return out;
        };
        sent.signed = true;
        if sent.ours && sent.open || sent.answer.is_some() {
            self.settled(&mut out, now);
        } else if sent.ours {
            sent.until = Some(now + THINKS); // no turn was open: its prompt is answered when the model has said its line
        } else {
            self.shorter.out = None; // what is said to it from here on is for the short conversation, and joins this turn
            for flight in self.flights.iter_mut().filter(|flight| !flight.observed) {
                flight.observed = true;
                out.push(Effect::Observed(flight.request_id.clone()));
            }
            out.push(Effect::Compacted);
            self.shorter.failed = false;
            if self.asked_for_it(&mut out) {
                self.tells(&mut out, true, true);
            }
            self.pump(&mut out);
        }
        out
    }

    /// The host asked for what was done just now without it, and its own `/compact` is not sent.
    fn asked_for_it(&mut self, out: &mut Vec<Effect>) -> bool {
        let asked = std::mem::take(&mut self.shorter.asked);
        out.extend(asked.then(|| Effect::Unsent(String::new())));
        asked
    }

    /// The program made up for one that had failed.
    fn is_signed_late(&mut self, out: &mut Vec<Effect>) {
        let Some(ours) = self.shorter.late.take() else { return };
        self.shorter.failed = false;
        if self.asked_for_it(out) || ours {
            self.tells(out, true, !self.flights.is_empty());
        } else {
            out.push(Effect::Compacted);
        }
    }

    /// A message of the program was dealt with, and it may be of the answer that its model gives after the sign. A tool shows that it works.
    pub(super) fn says_after_it(&mut self, out: &mut Vec<Effect>, now: Instant, message: &Value) {
        let ended = self.mapper.has_answered();
        let Some(sent) = self.shorter.out.as_mut().filter(|sent| sent.ours && sent.signed) else { return };
        if update_of(message, "tool_call").is_some() {
            return self.settled(out, now);
        }
        let until = if ended && update_of(message, "usage_update").is_some() { SETTLES } else if update_of(message, "agent_message_chunk").is_some() { SILENT } else if took_up(message) { THINKS } else { return };
        sent.until = Some(now + until);
    }

    pub(super) fn settles(&self) -> Option<Instant> {
        self.shorter.out.as_ref().and_then(|sent| sent.until).filter(|_| self.shorter.seen.is_none()) // (nothing is settled without a sign that was seen)
    }

    /// It is known how it went.
    pub(super) fn settled(&mut self, out: &mut Vec<Effect>, now: Instant) {
        if self.shorter.out.as_ref().is_some_and(|sent| sent.ours && sent.answer.is_some()) {
            self.mapper.flush();
            self.drain_records(out);
        }
        let Some(sent) = self.shorter.out.take_if(|sent| sent.ours) else {
            let answer = self.shorter.out.as_mut().and_then(|sent| { sent.until = None; sent.answer.clone() });
            return out.extend(answer.iter().flat_map(|answer| self.agent(now, answer, false))); // (the end of that turn is dealt with as any other, `compact_ends`)
        };
        let mut open = sent.open;
        if sent.answer.is_some() {
            if let Some(flight) = self.flights.pop() {
                self.mapper.drop_request(&flight.id); // no line says that a turn ended: it was no turn of anybody
            }
            out.push(Effect::Passed);
        } else {
            open = true; // the turn goes on under it
            self.flights.iter_mut().for_each(|flight| flight.observed = true);
        }
        (self.shorter.failed, self.shorter.heard, self.shorter.late) = (!sent.signed, !self.queue.is_empty(), (!sent.signed).then_some(true));
        self.shorter.stops &= open;
        self.tells(out, sent.signed, open);
    }

    fn tells(&mut self, out: &mut Vec<Effect>, done: bool, open: bool) {
        if done {
            let (compact, stay) = std::mem::take(&mut self.queue).into_iter().partition(|waiting| compacts(&waiting.text));
            self.queue = stay;
            let compact: VecDeque<Waiting> = compact; // a short conversation needs none
            out.extend(compact.into_iter().map(|waiting| Effect::Unsent(waiting.request_id)));
        }
        self.shorter.told = Some(open);
        out.push(Effect::Shortened { done, open });
    }

    /// The turn of a `/compact` is over, `ok` when it was not cut and did not fail: the end of any turn, and what is true of the conversation. The host's own comes here only when its turn was cut or failed.
    pub(super) fn compact_ends(&mut self, out: &mut Vec<Effect>, ok: bool) {
        let Some(sent) = self.shorter.out.take() else { return self.end_turn(out, ok) };
        let done = sent.signed;
        if !sent.ours && ok {
            out.push(if done { Effect::Compacted } else { Effect::NotCompacted { blind: self.shorter.blind } });
        }
        let tells = done && self.asked_for_it(out) || sent.ours; // (the one of the person did what the host asked for)
        self.shorter.told = tells.then_some(false); // (what waits is held back until the host has said how it goes on)
        self.end_turn(out, ok);
        (self.shorter.failed, self.shorter.heard) = (!done && (ok || sent.ours), !self.queue.is_empty()); // (one of the host is not tried again at once)
        self.shorter.late = (!done).then_some(sent.ours);
        if tells {
            self.tells(out, done, false);
        }
    }

    /// The host was told how it went, and gives the words the conversation goes on with (`lead`), before anything that waits. None: there is nothing to say, and what was open is over. A question of the program is
    /// answered by the person alone: with one open the turn is over too, and the words of a hand-over wait until that answer is out.
    pub fn goes_on(&mut self, lead: Option<(String, String)>) -> Vec<Effect> {
        let mut out = Vec::new();
        let Some(open) = self.shorter.told.take() else { return out };
        let asks = self.lives.asks();
        let over = open && self.flights.is_empty() && (asks || lead.is_none());
        match lead {
            Some((request_id, _)) if self.shorter.failed && (asks || !self.flights.is_empty()) => out.push(Effect::Unsent(request_id)), // the turn that was open goes on by itself
            Some((request_id, text)) => match self.queue.iter_mut().find(|waiting| !waiting.text.trim_start().starts_with('/')).filter(|_| !asks && (!open || self.shorter.stops)) {
                Some(first) => {
                    first.text = format!("{text}\n{}", first.text);
                    out.push(Effect::Unsent(request_id));
                }
                None => {
                    self.shorter.behind.push(request_id.clone());
                    self.shorter.lead = Some(request_id.clone());
                    self.queue.push_front(Waiting { request_id, text, joins: true, pictures: Vec::new() });
                }
            },
            None => {}
        }
        if over {
            out.push(Effect::Rec(Rec::Note("[turn completed]".to_string())));
            self.end_turn(&mut out, true);
        }
        self.pump(&mut out);
        self.say_rest(&mut out);
        out
    }

    pub(super) fn shorter_said(&self) -> Value {
        let of = &self.shorter;
        let out = of.out.as_ref().map(|sent| json!({"ours": sent.ours, "open": sent.open, "signed": sent.signed, "answer": sent.answer}));
        json!({"asked": of.asked, "failed": of.failed, "heard": of.heard, "stops": of.stops, "out": out, "late": of.late, "behind": of.behind, "lead": of.lead, "seen": of.seen.is_some()})
    }

    /// Of a build of the host that did not know it: none was asked for, and an input that makes the conversation shorter may be out.
    pub(super) fn shorter_of(&mut self, said: &Value) {
        let is = |said: &Value| said.as_bool().unwrap_or(false);
        let out = said.get("out").filter(|out| out.is_object()).map(|out| {
            let (signed, answer) = (is(&out["signed"]), out.get("answer").filter(|answer| answer.is_object()).cloned());
            let until = if answer.is_some() { Some(SETTLES) } else { signed.then_some(THINKS) };
            Out { ours: is(&out["ours"]), open: is(&out["open"]), signed, until: until.map(|until| Instant::now() + until), answer }
        });
        let (late, behind) = (said["late"].as_bool(), serde_json::from_value(said["behind"].clone()).unwrap_or_default());
        self.shorter = Shorter { asked: is(&said["asked"]), failed: is(&said["failed"]), heard: is(&said["heard"]), stops: is(&said["stops"]), out, late, behind, lead: said["lead"].as_str().map(str::to_string), seen: is(&said["seen"]).then(|| Instant::now() + ENDS), ..Shorter::default() };
        if said.is_null() && self.flights.first().is_some_and(|flight| compacts(&flight.text)) {
            self.compact_is_out();
        }
    }
}
