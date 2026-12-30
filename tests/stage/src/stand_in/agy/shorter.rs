//! What 1.6.5 does with `/compact`, with a question of its own and with work that runs beside its turns (M36-P08), as it was measured. Every step of a conversation is a line of its transcript,
//! `$HOME/.gemini/antigravity-cli/brain/<conversation>/.system_generated/logs/transcript.jsonl`. A `/compact` that went well adds a step `CHECKPOINT`; one that did not says so in the text of the program, adds none, and
//! its prompt is answered in the same way. Files beside `<received>`:
//!
//! | File | What happens |
//! |---|---|
//! | `.no_summary` | no summary can be made: the turn is closed, and what runs in it goes on. It is tried again with the next question to the model, whatever that comes from, and goes well when the file is gone |
//! | `.deaf` | `/compact` is not begun on while the file is there, unless the turn is stopped |
//! | `.writes` | the summary is written while the file is there, and nothing that comes meanwhile is heard before it is done |
//! | `.slow` | the model does not say its line after the summary while the file is there |
//! | `.works_on` | with no turn open the model takes its work up again after the summary: the prompt of the `/compact` stays open until `.end` |
//! | `.asks_first` | a turn that is given a `/compact` ends with a question before that is taken up |
//! | `.step` | the command of a turn `step` ends when the file is there: until then nothing is taken up |
//! | `.end` | what runs beside the turns ends, and begins a turn of its own when none is open |
//! | `.no_transcript` | no transcript is written |

use serde_json::{json, Value};

use super::super::parts::{exists, held_back};
use super::{chunk, ended, ends, stamp, update, Agy, MADE};
use std::time::Duration;

const FAILS: &str = "\n⚠ agent executor error: pre-invocation hook: context summarization: Error 500, Message: no summary, Status: INTERNAL, Details: []\n";
const CHECKPOINT: &str = "# Resuming from a compaction\n\nYou are continuing work on the task described above, but you have lost access to the full conversation history, and need to resume work efficiently using the progress summary below:\n\n# User Requests\nThe following were user requests from the truncated conversation in chronological order:\n";

/// How a `/compact` went.
pub(super) enum Went {
    Well,
    Wrong,
    /// The turn was stopped.
    Cut,
}

/// Whether a prompt makes the conversation shorter.
pub(super) fn compacts(text: &str) -> bool {
    text.split_whitespace().next() == Some("/compact")
}

impl Agy {
    fn step(&self, session: &str, mut step: Value) {
        if exists(&self.beside("no_transcript")) {
            return;
        }
        let Ok(home) = std::env::var("HOME") else { return };
        let place = std::path::Path::new(&home).join(".gemini/antigravity-cli/brain").join(session).join(".system_generated/logs");
        std::fs::create_dir_all(&place).unwrap();
        let file = place.join("transcript.jsonl");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        step["step_index"] = std::fs::read_to_string(&file).map_or(0, |all| all.lines().count()).into();
        (step["status"], step["created_at"]) = ("DONE".into(), stamp(now).into());
        super::Log::open(file.to_str().unwrap()).line(&step.to_string());
    }

    pub(super) fn hears(&self, session: &str, text: &str) {
        self.step(session, json!({"source": "USER_EXPLICIT", "type": "USER_INPUT", "content": format!("<USER_REQUEST>\n{text}\n</USER_REQUEST>")}));
    }

    pub(super) fn answers(&self, session: &str, text: &str) {
        self.step(session, json!({"source": "MODEL", "type": "PLANNER_RESPONSE", "content": text}));
    }

    /// Makes the conversation short.
    pub(super) fn shortens(&mut self, session: &str) -> Went {
        self.shorter = true;
        let mut early = Vec::new();
        while exists(&self.beside("deaf")) {
            match self.within(Duration::from_millis(20)) {
                Ok(message) if message["method"] == "session/cancel" => {
                    self.is_stopped(session);
                    return Went::Cut;
                }
                Ok(message) => early.push(message),
                Err(_) => {}
            }
        }
        self.early.extend(early);
        held_back(&self.beside("writes"));
        self.owes = true;
        if !self.makes_up(session) {
            chunk(session, FAILS);
            return Went::Wrong;
        }
        Went::Well
    }

    /// The turn is stopped, and with it ends what runs beside it, a timer too.
    pub(super) fn is_stopped(&mut self, session: &str) {
        if std::mem::take(&mut self.left) {
            update(session, json!({"sessionUpdate": "tool_call_update", "toolCallId": "bg", "status": "failed", "content": [{"type": "content", "content": {"type": "text", "text": "Command was terminated by signal or canceled.\n\nNo output from the command."}}]}));
        }
        if let Some((session, call)) = self.timer.take().filter(|(_, call)| call != "bg") {
            update(&session, json!({"sessionUpdate": "tool_call_update", "toolCallId": call, "status": "completed"}));
        }
    }

    /// A summary that failed is tried again; whether the conversation is short now. What a second failure does was not measured: here it goes on in the long one.
    pub(super) fn makes_up(&mut self, session: &str) -> bool {
        if !self.owes || exists(&self.beside("no_summary")) {
            return false;
        }
        (self.owes, self.holds) = (false, 13);
        update(session, json!({"sessionUpdate": "usage_update", "used": self.holds, "size": 1_048_576}));
        self.step(session, json!({"source": "SYSTEM", "type": "CHECKPOINT", "input_tokens": 10, "cache_read_tokens": 0, "output_tokens": 3, "content": CHECKPOINT}));
        true
    }

    /// The model is asked once more after the summary, with nothing to do.
    pub(super) fn says_its_line(&self, session: &str) {
        held_back(&self.beside("slow"));
        chunk(session, "Continued.\n");
        update(session, json!({"sessionUpdate": "usage_update", "used": self.holds, "size": 1_048_576}));
    }

    /// A `/compact` with no turn open: its prompt stays open as that of any turn, until the command in the background has ended. The reason it stops for.
    pub(super) fn shortens_alone(&mut self, session: &str, said: &mut String) -> &'static str {
        match self.shortens(session) {
            Went::Well => {
                self.says_its_line(session);
                let left = self.left;
                if left || exists(&self.beside("works_on")) { self.stall(session, said, || if left { ends(session) }) } else { "end_turn" }
            }
            Went::Wrong => "end_turn",
            Went::Cut => "cancelled",
        }
    }

    /// What runs beside the turns has ended while none was open: the model is asked, and says something that no prompt asked for.
    pub(super) fn wakes(&mut self) {
        if !exists(&self.beside("end")) {
            return;
        }
        let Some((session, call)) = self.timer.take() else { return };
        self.left = false;
        ended(&session, &call, MADE);
        self.makes_up(&session);
        chunk(&session, "It rang.\n");
        update(&session, json!({"sessionUpdate": "usage_update", "used": self.holds, "size": 1_048_576}));
    }

    /// A command that the turn waits for, and that is not in the background.
    pub(super) fn step_of_work(&mut self, session: &str) {
        update(session, json!({"sessionUpdate": "tool_call", "status": "in_progress", "toolCallId": "step", "title": "make parts", "kind": "execute", "rawInput": {"command": "make parts"}}));
        while !exists(&self.beside("step")) {
            std::thread::sleep(Duration::from_millis(20));
        }
        ended(session, "step", "Command exited with code 0.\n\nCommand output:\n412 parts\r\n");
    }

    /// A tool call `title` that outlives its turn: a timer, a cron, a command that is a daemon.
    pub(super) fn leaves(&mut self, session: &str, title: &str) {
        self.used += 1;
        update(session, json!({"sessionUpdate": "tool_call", "status": "in_progress", "toolCallId": format!("l{}", self.used), "title": title, "kind": "execute"}));
        self.timer = Some((session.to_string(), format!("l{}", self.used)));
        chunk(session, "It runs.");
    }

    /// It asks the person something with a tool of its own: the turn ends, and the next prompt is the answer, whatever it says.
    pub(super) fn questions(&mut self, session: &str) {
        let call = |status: &str, kind: &str| update(session, json!({"sessionUpdate": kind, "toolCallId": "ask", "title": "Run ask_question", "status": status}));
        call("in_progress", "tool_call");
        call("pending", "tool_call_update");
        chunk(session, "\nThe ways:\n- [1] left\n- [2] right\n");
        self.asks = true;
    }

    /// It asks for a permission, and refuses every prompt until it has the answer.
    pub(super) fn permits(&mut self, session: &str) {
        let call = json!({"toolCallId": "perm", "title": "make install", "kind": "execute", "status": "pending", "rawInput": {"command": "make install"}});
        let options = json!([{"optionId": "allow", "name": "Allow", "kind": "allow_once"}, {"optionId": "reject", "name": "Reject", "kind": "reject_once"}]);
        let answer = self.ask(session, &json!("p1"), &json!({"toolCall": call, "options": options}));
        chunk(session, &format!("answered: {}\n", answer.as_deref().unwrap_or("none")));
    }

    /// The prompt `text` is the answer to that question.
    pub(super) fn is_told(&mut self, session: &str, text: &str) {
        self.asks = false;
        for status in ["in_progress", "completed"] {
            update(session, json!({"sessionUpdate": "tool_call_update", "toolCallId": "ask", "title": "Run ask_question", "status": status}));
        }
        chunk(session, &format!("A1: {text}\n"));
    }
}
