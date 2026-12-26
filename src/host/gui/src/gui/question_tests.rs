//! Tests of the question that comes up by itself (`M31-P07m`).
use super::*;

fn asked(body: &str) -> Dashboard {
    let card = CardView::from_json(&json!({"card": 3, "title": "Which engine?", "state": "open", "asker": "s1", "created_at": 1_000_000, "body": body,
        "options": [{"id": "A", "text": "ARM64 first", "pro": "p".repeat(150), "con": "slow start"}, {"id": "B", "text": "Metal first"}], "recommendation": "A. it is measured", "if_undecided": "nothing starts"}));
    Dashboard { cards: card.into_iter().collect(), expanded: Some(3), solo: true, ..Dashboard::default() }
}

fn lines(d: &Dashboard, rows: usize) -> Vec<Line> {
    d.card_lines(2_000, &|_| "Planner".to_string(), (rows, 100))
}

#[test]
fn a_question_shows_the_background_the_options_in_full_the_recommendation_and_two_buttons() {
    let shown = lines(&asked("The first line.\nThe second line."), 60);
    let text: Vec<&str> = shown.iter().map(|l| l.text.as_str()).collect();
    for word in ["  Which engine?", "  Planner, 16m ago", "  The first line.", "  The second line.", "  If nobody decides: nothing starts", "      [ Send ]", "      [ Later ]"] {
        assert!(text.contains(&word), "{word}: {text:?}");
    }
    assert!(text.iter().any(|t| t.contains("( ) A  ARM64 first") && t.contains("   Recommended")) && !text.iter().any(|t| t.contains("Metal first") && t.contains("   Recommended")), "{text:?}");
    assert_eq!(text.concat().matches('p').count(), 150 + "Note (optional)".matches('p').count(), "what speaks for an option is not cut: {text:?}");
    assert!(text.iter().any(|t| t.trim() == "it is measured") && !text.iter().any(|t| t.contains("Back")), "{text:?}");
    assert_eq!(shown.iter().filter(|l| matches!(l.row, Row::Option(_))).count(), 3);
}

#[test]
fn a_long_background_is_read_in_parts_and_the_buttons_stay_on_the_screen() {
    let body: String = (1..=80).map(|n| format!("row {n}\n")).collect();
    let mut d = asked(&body);
    let mut seen = Vec::new();
    for part in 0..20 {
        d.part = part;
        let shown = lines(&d, 40);
        assert!(shown.len() <= 40 && shown.iter().any(|l| l.row == Row::Send) && shown.iter().any(|l| l.row == Row::PutOff) && shown.iter().any(|l| l.row == Row::ReadOn), "{}", shown.len());
        seen.extend(shown.into_iter().map(|l| l.text).filter(|t| t.starts_with("  row ")));
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 80, "every row of the background is reached");
}

#[test]
fn what_lies_behind_a_question_is_dimmed_once_however_often_the_window_is_drawn() {
    let mut a = super::super::scroll_oracle::app(1.0, false);
    for n in 0..30 {
        a.push_line(n, format!("line {n}"));
    }
    a.panel_open(Step::Dashboard);
    a.ui.panel.as_mut().unwrap().dashboard = Some(asked("why"));
    let (w, h) = (1400, 900);
    let mut buf = vec![0u32; w * h];
    assert!(a.compose(&mut buf, w, h, 0).is_some());
    let first = buf.clone();
    for _ in 0..3 {
        assert!(a.compose(&mut buf, w, h, 1).is_some());
    }
    assert!(first == buf, "the fourth frame is the first");
}

#[test]
fn the_asker_names_its_pick_in_the_ways_people_write_it() {
    let card = |words: &str| CardView { recommendation: words.into(), ..CardView::default() };
    for words in ["B", "b. it is small", "Option B: it is small", "(B) it is small", "B\u{c548}\u{c744} \u{ad8c}\u{d569}\u{b2c8}\u{b2e4}", "\u{c120}\u{d0dd}\u{c9c0} B"] {
        assert!(card(words).recommends("B") && !card(words).recommends("A"), "{words}");
    }
    assert!(!card("Both").recommends("B") && !card("").recommends("B"));
}

#[test]
fn every_line_of_a_choice_chooses_it_and_the_arrows_stop_at_each_choice_once() {
    let lines = lines(&asked("why"), 60);
    let parts = lines.iter().filter(|l| matches!(l.row, Row::Part(_))).count();
    assert!(parts > 0 && lines.iter().filter(|l| matches!(l.row, Row::Part(_))).all(|l| matches!(l.look, Look::More(_))));
    let rows: Vec<(String, Row)> = lines.into_iter().map(|l| (l.text, l.row)).collect();
    assert!(Dashboard::stops(&rows).iter().all(|i| !matches!(rows[*i].1, Row::Part(_))));
}

#[test]
fn the_questions_of_the_project_whose_dashboard_is_open_do_not_come_up_when_it_is_closed_and_those_of_another_do() {
    let mut a = super::super::scroll_oracle::app(1.0, false);
    a.panel_open(Step::Dashboard);
    a.ui.panel.as_mut().unwrap().dashboard = Some(Dashboard { dir: "/work/here".into(), ..Dashboard::default() });
    a.questions_sync(&json!([{"dir": "/work/here", "card": 1}, {"dir": "/work/there", "card": 2}]));
    let still_new: Vec<i64> = a.ui.questions.open.iter().filter(|q| !a.ui.questions.shown.contains(q)).map(|q| q.card).collect();
    assert_eq!(still_new, [2], "the person was looking at the first one");
}

#[test]
fn a_part_of_the_background_does_not_end_in_the_middle_of_the_path_of_a_file() {
    let path = format!("/{}/end.png", "long_folder_name/".repeat(14).trim_end_matches('/'));
    let body: String = (1..=12).map(|n| format!("row {n}\n{path}\n")).collect();
    let mut d = asked(&body);
    let mut whole = 0;
    let pages = (0..60).find(|part| { d.part = *part; lines(&d, 30).iter().any(|l| l.text.contains("Read on (1 of")) && *part > 0 }).expect("it comes round");
    for part in 0..pages {
        d.part = part;
        let shown: String = lines(&d, 30).iter().map(|l| l.text.trim()).collect();
        whole += shown.matches(&path).count();
    }
    assert_eq!(whole, 12, "each path is whole on one part");
}
