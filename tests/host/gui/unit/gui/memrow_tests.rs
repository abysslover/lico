use super::*;

fn row(kb: u64, rss: u64, processes: u32) -> Row {
    Row { session: "s0123456789".into(), name: "api".into(), memory_kb: kb, rss_kb: rss, processes, ..Default::default() }
}

#[test]
fn a_figure_is_five_characters_at_most_and_a_wobble_of_a_few_mib_does_not_change_it() {
    let shown: Vec<String> = [0, 600, 1024, 63 * 1024, 351 * 1024, 354 * 1024, 999 * 1024, 1228 * 1024, 10 * 1024 * 1024, 123 * 1024 * 1024].iter().map(|k| short(*k)).collect();
    assert_eq!(shown, ["<1M", "<1M", "1M", "63M", "350M", "350M", "1000M", "1.2G", "10G", "123G"]);
    assert!(shown.iter().all(|s| s.chars().count() <= 5));
    assert_eq!((long(350 * 1024), long(1536 * 1024)), ("350 MiB".to_string(), "1.5 GiB".to_string()));
}

#[test]
fn the_colour_turns_orange_at_400_mb_and_red_at_500_mb_by_the_largest_process_and_a_session_without_a_figure_has_none() {
    let normal = Color::rgb(1, 2, 3);
    let at = |kb| {
        let r = Row { max_rss_kb: kb, ..row(5000, 9000, 2) };
        cell(&r).unwrap().ink
    };
    let orange = at(400 * 1024);
    let red = at(500 * 1024);
    assert_ne!(at(400 * 1024 - 1), orange);
    assert!(orange != red && at(500 * 1024 - 1) == orange && at(u64::MAX) == red);
    assert_ne!(at(0), orange, "a small process keeps the row's own colour");
    assert_eq!(ink(lico_memguard::Level::Ok, normal), normal);
    let many_small = Row { max_rss_kb: 100 * 1024, rss_kb: 900 * 1024, memory_kb: 800 * 1024, ..row(0, 0, 9) };
    assert_eq!(level(&many_small), lico_memguard::Level::Ok, "the sum of many small processes is not the colour: the largest one is");
    assert!(cell(&row(0, 0, 0)).is_none() && cell(&row(5000, 9000, 2)).is_some());
    assert_ne!(sig("x", &cell(&row(5000, 9000, 2))), sig("x", &None), "a new figure redraws the list");
}

#[test]
fn the_total_line_takes_the_level_of_the_worst_session() {
    use lico_memguard::Level::{Ok as Fine, Orange, Red};
    let at = |kb: &[u64]| worst(&kb.iter().map(|k| Row { max_rss_kb: *k * 1024, ..row(10, 10, 1) }).collect::<Vec<_>>());
    assert_eq!((at(&[10, 399]), at(&[10, 450]), at(&[450, 10, 500]), at(&[])), (Fine, Orange, Red, Fine));
    let plain = Color::rgb(1, 2, 3);
    assert!(ink(Orange, plain) != plain && ink(Red, plain) != ink(Orange, plain));
}

#[test]
fn a_working_session_with_no_activity_for_ten_minutes_is_stalled_and_the_hint_says_when_it_last_did_something() {
    let now = 1_000_000;
    let working = |ago: u64| Row { activity: "working".into(), last_active_at: now - ago, ..row(350 * 1024, 700 * 1024, 2) };
    assert!(!stalled(&working(599), now) && stalled(&working(600), now) && stalled(&working(3 * 3600 + 1800), now));
    let idle = Row { activity: "idle".into(), last_active_at: now - 7200, ..row(1, 1, 1) };
    assert!(!stalled(&idle, now), "an idle session waits for the person");
    assert!(!stalled(&Row { activity: "working".into(), last_active_at: 0, ..row(1, 1, 1) }, now), "no time known: not stalled");
    assert_eq!(quiet_secs(&working(125), now), 125);
    let hint = sentence(&Row { last_active_at: now_secs().saturating_sub(5 * 60), ..working(0) }, 300).unwrap();
    assert!(hint.contains("; last activity 5 min ago"), "{hint}");
    assert!(!sentence(&Row { activity: "idle".into(), last_active_at: 5, ..row(350 * 1024, 700 * 1024, 2) }, 300).unwrap().contains("last activity"), "only a working session says it");
}

#[test]
fn the_hint_sentence_names_both_figures_and_the_processes_and_the_total_line_sums_the_sessions() {
    let a = row(350 * 1024, 707 * 1024, 4);
    assert_eq!(sentence(&a, 200).unwrap(), "api: 350 MiB own (RSS 707 MiB), 4 processes; detached programs not counted; memory shared between processes counts in each");
    assert_eq!(sentence(&a, 20).unwrap().chars().count(), 20);
    assert!(sentence(&row(0, 0, 0), 200).is_none());
    assert!(sentence(&row(1, 1, 1), 200).unwrap().contains("1 process;"));
    let long_named = Row { name: "a-very-long-session-name-that-needs-the-whole-row-width-1".into(), ..row(59 * 1024, 82 * 1024, 3) };
    let said = sentence(&long_named, 200).unwrap();
    assert!(said.starts_with("a-very-long-session-nam…: 59 MiB") && said.ends_with("counts in each"), "{said}");
    assert!(total(&[row(123 * 1024 * 1024, 0, 1)], &Look { host: Figure { private_kb: 99 * 1024, ..Default::default() }, window: Figure { private_kb: 99 * 1024, ..Default::default() }, ..Default::default() }).chars().count() <= 39);
    let look = Look { host: Figure { private_kb: 41 * 1024, ..Default::default() }, window: Figure { private_kb: 28 * 1024, ..Default::default() }, ..Default::default() };
    assert_eq!(total(&[a, row(850 * 1024, 900 * 1024, 2)], &look), "mem sessions 1.6G  host 41M  window 28M", "the RSS of the sessions, as the rows show");
    assert_eq!(total(&[], &Look::default()), "mem sessions <1M  window <1M");
}

#[test]
fn the_row_figure_is_the_rss_of_the_whole_tree_and_the_machine_line_and_the_new_session_warning_come_from_the_status_reply() {
    assert_eq!(cell(&row(350 * 1024, 707 * 1024, 4)).unwrap().text, "710M", "the RSS, which is what the colour follows");
    assert_eq!(cell(&row(350 * 1024, 0, 1)).unwrap().text, "350M", "no RSS from the host: its own figure");
    let gib = 1024 * 1024;
    let at = |avail_gib: f64| {
        let mut look = Look::default();
        look.read(&serde_json::json!({"machine_memory": {"available_kb": (avail_gib * gib as f64) as u64, "total_kb": 16 * gib}}));
        look
    };
    let quiet = Look::default();
    assert_eq!((quiet.machine_level(), new_session_warning(&quiet)), (lico_memguard::Level::Ok, None), "a host that says nothing: no line, no warning");
    assert_eq!((at(8.0).machine_level(), new_session_warning(&at(8.0))), (lico_memguard::Level::Ok, None));
    let orange = at(2.5); // 15 percent
    assert_eq!(orange.machine_level(), lico_memguard::Level::Orange);
    assert!(new_session_warning(&orange).unwrap().contains("15%"), "{:?}", new_session_warning(&orange));
    let red = at(1.0); // 6 percent
    assert_eq!(red.machine_level(), lico_memguard::Level::Red);
    assert!(new_session_warning(&red).unwrap().contains("6%"));
    let mut look = Look { host: Figure { private_kb: 41 * 1024, ..Default::default() }, window: Figure { private_kb: 28 * 1024, ..Default::default() }, ..at(1.0) };
    let line = total(&[row(1200 * 1024, 1200 * 1024, 2)], &look);
    assert_eq!(line, "free 6% sessions 1.2G host 41M win 28M");
    assert!(line.chars().count() <= 39);
    let wide = Look { host: Figure { private_kb: 100 * 1024, ..Default::default() }, window: Figure { private_kb: 100 * 1024, ..Default::default() }, ..at(2.5) };
    let line = total(&[row(10137 * 1024, 10137 * 1024, 2)], &wide);
    assert_eq!(line, "free 15% sessions 9.9G win 100M", "{line}: with the host it would be 41 columns");
    assert!(line.chars().count() <= 39);
    look.read(&serde_json::json!({"machine_memory": {"available_kb": 1, "total_kb": 0}}));
    assert_eq!(look.machine_level(), lico_memguard::Level::Ok, "no total: not known");
}

#[test]
fn the_hint_sentence_keeps_its_figures_and_clauses_in_the_default_window_for_every_name_up_to_the_limit() {
    const CLAUSE: &str = "memory shared between processes counts in each";
    let default_window = (1200.0_f32 / 8.5) as usize; // hint_text: the width over the width of one column, at scale 1.0
    assert_eq!(default_window, 141);
    for name in ["a", "api", "twelve-chars", "a-name-of-24-chars-long", "a-name-of-exactly-24-char", &"n".repeat(60)] {
        for (kb, rss, processes) in [(350 * 1024, 707 * 1024, 4), (1023 * 1024, 1023 * 1024, 12), (126_000_000, 127_000_000, 12)] {
            let said = sentence(&Row { name: name.into(), ..row(kb, rss, processes) }, default_window).unwrap();
            assert!(said.chars().count() <= default_window && said.ends_with(CLAUSE), "{said}");
            assert!(said.starts_with(&name.chars().take(FLOOR_COLS - 1).collect::<String>()), "{said}");
            assert!(said.contains(&long(kb)) && said.contains(&format!("(RSS {})", long(rss))), "{said}");
        }
    }
    let cut = sentence(&Row { name: "n".repeat(60), ..row(350 * 1024, 707 * 1024, 4) }, default_window).unwrap();
    assert!(cut.starts_with(&format!("{}…: 350 MiB", "n".repeat(21))), "{cut}");
}

#[test]
fn a_status_reply_gives_the_host_figure_and_the_window_reads_its_own_every_third_time() {
    let mut look = Look::default();
    look.read(&serde_json::json!({"host_memory": {"private_kb": 41000, "rss_kb": 90000, "processes": 1}}));
    assert_eq!((look.host.private_kb, look.host.rss_kb), (41000, 90000));
    assert!(look.window.private_kb > 0, "this test process holds memory");
    look.window = Figure::default();
    look.read(&serde_json::json!({}));
    look.read(&serde_json::json!({}));
    assert_eq!((look.host.private_kb, look.window.private_kb), (0, 0), "a host that says nothing shows nothing, and the window is not read at every status");
    look.read(&serde_json::json!({}));
    assert!(look.window.private_kb > 0);
}
#[test]
fn a_total_line_wider_than_the_list_loses_its_host_figure_then_its_first_word_and_never_the_figure_of_the_window() {
    let wide = |t: &str| t.chars().count() as f32 * 8.4; // the character's width in the window
    let line = "mem sessions 430M  host 4M  window 150M";
    assert_eq!(fit(line, 8.4 * 39.0, wide), line, "a list that is wide enough keeps all of it");
    assert_eq!(fit(line, 8.4 * 36.0, wide), "mem sessions 430M  window 150M", "the host figure goes first");
    assert_eq!(fit(line, 8.4 * 28.0, wide), "sessions 430M  window 150M", "then the word mem");
    assert_eq!(fit(line, 8.4 * 5.0, wide), "sessions 430M  window 150M", "when none fits the shortest form is drawn, the window's figure whole in it");
    let machine = "free 15% sessions 430M host 4M win 150M";
    assert_eq!(fit(machine, 8.4 * 33.0, wide), "free 15% sessions 430M win 150M");
    assert_eq!(fit(machine, 8.4 * 24.0, wide), "sessions 430M win 150M");
    assert_eq!(shorter("mem sessions <1M  window 6M"), Some("sessions <1M  window 6M".into()), "no host figure: the first word goes");
    assert_eq!(shorter("sessions 1.2G  window 6M"), None);
    for text in [line, machine, "mem sessions 12M  host <1M  window 6M"] {
        let mut cur = text.to_string();
        while let Some(next) = shorter(&cur) {
            assert!(next.chars().count() < cur.chars().count() && next.contains("window ") | next.contains("win "), "each step is shorter and keeps the window's figure: {next}");
            cur = next;
        }
        assert!(cur.starts_with("sessions "), "{cur}");
    }
}
