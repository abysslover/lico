//! The walk of the records of a program and the beginning of one (`every.rs`): the bounds, and the counts of a real folder (ignored; no word of a record is printed).

use std::path::PathBuf;
use std::time::Instant;

use serde_json::json;

use super::every::works_for;
use super::*;
use crate::testing::{claude, message, meta, put, title, Scratch, ID};

#[test]
fn a_folder_that_is_too_deep_is_not_looked_into_and_a_file_beside_the_records_is_none() {
    let scratch = Scratch::new("every-deep");
    let name = format!("rollout-2026-11-01T10-00-00-{ID}.jsonl");
    put(&scratch.0, &format!("sessions/1/2/3/4/5/6/{name}"), b"");
    for other in ["session.jsonl", "rollout-2026-11-01T10-00-00.jsonl", "rollout-0f3a9c52-1111-4222-8333-44445555666x.jsonl", &format!("{name}.prev-1"), &format!("{ID}.jsonl")] {
        put(&scratch.0, &format!("sessions/2026/11/01/{other}"), b"");
    }
    assert_eq!(every("codex", &scratch.0), []);
    put(&scratch.0, &format!("sessions/1/2/3/4/5/{name}"), b"");
    assert_eq!(every("codex", &scratch.0).len(), 1);
}

#[test]
fn the_record_of_a_sub_agent_is_known_by_its_name_and_the_folder_it_is_in() {
    for (path, parent) in [
        ("/w/projects/p/one/subagents/agent-a.jsonl", Some("one")),
        ("/w/projects/p/one/subagents/workflows/wf_1/agent-a.jsonl", Some("one")),
        ("/w/projects/p/one.jsonl", None),
        ("/w/projects/p/agent-a.jsonl", None),
        ("/w/projects/p/one/subagents/workflows/wf_1/journal.jsonl", None),
    ] {
        assert_eq!(works_for(std::path::Path::new(path)), parent, "{path}");
    }
}

#[test]
fn a_head_stops_at_its_bound_and_a_question_after_it_is_no_title() {
    let scratch = Scratch::new("every-bound");
    let long = json!({"type": "response_item", "payload": {"type": "message", "role": "developer", "content": [{"type": "input_text", "text": "x".repeat(300 << 10)}]}}).to_string();
    let record = |before: usize| [vec![meta("0.172.0")], vec![long.clone(); before], vec![message("user", "input_text", "the question", "2026-11-01T10:00:00Z")]].concat().iter().map(|l| format!("{l}\n")).collect::<String>();
    let title_of = |body: &[u8], name: &str| head("codex", &put(&scratch.0, name, body), &title).unwrap().title;
    assert_eq!(title_of(record(1).as_bytes(), "a.jsonl").as_deref(), Some("the question"));
    assert_eq!(title_of(record(2).as_bytes(), "b.jsonl"), None);
    assert_eq!(title_of(&lico_zstd::testing::raw_frame(record(1).as_bytes()), "a.jsonl.zst").as_deref(), Some("the question"));
    assert_eq!(title_of(&lico_zstd::testing::raw_frame(record(2).as_bytes()), "b.jsonl.zst"), None);
}

#[test]
fn a_file_beside_a_sub_agent_that_says_nothing_leaves_the_title_to_what_it_was_told_first() {
    let scratch = Scratch::new("every-beside");
    let path = put(&scratch.0, "projects/p/one/subagents/agent-a.jsonl", format!("{}\n", claude("user", "2.1.330", "2026-11-01T10:00:00Z", json!("look at it\nand more"))).as_bytes());
    for beside in [&b"no json"[..], b"{}", br#"{"description": " \n "}"#, br#"{"description": 5}"#] {
        put(&scratch.0, "projects/p/one/subagents/agent-a.meta.json", beside);
        assert_eq!(head("claude", &path, &title).unwrap().title.as_deref(), Some("look at it"));
    }
}

/// `LICO_RECORDS_PROGRAM=claude LICO_RECORDS_FOLDER=<folder> cargo test -p lico-records --lib -- --ignored --nocapture measure`: counts and times only.
#[test]
#[ignore = "reads the records of the program on this computer"]
fn measure_the_records_of_a_folder() {
    let (program, folder) = (std::env::var("LICO_RECORDS_PROGRAM").unwrap(), PathBuf::from(std::env::var("LICO_RECORDS_FOLDER").unwrap()));
    let walk = || {
        let begun = Instant::now();
        (every(&program, &folder), begun.elapsed())
    };
    let ((_, first), (all, second)) = (walk(), walk());
    let subs = all.iter().filter(|p| p.sub).count();
    println!("{program}: main {}, sub {subs}; first {first:?}, second {second:?}", all.len() - subs);
    for sub in [false, true] {
        let begun = Instant::now();
        let of: Vec<&Place> = all.iter().filter(|p| p.sub == sub).collect();
        let some: Vec<&Place> = of.iter().copied().step_by(of.len().div_ceil(200).max(1)).collect();
        let heads: Vec<Head> = some.iter().filter_map(|p| head(&program, &p.path, &title)).collect();
        let took = begun.elapsed();
        let count = |is: &dyn Fn(&Head) -> bool| heads.iter().filter(|h| is(h)).count();
        println!("  by name sub={sub}: {} asked, {} heads, title {}, folder {}, sub {}, parent {}, {took:?}", some.len(), heads.len(), count(&|h| h.title.is_some()), count(&|h| h.folder.is_some()), count(&|h| h.sub), count(&|h| h.parent.is_some()));
        // what a page of the record gives: a record of which nothing is said is one that no search finds
        let page = |p: &Place| After::open(&program, &p.path, 0, 0).ok().flatten().and_then(|mut r| r.page(4 << 20, false).ok()).unwrap_or_default();
        let (mut said, mut later) = (0, 0);
        for place in &some {
            let page = page(place);
            let all: Vec<_> = page.said.iter().chain(&page.told).collect();
            said += usize::from(!all.is_empty());
            later += usize::from(head(&program, &place.path, &title).is_some_and(|h| h.title.is_none()) && all.iter().any(|(_, s)| s.user && title(&s.text).is_some()));
        }
        println!("  something said on the first page: {said}; a title only after the head: {later}");
    }
}
