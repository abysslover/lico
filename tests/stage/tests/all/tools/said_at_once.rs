//! What is said in any conversation of this machine is found at once, with no record opened by the search (M33-P52): the host reads each record on while its program writes, keeps what was said in a store of its
//! own, and goes on from there when it starts again. The records are those of the three programs in a private home, written as the programs write them.

use lico_stage::{flows::three_programs, host, seeds, wait_upto, Folder, Host, Start};
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CLAUDE: &str = "7c1d2e3f-0000-4000-8000-0000000000a1";
const CODEX: &str = "7c1d2e3f-0000-4000-8000-0000000000c1";
const AGY: &str = "7c1d2e3f-0000-4000-8000-0000000000e1";
const TWO: &str = "7c1d2e3f-0000-4000-8000-0000000000a2";
const SECRET: &str = "hunter2-is-not-for-a-reader";
/// A look is every half second; the rest is for a machine that does other things.
const AT_ONCE: Duration = Duration::from_secs(3);

struct Place {
    host: Host,
    folder: Folder,
}

impl Place {
    fn start(&self) -> Host {
        begin(&self.folder)
    }

    #[track_caller]
    fn found(&self, query: &str) -> Value {
        self.host.conn().ok(json!({"op": "find.words", "query": query}))
    }

    /// The answer once the store has every conversation.
    #[track_caller]
    fn filled(&self, count: u64) {
        let mut last = Value::Null;
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(10) {
            last = self.found("nothing-has-this");
            if last["history"]["state"] == "fresh" && last["history"]["covered"] == count {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the store has not got all of them: {last}");
    }

    /// Waits until `query` is found, and says what was found and how long it took.
    #[track_caller]
    fn soon(&self, query: &str) -> (Value, Duration) {
        let began = Instant::now();
        let answer = wait_upto(Duration::from_secs(10), || Some(self.found(query)).filter(|answer| answer["matched"] != 0));
        (answer, began.elapsed())
    }
}

fn begin(folder: &Folder) -> Host {
    host(folder, Start::default().args(three_programs(folder, "yes")))
}

fn append(record: &Path, line: &Value) {
    std::fs::OpenOptions::new().append(true).open(record).unwrap().write_all(format!("{line}\n").as_bytes()).unwrap();
}

/// One conversation of each program, and a host that has them in its store.
#[track_caller]
fn three_conversations() -> (Place, PathBuf, PathBuf) {
    let folder = Folder::new();
    let (home, work) = (folder.join("home"), folder.folder("work").canonicalize().unwrap());
    let cwd = work.to_str().unwrap();
    let claude = seeds::claude(&home.join(".claude"), "-work", CLAUDE, cwd, "where is the ferry timetable", "In the blue binder.", 1_793_527_200);
    let codex = seeds::codex(&home.join(".codex"), CODEX, cwd, "paint the harbour", "It is painted green.", 1_793_527_100);
    seeds::agy_marked(&home, AGY, &seeds::agy_turns(3));
    seeds::agy_history(&home, &[seeds::agy_prompt("the first question", 1_793_527_000_000, cwd, Some(AGY))]);

    let place = Place { host: begin(&folder), folder };
    place.filled(3);
    (place, claude, codex)
}

fn named(answer: &Value) -> Vec<&str> {
    answer["hits"].as_array().unwrap().iter().map(|hit| hit["handle"].as_str().unwrap().split(':').nth(1).unwrap()).collect()
}

#[test]
fn what_is_said_in_a_conversation_is_found_at_once_and_no_record_is_opened_for_it() {
    let (p, claude, codex) = three_conversations();
    for (query, id) in [("blue binder", CLAUDE), ("painted green", CODEX), ("shown 2", AGY)] {
        let answer = p.found(query);
        assert_eq!(named(&answer), [id], "{query}: {answer}");
        let text = answer["text"].as_str().unwrap();
        assert!(text.contains("(3 looked at, 0 read, 0 could not be read, 2 ruled out by the index)") && answer["hits"][0]["said"].as_str().unwrap().starts_with("agent: "), "{text}");
    }
    let index = p.host.conn().ok(json!({"op": "numbers.read"}))["index"].take();
    assert!(index["held"] == 3 && index["of"] == 3 && index["building"] == false, "the Dashboard says so: {index}");

    append(&claude, &seeds::claude_said("/work", "user", "기차표는 어디에 있지"));
    let (answer, took) = p.soon("차표");
    assert!(named(&answer) == [CLAUDE] && answer["hits"][0]["said"] == "person: 기차표는 어디에 있지" && took < AT_ONCE, "{took:?} {answer}");
    assert_eq!(named(&p.found("표")), [CLAUDE], "one letter is enough");

    // a message of many lines, as another session sends one
    let long: Vec<String> = (1..=40).map(|n| if n == 30 { "and the lantern is in the cellar".into() } else { format!("line {n} of the message") }).collect();
    append(&codex, &seeds::codex_said("user", &long.join("\n")));
    let (answer, took) = p.soon("lantern cellar");
    assert!(named(&answer) == [CODEX] && answer["hits"][0]["said"].as_str().unwrap().contains("lantern is in the cellar") && took < AT_ONCE, "{took:?} {answer}");

    // a conversation that begins now, outside Lico, is in the list by itself some time later: until then the list does not have it, and no search does
    assert_eq!(p.found("ferry lantern")["matched"], 0, "a word of each of two conversations");
}

#[test]
fn a_host_that_starts_again_has_what_was_said_and_reads_on_what_was_said_meanwhile() {
    let (mut p, claude, _) = three_conversations();
    p.host.stop();
    append(&claude, &seeds::claude_said("/work", "assistant", "The spare lamp is on the shelf."));
    p.host = p.start();
    let (answer, _) = p.soon("spare lamp");
    assert_eq!(named(&answer), [CLAUDE]);
    p.filled(3);
    let old = p.found("blue binder");
    assert!(named(&old) == [CLAUDE] && old["text"].as_str().unwrap().contains(" 0 read,"), "{old}");
}

#[test]
fn the_store_is_the_owners_alone_holds_no_secret_and_keeps_what_was_said_when_a_record_is_deleted() {
    let (p, claude, _) = three_conversations();
    append(&claude, &seeds::claude_said("/work", "user", &format!("the gate opens, my password: {SECRET}")));
    p.soon("gate opens");
    let kept = p.folder.join("said");
    let holds = |word: &str| files(&kept).iter().any(|file| std::fs::read(file).unwrap().windows(word.len()).any(|w| w == word.as_bytes()));
    assert_eq!(std::fs::metadata(&kept).unwrap().permissions().mode() & 0o777, 0o700);
    for file in files(&kept) {
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600, "{}", file.display());
    }
    assert!(holds("the gate opens") && !holds(SECRET));

    std::fs::remove_file(&claude).unwrap();
    let answer = wait_upto(Duration::from_secs(10), || Some(p.found("blue binder")).filter(|answer| answer["hits"][0]["gone"] == true));
    assert!(named(&answer) == [CLAUDE] && answer["hits"][0]["said"] == "agent: In the blue binder.", "{answer}");
    assert!(answer["text"].as_str().unwrap().contains("[its record is gone]"), "{answer}");
}

#[test]
fn a_search_says_of_which_sort_a_conversation_is_and_looks_at_those_of_the_sorts_it_names() {
    let folder = Folder::new();
    let (claude, work) = (folder.join("home/.claude"), folder.folder("work").canonicalize().unwrap());
    let cwd = work.to_str().unwrap();
    let main = seeds::claude(&claude, "-work", CLAUDE, cwd, "a walnut for me", "One walnut.", 1_793_527_200);
    seeds::claude(&claude, "-work", TWO, cwd, "[from session 'One' (s000001) | 10:00 | message | 8 B]\na walnut", "The walnut is sent.", 1_793_527_100);
    let sub = main.with_extension("").join("subagents/agent-1.jsonl");
    seeds::record(&sub, &[seeds::claude_said("/elsewhere", "user", "count the walnuts"), seeds::claude_said("/elsewhere", "assistant", "Nine walnuts.")], 1_793_527_300);
    let p = Place { host: begin(&folder), folder };
    let seen = |sorts: Value| {
        let mut ask = json!({"op": "find.words", "query": "walnut"});
        if !sorts.is_null() {
            ask["sorts"] = sorts;
        }
        p.host.conn().ok(ask)["hits"].as_array().unwrap().iter().map(|hit| (hit["handle"].as_str().unwrap().split_once(':').unwrap().1.to_string(), hit["sort"].as_str().unwrap().to_string())).collect::<Vec<_>>()
    };
    let agent = format!("{CLAUDE}/agent-1");
    let of = |id: &str, sort: &str| (id.to_string(), sort.to_string());
    let all = [of(CLAUDE, "main"), of(TWO, "between"), of(&agent, "sub")];
    let began = Instant::now();
    while seen(Value::Null) != all {
        assert!(began.elapsed() < Duration::from_secs(10), "{:?}", p.found("walnut"));
        std::thread::sleep(Duration::from_millis(50));
    }
    for one in &all {
        assert_eq!(seen(json!([one.1])), std::slice::from_ref(one));
    }
    let sub = p.host.conn().ok(json!({"op": "find.words", "query": "nine", "sorts": ["sub"]}))["hits"][0].take();
    assert_eq!((&sub["parent"], &sub["title"], &sub["folder"], &sub["gone"]), (&json!(format!("claude:{CLAUDE}")), &json!("count the walnuts"), &json!(cwd), &json!(false)), "{sub}");
    assert_eq!(p.host.conn().refused(json!({"op": "find.words", "query": "nine", "sorts": ["other"]})), "bad_request");
}

fn files(at: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(at).unwrap().map(|entry| entry.unwrap().path()).filter(|path| path.is_file()).collect()
}

#[test]
fn a_store_that_is_damaged_is_made_again() {
    let (mut p, ..) = three_conversations();
    p.host.stop();
    let store = files(&p.folder.join("said")).into_iter().max_by_key(|file| std::fs::metadata(file).unwrap().len()).unwrap();
    std::fs::write(&store, "this is no store ".repeat(600)).unwrap();
    p.host = p.start();
    p.filled(3);
    assert_eq!(named(&p.found("blue binder")), [CLAUDE]);
}

#[test]
fn what_only_a_damaged_store_had_is_found_in_the_new_one() {
    let (mut p, claude, _) = three_conversations();
    std::fs::remove_file(&claude).unwrap();
    wait_upto(Duration::from_secs(10), || Some(p.found("blue binder")).filter(|answer| answer["hits"][0]["gone"] == true));
    p.host.stop();
    let store = p.folder.join("said/said.sqlite");
    let mut bytes = std::fs::read(&store).unwrap();
    bytes[..64].fill(b'x'); // its head: no program opens it any more
    std::fs::write(&store, bytes).unwrap();
    p.host = p.start();
    let (answer, _) = p.soon("blue binder");
    assert!(named(&answer) == [CLAUDE] && answer["hits"][0]["gone"] == true, "{answer}");
    assert_eq!(named(&p.soon("painted green").0), [CODEX], "and the records are read again");
}
