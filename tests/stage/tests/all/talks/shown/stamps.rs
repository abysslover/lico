//! The host remembers in which second each line of a session was written, beside its log, and says so when it is asked (`stamps`). It gives a run for the lines of one second: the first line and
//! the second.

use lico_stage::accounts::account;
use lico_stage::{host, lines, new_session, registered, wait_until, Conn, Folder, Host, Programs, Start};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::talks::common::{input, mode, next_second, seconds, text, valid};

type Run = (u64, u64);

/// One session of Codex and the host that keeps its times. The host can be ended as a crash does and started again.
struct Kept {
    run: Option<Host>,
    conn: Conn,
    session: String,
    generation: i64,
    retain: u32,
    folder: Folder,
}

#[track_caller]
fn started(folder: &Folder, retain: u32) -> Host {
    host(folder, Start { retain, ..Start::default() }.args(Programs::new().with(folder, "codex", &[]).args(folder)))
}

impl Kept {
    #[track_caller]
    fn new(retain: u32) -> Kept {
        let folder = Folder::new();
        let run = started(&folder, retain);
        let mut conn = run.conn();
        let of = account(&mut conn, "codex", "Work");
        let (session, generation) = new_session(&mut conn, "codex", json!({"account": of}));
        Kept { run: Some(run), conn, session, generation, retain, folder }
    }

    fn log(&self) -> PathBuf {
        self.folder.join("log")
    }

    fn times(&self) -> PathBuf {
        self.folder.join("log.times")
    }

    /// The file of the times of this session.
    fn file(&self) -> PathBuf {
        self.times().join(format!("{}.times", self.session))
    }

    fn segments(&self) -> Vec<PathBuf> {
        let begin = format!("{}.", self.session);
        let mut all: Vec<PathBuf> = std::fs::read_dir(self.log()).unwrap().map(|e| e.unwrap().path()).collect();
        all.retain(|path| path.extension().is_some_and(|kind| kind == "seg") && path.file_name().unwrap().to_str().unwrap().starts_with(&begin));
        all.sort();
        all
    }

    /// The person says `words`, and the turn is over.
    #[track_caller]
    fn say(&mut self, words: &str) {
        self.conn.ok(input(&self.session, self.generation, &format!("t-{}", words.replace(' ', "-")), words));
        let (log, end) = (self.log(), format!("echo: {words}"));
        wait_until(|| lines(&log, &self.session).contains(&end) && self.conn.session(&self.session).get("busy_since").is_none());
    }

    /// The number after the one of the last line.
    #[track_caller]
    fn end(&mut self) -> u64 {
        self.conn.session(&self.session)["seq"].as_u64().unwrap() + 1
    }

    #[track_caller]
    fn stamps(&mut self, from: u64, until: u64) -> Value {
        valid(&mut self.conn, json!({"op": "stamps", "session": self.session, "from": from, "until": until}))
    }

    #[track_caller]
    fn runs(&mut self, from: u64, until: u64) -> Vec<Run> {
        runs(&self.stamps(from, until)["stamps"])
    }

    #[track_caller]
    fn all(&mut self) -> Vec<Run> {
        self.runs(0, 100_000)
    }

    fn stop(&mut self) {
        self.run.take().unwrap().stop();
    }

    #[track_caller]
    fn start(&mut self) {
        let run = started(&self.folder, self.retain);
        self.conn = run.conn();
        self.run = Some(run);
    }

    #[track_caller]
    fn resume(&mut self) {
        let made = self.conn.ok(json!({"op": "session.resume", "session": self.session, "generation": self.generation}));
        self.generation = made["generation"].as_i64().unwrap();
    }
}

#[track_caller]
fn runs(of: &Value) -> Vec<Run> {
    serde_json::from_value(of.clone()).unwrap_or_else(|cause| panic!("{cause}: {of}"))
}

fn forward(all: &[Run]) -> bool {
    all.windows(2).all(|two| two[0].0 < two[1].0)
}

#[test]
fn each_second_in_which_something_was_written_is_a_run_and_a_question_for_a_part_brings_the_runs_that_cover_it() {
    let mut kept = Kept::new(100_000);
    let first = seconds();
    kept.say("one");
    next_second();
    kept.say("two");
    let (last, end) = (seconds(), kept.end());
    let reply = kept.stamps(0, end);
    assert_eq!((&reply["session"], &reply["from"], &reply["until"]), (&json!(kept.session), &json!(0), &json!(end)));
    let every = runs(&reply["stamps"]);
    assert!(every.len() >= 2 && every[0].0 == 0 && forward(&every), "{every:?}");
    assert!(every.iter().all(|(_, at)| (first - 2..=last + 1).contains(at)), "{every:?} between {first} and {last}");
    assert!(every[every.len() - 1].1 > every[0].1, "{every:?}");
    assert!((every.len() as u64) < end, "the lines of one second share a run");

    let second = every[1].0;
    assert!(second >= 2, "{every:?}");
    assert_eq!(kept.runs(1, end), every, "from inside the first run");
    assert_eq!(kept.runs(second - 1, end), every, "from its last line");
    assert_eq!(kept.runs(second, end), every[1..], "from the line that begins the second");
    assert_eq!(kept.runs(0, second), every[..1], "a run that begins at the end is not in");
    assert_eq!(kept.runs(5, 5), []);
    assert_eq!(kept.runs(end + 1000, end + 2000).first(), every.last(), "past the end the last run still covers");
}

#[test]
fn the_times_stand_beside_the_log_for_the_owner_alone_and_outlive_a_crash() {
    let mut kept = Kept::new(100_000);
    kept.say("one");
    next_second();
    kept.say("two");
    let end = kept.end();
    let before = kept.runs(0, end);
    let file = kept.file();
    wait_until(|| file.exists());
    assert_eq!(std::fs::metadata(&file).unwrap().len(), 16 * before.len() as u64);
    assert_eq!((mode(&file), mode(&kept.times())), (0o600, 0o700));
    // an older build starts on the folder of the log only when nothing new is in it
    let strange = |path: &Path| path.is_dir() || path.extension().is_some_and(|kind| kind == "times");
    assert!(!std::fs::read_dir(kept.log()).unwrap().any(|e| strange(&e.unwrap().path())));

    kept.stop();
    kept.start();
    assert_eq!(kept.runs(0, end), before);
    kept.resume();
    next_second();
    kept.say("three");
    let after = kept.all();
    assert_eq!(after[..before.len()], before);
    assert!(after.last().unwrap().0 >= end, "{after:?}");
}

#[test]
fn a_damaged_file_of_times_is_mended_and_without_one_only_the_lines_written_since_have_a_time() {
    let mut kept = Kept::new(100_000);
    kept.say("one");
    let (end, file) = (kept.end(), kept.file());
    wait_until(|| file.exists());
    kept.stop();
    let whole = std::fs::read(&file).unwrap();
    std::fs::write(&file, [&whole[..], &[1, 2, 3]].concat()).unwrap();
    kept.start();
    assert_eq!(kept.runs(0, end)[0].0, 0);
    assert_eq!((std::fs::read(&file).unwrap(), mode(&file)), (whole, 0o600), "the torn end is cut off");

    kept.stop();
    std::fs::remove_file(&file).unwrap(); // as beside a log of an older build
    kept.start();
    assert_eq!(kept.runs(0, end), []);
    kept.resume();
    kept.say("two");
    let since = kept.all();
    assert!(since.first().is_some_and(|run| run.0 >= end), "{since:?}");
}

#[test]
fn the_times_of_a_session_go_with_it_and_a_start_clears_those_of_sessions_nobody_knows_and_nothing_else() {
    let mut kept = Kept::new(100_000);
    let of = kept.conn.session(&kept.session)["account"].clone();
    let (gone, generation) = new_session(&mut kept.conn, "codex", json!({"account": of}));
    kept.say("one");
    kept.conn.ok(input(&gone, generation, "t-1", "one"));
    let (file, its_file) = (kept.file(), kept.times().join(format!("{gone}.times")));
    wait_until(|| file.exists() && its_file.exists());
    kept.conn.ok(json!({"op": "session.purge", "session": gone, "generation": generation}));
    assert!(!its_file.exists() && file.exists());
    wait_until(|| registered(&kept.folder, &kept.session).is_some());
    kept.stop();
    let (stray, foreign) = (kept.times().join("zzzzzzzz.times"), kept.times().join("notes.txt"));
    std::fs::write(&stray, [0u8; 16]).unwrap();
    std::fs::write(&foreign, "mine").unwrap();
    kept.start();
    wait_until(|| !stray.exists());
    assert_eq!(std::fs::read_to_string(&foreign).unwrap(), "mine");
    assert!(file.exists());
}

#[test]
fn a_wrong_question_for_times_is_refused_and_an_answer_is_never_long() {
    let mut kept = Kept::new(100_000);
    assert!(kept.conn.ok(json!({"op": "hello"}))["ops"].as_array().unwrap().contains(&json!("stamps")));
    assert_eq!(kept.conn.refused(json!({"op": "stamps", "session": "nope", "from": 0, "until": 10})), "unknown_session");
    let wrong = [
        json!({"from": -1, "until": 5}),
        json!({"from": 0, "until": -1}),
        json!({"from": "0", "until": 5}),
        json!({"from": 0}),
        json!({"until": 5}),
        json!({"from": 0, "until": 5, "extra": 1}),
        json!({"from": 1.5, "until": 5}),
    ];
    for mut request in wrong {
        request["op"] = "stamps".into();
        request["session"] = json!(kept.session);
        assert_eq!(kept.conn.refused(request.clone()), "bad_request", "{request}");
    }
    assert_eq!(kept.conn.refused(json!({"op": "stamps", "from": 0, "until": 5})), "bad_request");
    assert!(kept.runs(0, 1_000_000_000_000).len() <= 2048);
}

#[test]
fn the_times_of_what_the_log_dropped_go_with_it_and_the_oldest_line_that_stays_keeps_its_own() {
    let mut kept = Kept::new(32);
    for k in 0..16 {
        kept.say(&format!("turn {k}"));
        std::thread::sleep(Duration::from_millis(220)); // the lines are spread over some seconds
    }
    let oldest = kept.conn.ok(json!({"op": "history", "session": kept.session, "before": 1, "limit": 1}))["oldest"].as_u64().unwrap();
    assert!(oldest > 0, "the log dropped its first part");
    let all = kept.all();
    assert!(all.len() >= 3 && all[0].0 <= oldest && oldest < all[1].0, "{oldest}: {all:?}");
}

/// Cuts the only file of a log after its first `keep` lines, as a log looks that lost its last ones.
#[track_caller]
fn cut(file: &Path, keep: u64) {
    let data = std::fs::read(file).unwrap();
    let at = (0..keep).fold(0, |at, _| at + 12 + u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize);
    std::fs::write(file, &data[..at]).unwrap();
}

#[test]
fn the_times_of_lines_the_log_lost_are_forgotten_and_the_lines_that_take_their_numbers_have_their_own() {
    let mut kept = Kept::new(100_000);
    kept.say("one");
    next_second();
    kept.say("two");
    let before = kept.all();
    assert!(before.len() >= 2, "{before:?}");
    // the log is cut right after the line that begins the last run: this run stays and the next one goes
    let stays = before.last().unwrap().0 + 1;
    next_second();
    kept.say("three");
    let all = kept.all();
    assert!(all[..before.len()] == before && all.last().unwrap().0 > stays, "{all:?}");
    let file = kept.file();
    wait_until(|| std::fs::metadata(&file).unwrap().len() >= 16 * all.len() as u64);
    kept.stop();
    let parts = kept.segments();
    assert_eq!(parts.len(), 1, "{parts:?}");
    cut(&parts[0], stays);
    kept.start();
    assert_eq!(kept.end(), stays);
    assert_eq!(kept.all(), before);
    assert_eq!(std::fs::metadata(&file).unwrap().len(), 16 * before.len() as u64, "the file does not keep them either");
    kept.resume();
    next_second();
    kept.say("four");
    let again = kept.all();
    assert!(again[..before.len()] == before && again.last().unwrap().0 >= stays, "{again:?}");
}

#[test]
fn lines_whose_time_was_never_kept_have_an_estimate_from_the_files_of_the_log_and_it_is_marked_where_the_true_times_begin() {
    let mut kept = Kept::new(64);
    for k in 0..12 {
        kept.say(&format!("turn {k}"));
        if kept.segments().len() >= 3 {
            break;
        }
    }
    let (end, file) = (kept.end(), kept.file());
    wait_until(|| file.exists());
    let fresh = kept.stamps(0, end);
    assert_eq!((&fresh["exact_from"], &fresh["approx"]), (&json!(0), &json!([])), "every line of this build has its time");
    kept.stop();
    let parts = kept.segments();
    assert!(parts.len() >= 3, "{parts:?}");
    std::fs::remove_file(&file).unwrap(); // as beside a log of an older build, whose files were last written 1000 seconds one after the other
    let base = seconds() - 10 * 86_400;
    for (part, n) in parts.iter().zip(0..) {
        lico_stage::seeds::changed_at(part, base + 1000 * n);
    }
    kept.start();
    let old = kept.stamps(0, end);
    assert_eq!((&old["stamps"], &old["exact_from"]), (&json!([]), &Value::Null));
    let guess = runs(&old["approx"]);
    assert_eq!(guess[0], (0, base));
    assert!(forward(&guess) && guess.windows(2).all(|two| two[0].1 <= two[1].1), "{guess:?}");
    assert_eq!(guess.last().unwrap().1, base + 1000 * (parts.len() as u64 - 1), "the last lines are of the last write");
    let second: u64 = parts[1].file_name().unwrap().to_str().unwrap().split('.').nth(1).unwrap().parse().unwrap();
    assert!(guess.iter().any(|(from, at)| *from >= second && base < *at && *at <= base + 1000), "the lines of the second file lie between the two writes: {second} {guess:?}");
    assert!(guess.iter().any(|(from, at)| *from >= second && base < *at && *at < base + 1000), "and are spread between them: {second} {guess:?}");
    assert!(guess.len() <= 32 * parts.len() && guess.len() <= 2048);
    let middle = runs(&kept.stamps(second + 3, second + 6)["approx"]);
    assert!(middle.first().is_some_and(|run| run.0 <= second + 3), "the run that covers the first line comes first: {middle:?}");

    kept.resume();
    kept.say("after");
    let both = kept.stamps(0, 100_000);
    let (exact, guess) = (runs(&both["stamps"]), runs(&both["approx"]));
    assert!(!exact.is_empty() && both["exact_from"] == exact[0].0 && exact[0].0 >= end, "{both}");
    assert!(!guess.is_empty() && guess.iter().all(|run| run.0 < exact[0].0 && run.1 <= exact[0].1), "the estimate stays below the first true time: {both}");
    assert!(guess.iter().all(|run| run.1 <= base + 1000 * (parts.len() as u64 - 1)), "what is written now moves no old line: {both}");
    assert!(text(&both["session"]) == kept.session);
}
