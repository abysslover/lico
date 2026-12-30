//! A session of Claude that is told to go on in its program (M36-P02), for the tests that look at one thing of it each. The stand-in names the files that make the program do what a real one does by chance
//! (`stand_in/claude/meanwhile.rs`).

use lico_stage::flows::{session_with_a_turn, three_programs};
use lico_stage::{host, lines, wait_until, Conn, Folder, Host, Start};
use serde_json::{json, Value};

use crate::talks::common::{begins_anew, generation_of, input, known, place, tells, until_idle, valid};

/// So short that a program that is deaf for a moment is late, and long enough for one that is not (the host waits 10 s).
pub(super) const SHORT: &str = "600";
pub(super) const LONG: &str = "20000";

pub(super) struct Stays {
    pub(super) folder: Folder,
    pub(super) run: Host,
    pub(super) conn: Conn,
    pub(super) session: String,
    pub(super) first: String,
}

impl Stays {
    /// A session that has answered once and does `work` now; `patience`: how long the host waits for the word that the conversation is empty.
    #[track_caller]
    pub(super) fn with(work: &str, patience: &str) -> Stays {
        Stays::with_env(work, patience, &[])
    }

    #[track_caller]
    pub(super) fn with_env(work: &str, patience: &str, extra: &[(&str, &str)]) -> Stays {
        let folder = Folder::new();
        let project = place(&folder, "work");
        let mut start = Start::default().args(three_programs(&folder, "yes")).env("LICO_EMPTIES_MS", patience);
        for &(k, v) in extra {
            start = start.env(k, v);
        }
        let run = host(&folder, start);
        let mut conn = run.conn();
        let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
        until_idle(&mut conn, &session);
        let first = known(&folder, &session);
        let mut all = Stays { folder, run, conn, session, first };
        if !work.is_empty() { all.says(work); }
        if work.starts_with("bg:") {
            wait_until(|| all.now()["background"] == 2 && all.now()["activity"] == "idle");
        }
        all
    }

    pub(super) fn says(&mut self, words: &str) { tells(&mut self.conn, &self.session, words); }

    pub(super) fn now(&mut self) -> Value { self.conn.session(&self.session) }

    pub(super) fn renewal(&mut self) -> Value { self.now()["renewal"].take() }

    pub(super) fn sets(&self, file: &str, text: &str) { std::fs::write(self.folder.join(&format!("claude_received.txt.{file}")), text).unwrap(); }

    pub(super) fn takes_away(&self, file: &str) { std::fs::remove_file(self.folder.join(&format!("claude_received.txt.{file}"))).unwrap(); }

    pub(super) fn request(&mut self) -> Value { json!({"op": "session.renew", "session": self.session, "generation": self.generation()}) }

    /// The generation after it, less the one before.
    #[track_caller]
    pub(super) fn press(&mut self) -> i64 {
        let request = self.request();
        let reply = valid(&mut self.conn, request.clone());
        assert!(reply["late"] != true && reply["session"] == *self.session, "{reply}");
        reply["generation"].as_i64().unwrap() - request["generation"].as_i64().unwrap()
    }

    /// A press while the program is deaf; what is done `meanwhile` is done after the program was asked.
    pub(super) fn press_meanwhile(&mut self, meanwhile: impl FnOnce(&mut Stays)) -> Value {
        self.sets("deaf", "");
        let request = self.request();
        let mut other = self.run.conn();
        other.send(&request);
        wait_until(|| self.messages().iter().any(|m| words_of(m) == "/clear"));
        meanwhile(self);
        other.read()
    }

    /// What the program was sent, all of it.
    pub(super) fn messages(&self) -> Vec<Value> { self.received().iter().filter_map(|line| serde_json::from_str(line).ok()).collect() }

    pub(super) fn received(&self) -> Vec<String> { std::fs::read_to_string(self.folder.join("claude_received.txt")).unwrap().lines().map(str::to_string).collect() }

    pub(super) fn starts(&self) -> usize { self.received().iter().filter(|line| line.starts_with("ARGV ")).count() }

    pub(super) fn record(&self) -> Vec<String> { lines(&self.run.log, &self.session) }

    /// The record of the conversation that is there now; none before it went on.
    pub(super) fn new(&self) -> Vec<String> {
        let record = self.record();
        record.iter().rposition(begins_anew).map_or(vec![], |at| record[at..].to_vec())
    }

    #[track_caller]
    pub(super) fn new_says(&self, part: &str) { wait_until(|| self.new().iter().any(|line| line.contains(part))); }

    /// It went on once, nobody was told of a stop or a failure, and the next words come behind the hand-over.
    #[track_caller]
    pub(super) fn is_well(&mut self) {
        let (record, new) = (self.record(), self.new());
        assert_eq!(record.iter().filter(|line| begins_anew(line)).count(), 1, "{record:?}");
        assert!(!record.iter().any(|line| ["[turn stopped]", "[turn failed]", "[error]", "[session "].iter().any(|bad| line.starts_with(bad)) && !line.starts_with("[session started]")), "{record:?}");
        assert_eq!(new.iter().filter(|line| line.starts_with("echo: [from lico") && line.ends_with("| new context]")).count(), 1, "the words are given once: {new:?}");
        wait_until(|| known(&self.folder, &self.session) != self.first);
        assert!(!self.waits_on_the_disk() || self.now()["activity"] == "working");
    }

    pub(super) fn generation(&mut self) -> i64 { generation_of(&mut self.conn, &self.session) }

    #[track_caller]
    pub(super) fn gives(&mut self, id: &str, words: &str) {
        let generation = self.generation();
        self.conn.ok(input(&self.session, generation, id, words));
    }

    /// `session.close`, `session.resume`, `session.interrupt`.
    #[track_caller]
    pub(super) fn asks(&mut self, op: &str) {
        let generation = self.generation();
        self.conn.ok(json!({"op": op, "session": self.session, "generation": generation}));
    }

    /// The host ends as in a crash, and is started again.
    pub(super) fn host_ends(&mut self) {
        self.run.stop();
        self.run = host(&self.folder, Start::default().args(three_programs(&self.folder, "yes")).env("LICO_EMPTIES_MS", LONG));
        self.conn = self.run.conn();
    }

    /// Where the new conversation answered `words`, each time it did.
    pub(super) fn answered(&self, words: &str) -> Vec<usize> {
        self.new().iter().enumerate().filter(|(_, line)| line.strip_prefix("echo: ").unwrap_or(line) == words).map(|(at, _)| at).collect()
    }

    /// Each of these was answered once in the new conversation, in this order, and none before the hand-over.
    #[track_caller]
    pub(super) fn answered_in_order(&mut self, all: &[&str]) {
        wait_until(|| all.iter().all(|words| !self.answered(words).is_empty()));
        until_idle(&mut self.conn, &self.session);
        let new = self.new();
        let at: Vec<usize> = all.iter().map(|words| { let at = self.answered(words); assert_eq!(at.len(), 1, "{words}: {new:?}"); at[0] }).collect();
        let told = new.iter().position(|line| line.starts_with("echo: [from lico") && line.ends_with("| new context]")).expect("the hand-over");
        assert!(at.is_sorted() && told < at[0], "{told} {at:?} {new:?}");
    }

    pub(super) fn waits_on_the_disk(&self) -> bool { self.folder.join("openings").join(&self.session).exists() }
}

pub(super) fn words_of(message: &Value) -> String {
    message["message"]["content"][0]["text"].as_str().unwrap_or("").to_string()
}
