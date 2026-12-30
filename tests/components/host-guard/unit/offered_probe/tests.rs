//! The host asks a program what it offers (`offered_probe.rs`): the kept answer, and the question itself put to small stand-in programs (shell scripts that answer as the real ones do:
//! `claude` to `initialize`, `codex app-server` to `initialize` and `model/list`).

use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

fn model(id: &str) -> Model {
    Model { id: id.into(), name: id.into(), efforts: vec!["low".into()] }
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_probe_{tag}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A stand-in program: `/bin/sh` with a script (the flags the host adds come after it and are ignored).
fn stand_in(dir: &Path, script: &str) -> (PathBuf, Vec<String>) {
    let file = dir.join("program.sh");
    std::fs::write(&file, script).unwrap();
    (PathBuf::from("/bin/sh"), vec![file.display().to_string()])
}

const CLAUDE_ANSWER: &str = r#"read line; case "$line" in *'"subtype":"initialize"'*'"request_id":"lico-probe-1"'*|*'"request_id":"lico-probe-1"'*'"subtype":"initialize"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"lico-probe-1","response":{"models":[{"value":"default","displayName":"Default (recommended)","supportsEffort":true,"supportedEffortLevels":["low","medium","high","xhigh","max"]},{"value":"haiku","displayName":"Haiku","supportsEffort":true,"supportedEffortLevels":["low","medium","high","xhigh","max"]}]}}}';; esac"#;

const CODEX_ANSWER: &str = r#"told=0; while read line; do case "$line" in
  *'"method":"initialize"'*) echo '{"id":1,"result":{"userAgent":"stand-in"}}';;
  *'"method":"initialized"'*) told=1;;
  *'"method":"model/list"'*) [ $told = 1 ] && echo '{"id":2,"result":{"data":[{"id":"big","model":"big","displayName":"Big","hidden":false,"supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"high"}]}]}}';;
esac; done"#;

// ---------------------------------------------------------------- the kept answer

#[test]
fn the_program_is_asked_once_and_its_answer_is_kept() {
    let (cache, asked) = (Cache::new(), AtomicUsize::new(0));
    let ask = || {
        asked.fetch_add(1, Ordering::SeqCst);
        vec![model("a")]
    };
    assert_eq!(cache.models("codex", ask).len(), 1);
    assert_eq!(cache.models("codex", || panic!("asked again")).len(), 1, "the kept answer is given");
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    assert!(cache.models("claude", Vec::new).is_empty(), "the other provider has its own place");
}

#[test]
fn a_failure_is_remembered_so_a_window_opened_again_does_not_start_the_program_again() {
    let cache = Cache::new();
    assert!(cache.models("codex", Vec::new).is_empty());
    assert!(cache.models("codex", || panic!("asked again within the failure's time")).is_empty());
}

#[test]
fn what_a_live_session_says_is_given_to_the_sessions_that_cannot() {
    let cache = Cache::new();
    cache.remember("claude", &[model("haiku")]);
    assert_eq!(cache.models("claude", || panic!("asked")), vec![model("haiku")]);
    cache.remember("claude", &[]);
    assert_eq!(cache.models("claude", || panic!("asked")), vec![model("haiku")], "a session that said nothing does not wipe what is kept");
    cache.remember("claude", &[model("opus")]);
    assert_eq!(cache.models("claude", || panic!("asked")), vec![model("opus")], "the latest word of a live session replaces it");
}

#[test]
fn an_answer_is_believed_for_six_hours_and_a_failure_for_twenty_seconds() {
    let (said, failed) = (Kept::Said(Instant::now(), vec![model("a")]), Kept::Failed(Instant::now()));
    assert!(said.believed(Duration::from_secs(6 * 3600 - 1)) && !said.believed(Duration::from_secs(6 * 3600)), "an answer: six hours");
    assert!(failed.believed(Duration::from_secs(19)) && !failed.believed(Duration::from_secs(20)), "a failure: twenty seconds");
    assert!(said.believed(Duration::from_secs(21)), "a failure's time is not an answer's");
}

#[test]
fn a_kept_answer_that_is_too_old_is_asked_again() {
    let cache = Cache::new();
    let old = Instant::now().checked_sub(Duration::from_secs(10)).unwrap_or_else(Instant::now);
    cache.put("codex", Kept::Said(old, vec![model("a")]));
    assert_eq!(cache.models("codex", || panic!("asked: ten seconds is not old for an answer")), vec![model("a")]);
    assert_eq!(cache.lookup("codex"), Some(vec![model("a")]));
    assert_eq!(cache.lookup("claude"), None, "nothing kept for the other provider");
}

#[test]
fn a_provider_without_this_question_is_not_asked() {
    let cache = Cache::new();
    assert!(cache.models("agy", || panic!("asked")).is_empty());
    cache.remember("agy", &[model("x")]);
    assert!(cache.models("agy", || panic!("asked")).is_empty());
}

#[test]
fn callers_at_the_same_time_make_one_question() {
    let (cache, asked) = (Cache::new(), AtomicUsize::new(0));
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                let got = cache.models("claude", || {
                    asked.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(150));
                    vec![model("a"), model("b")]
                });
                assert_eq!(got.len(), 2, "every caller gets the answer");
            });
        }
    });
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[test]
fn a_silent_program_is_given_up_on_at_the_end_of_the_wait() {
    let (_tx, rx) = mpsc::channel::<Value>();
    let started = Instant::now();
    assert!(reply(&rx, Instant::now() + Duration::from_millis(60), |_| true).is_none());
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(reply(&rx, Instant::now() - Duration::from_millis(1), |_| true).is_none(), "an end that has passed waits not at all");
}

// ---------------------------------------------------------------- the question put to a program

#[test]
fn claude_is_asked_initialize_and_its_models_are_read_with_haiku() {
    let dir = scratch("claude");
    let (program, args) = stand_in(&dir, &format!("{CLAUDE_ANSWER}\nsleep 30\n"));
    let started = Instant::now();
    let models = ask("claude", &program, &args, WAIT);
    assert!(started.elapsed() < Duration::from_secs(3), "the program is stopped, not waited for");
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["default", "haiku"]);
    assert_eq!(models[1].efforts, ["low", "medium", "high", "xhigh", "max"], "every level the program names, the strongest too");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn codex_is_asked_initialize_then_model_list() {
    let dir = scratch("codex");
    let (program, args) = stand_in(&dir, CODEX_ANSWER);
    let models = ask("codex", &program, &args, WAIT);
    assert_eq!(models.len(), 1);
    assert_eq!((models[0].id.as_str(), models[0].name.as_str()), ("big", "Big"));
    assert_eq!(models[0].efforts, ["low", "high"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_program_starts_in_a_private_home_with_nothing_of_the_person_and_nothing_is_left_behind() {
    let dir = scratch("home");
    let note = dir.join("note.txt");
    // the script says what it was given, answers, and leaves a helper behind (a wrapper's way) that the stop must reach too
    let script = format!("echo \"$HOME|$CODEX_HOME|$PWD|$(env | wc -l)\" > {n}\nsleep 40 &\necho $! >> {n}\n{CLAUDE_ANSWER}\nsleep 30\n", n = note.display());
    let (program, args) = stand_in(&dir, &script);
    let models = ask("claude", &program, &args, WAIT);
    assert_eq!(models.len(), 2);
    let text = std::fs::read_to_string(&note).unwrap();
    let mut parts = text.lines();
    let fields: Vec<&str> = parts.next().unwrap().split('|').collect();
    let real_home = std::env::var("HOME").unwrap_or_default();
    assert!(fields[0].contains("lico-offered-") && fields[0] != real_home, "a home of its own, not the person's: {}", fields[0]);
    assert!(fields[1].starts_with(fields[0]) && fields[2] == fields[0], "the provider home is inside it and it starts there");
    assert!(fields[3].trim().parse::<usize>().unwrap() <= 8, "only the path, the language, two homes and what the shell adds: {}", fields[3]);
    assert!(!Path::new(fields[0]).exists(), "the home is removed when the question is over");
    let helper: u32 = parts.next().unwrap().trim().parse().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let alive = std::fs::read_to_string(format!("/proc/{helper}/stat")).map(|s| !s.contains(") Z")).unwrap_or(false);
    assert!(!alive, "the helper the program left behind is stopped with it");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_program_that_refuses_or_is_silent_or_is_missing_gives_no_models() {
    let dir = scratch("bad");
    let refuse = r#"read line; echo '{"type":"control_response","response":{"subtype":"error","request_id":"lico-probe-1","error":"no"}}'"#;
    let wrong_ticket = r#"read line; echo '{"type":"control_response","response":{"subtype":"success","request_id":"other","response":{"models":[{"value":"haiku"}]}}}'"#;
    let nothing_named = r#"read line; echo '{"type":"control_response","response":{"subtype":"success","request_id":"lico-probe-1","response":{"models":[]}}}'"#;
    for (name, script) in [("refuses", refuse), ("another ticket", wrong_ticket), ("names none", nothing_named), ("exits", "exit 0"), ("prints garbage", "echo not json; echo '{'")] {
        let (program, args) = stand_in(&dir, script);
        assert!(ask("claude", &program, &args, WAIT).is_empty(), "{name}");
    }
    assert!(ask("claude", Path::new("/nonexistent/claude-program"), &[], WAIT).is_empty(), "a program that is not there");
    let (program, args) = stand_in(&dir, r#"while read line; do case "$line" in *'"initialize"'*) echo '{"id":1,"result":{}}';; *'"model/list"'*) echo '{"id":2,"error":{"message":"no"}}';; esac; done"#);
    assert!(ask("codex", &program, &args, WAIT).is_empty(), "codex refuses the list");
    let (program, args) = stand_in(&dir, r#"while read line; do case "$line" in *'"method":"model/list"'*) echo '{"id":2,"result":{"data":[{"id":"big","model":"big"}]}}';; esac; done"#);
    assert!(ask("codex", &program, &args, Duration::from_millis(400)).is_empty(), "codex that does not answer initialize is not asked for a list");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_host_waits_for_the_answer_at_most_the_wait_it_is_given_and_the_window_is_not_kept_waiting() {
    assert!(WAIT >= Duration::from_secs(1) && WAIT < Duration::from_secs(5), "the program answers in under a second and the window waits five for the host");
    let dir = scratch("slow");
    let (program, args) = stand_in(&dir, &format!("sleep 1; {CLAUDE_ANSWER}\nsleep 30\n"));
    let started = Instant::now();
    assert!(ask("claude", &program, &args, Duration::from_millis(300)).is_empty(), "an answer that comes after the wait is not waited for");
    assert!(started.elapsed() < Duration::from_millis(900), "{:?}", started.elapsed());
    assert_eq!(ask("claude", &program, &args, Duration::from_secs(4)).len(), 2, "and the same answer is taken when the wait is long enough");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_marker_of_a_double_is_not_given_to_the_program() {
    let said = |list: &[&str]| program_args(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(said(&["app-server", "--lico-mcp", "--received", "x"]), ["app-server", "--received", "x"]);
    assert_eq!(said(&[]), Vec::<String>::new());
}

#[test]
fn a_program_that_never_stops_talking_is_cut_at_a_megabyte() {
    let dir = scratch("flood");
    // two megabytes of lines that are not messages, then a good answer: the answer is past the limit and is never read
    let script = format!("read line; yes aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | head -c 2000000\n{CLAUDE_ANSWER}\nsleep 30\n");
    let (program, args) = stand_in(&dir, &script);
    let started = Instant::now();
    assert!(ask("claude", &program, &args, WAIT).is_empty(), "what is past a megabyte is not read");
    assert!(started.elapsed() < Duration::from_secs(3));
    let _ = std::fs::remove_dir_all(&dir);
}

/// By hand, never in the suite (it needs the programs installed): `cargo test -p lico --bin lico -- --ignored --nocapture real_programs`. The two real programs are asked as the host asks them, without any sign-in.
#[test]
#[ignore]
fn real_programs_say_what_they_offer_without_a_sign_in() {
    let found = |name: &str| std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join(name)).find(|p| p.is_file());
    if let Some(claude) = found("claude") {
        let started = Instant::now();
        let models = ask("claude", &claude, &[], WAIT);
        println!("claude: {:?} in {:?}", models.iter().map(|m| format!("{}={}", m.id, m.name)).collect::<Vec<_>>(), started.elapsed());
        assert!(models.iter().any(|m| m.id == "haiku"), "the program itself names Haiku");
    }
    if let Some(codex) = found("codex") {
        let started = Instant::now();
        let models = ask("codex", &codex, &["app-server".to_string()], WAIT);
        println!("codex: {:?} in {:?}", models.iter().map(|m| format!("{}={}:{}", m.id, m.name, m.efforts.join("/"))).collect::<Vec<_>>(), started.elapsed());
        assert!(!models.is_empty(), "the program names its models");
    }
}
