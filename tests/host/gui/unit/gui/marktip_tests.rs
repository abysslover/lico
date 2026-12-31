use super::*;
use lico_memguard::Level::{Ok as Fine, Orange, Red};

const NOW: u64 = 2_000_000_000;

fn row(max_rss_mb: u64, fill: Option<u64>) -> Row {
    Row {
        session: "s1".into(), provider: "claude".into(), state: "running".into(), max_rss_kb: max_rss_mb * 1024, rss_kb: 900 * 1024, processes: 3,
        fill: fill.map(|used| (used, Some(1_000_000))), ..Default::default()
    }
}

fn said(row: &Row) -> Vec<String> {
    lines(row, NOW).into_iter().map(|(_, text)| text).collect()
}

#[test]
fn both_the_memory_and_the_context_are_said_and_each_has_its_own_picture() {
    let it = row(100, Some(120_000));
    assert_eq!(said(&it), ["Memory 900 MiB, 3 processes", "Context 120k"]);
    assert_eq!(lines(&it, NOW).into_iter().map(|(mark, _)| mark).collect::<Vec<_>>(), [Mark::Memory(State::Open(Fine)), Mark::Context(Fine)]);
}

#[test]
fn an_orange_or_red_disc_says_which_process_made_it_so() {
    let limits = memrow::limits();
    let (near, over) = (row(limits.warn_mb, Some(1_000)), row(limits.limit_mb, Some(1_000)));
    assert_eq!(said(&near)[1], format!("Largest process {}, near your limit of {}", memrow::long(limits.warn_mb * 1024), memrow::long(limits.limit_mb * 1024)));
    assert_eq!(said(&over)[1], format!("Largest process {0}, over your limit of {0}", memrow::long(limits.limit_mb * 1024)));
    assert_eq!((lines(&near, NOW)[0].0, lines(&over, NOW)[0].0), (Mark::Memory(State::Open(Orange)), Mark::Memory(State::Open(Red))));
    assert_eq!((lines(&near, NOW)[1].0, lines(&over, NOW)[1].0), (Mark::Warn(Orange), Mark::Warn(Red)));
    assert_eq!((said(&near).len(), said(&over).len()), (3, 3), "and the context is said under it");
}

#[test]
fn a_disc_that_is_orange_because_the_session_is_silent_says_that_and_not_its_memory() {
    let it = Row { activity: "working".into(), last_active_at: NOW - 3_600, ..row(100, Some(1_000)) };
    let said = said(&it);
    assert_eq!(lines(&it, NOW)[0].0, Mark::Memory(State::Open(Orange)));
    assert_eq!(lines(&it, NOW)[1].0, Mark::Warn(Orange));
    assert!(said.len() == 3 && said[1].starts_with("Works, but its last activity "), "{said:?}");
    let red_stalled = Row { activity: "working".into(), last_active_at: NOW - 3_600, ..row(memrow::limits().limit_mb, Some(1_000)) };
    assert_eq!(lines(&red_stalled, NOW)[2].0, Mark::Warn(Red));
}

#[test]
fn what_is_not_known_is_said_so_and_a_session_that_does_not_run_says_nothing() {
    assert_eq!(said(&row(100, None))[1], "Context fill not known yet");
    let unmeasured = Row { rss_kb: 0, memory_kb: 0, max_rss_kb: 0, processes: 0, ..row(0, Some(5_000)) };
    assert_eq!(said(&unmeasured)[0], "Memory not known yet");
    assert_eq!(said(&Row { processes: 1, ..row(100, None) })[0], "Memory 900 MiB, 1 process");
    for state in ["disconnected", "exited", ""] {
        assert!(said(&Row { state: state.into(), ..row(100, Some(1_000)) }).is_empty(), "{state}");
    }
    assert!(said(&Row { fill: None, ..unmeasured }).is_empty(), "nothing at all is known");
}

#[test]
fn every_line_is_said_in_korean_too() {
    let quiet = Row { activity: "working".into(), last_active_at: NOW - 3_600, ..row(memrow::limits().limit_mb, Some(299_000)) };
    let rows = [quiet, row(memrow::limits().warn_mb, Some(900_000)), row(1, None), Row { processes: 1, compacts_at: Some(267_000), ..row(1, Some(230_000)) }, Row { rss_kb: 0, memory_kb: 0, ..row(1, Some(1_000)) }];
    let _frame = lico_gui_primitives::lang::scoped(lico_gui_primitives::lang::Lang::Korean);
    for text in rows.iter().flat_map(said) {
        let own = lico_gui_primitives::lang::say(&text).into_owned();
        assert!(own.chars().any(|c| ('가'..='힣').contains(&c)) && !own.contains("rocess") && !own.contains("limit"), "{text} => {own}");
    }
}
