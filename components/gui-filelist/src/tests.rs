use super::*;

fn labels(cwd: &str, home: Option<&str>) -> Vec<String> {
    crumbs(cwd, home).into_iter().map(|c| c.label).collect()
}

#[test]
fn a_path_is_cut_into_parts_that_each_name_their_folder() {
    let parts = crumbs("/srv/work/a b", None);
    assert_eq!(parts.iter().map(|c| (c.label.as_str(), c.path.as_str())).collect::<Vec<_>>(), [("/", "/"), ("srv", "/srv"), ("work", "/srv/work"), ("a b", "/srv/work/a b")]);
    assert_eq!(labels("/", None), ["/"]);
    let parts = crumbs("/u/kim/doc", Some("/u/kim/"));
    assert_eq!(parts.iter().map(|c| (c.label.as_str(), c.path.as_str())).collect::<Vec<_>>(), [("Home", "/u/kim"), ("doc", "/u/kim/doc")]);
    assert_eq!(labels("/u/kim", Some("/u/kim")), ["Home"]);
    assert_eq!(labels("/u/kimchi", Some("/u/kim")), ["/", "u", "kimchi"], "a name that only begins the same is not the home folder");
    assert_eq!(labels("/u", Some("/")), ["/", "u"], "a home at the root hides nothing");
}

#[test]
fn the_end_of_a_path_is_shown_when_all_of_it_does_not_fit() {
    let widths = [10.0, 40.0, 40.0, 30.0];
    assert_eq!(fit(&widths, 5.0, 140.0), 0);
    assert_eq!(fit(&widths, 5.0, 139.0), 1);
    assert_eq!(fit(&widths, 5.0, 80.0), 2);
    assert_eq!(fit(&widths, 5.0, 79.0), 3);
    assert_eq!(fit(&widths, 5.0, 1.0), 3, "the folder itself is always named");
    assert_eq!(fit(&[], 5.0, 1.0), 0);
}

#[test]
fn opening_goes_into_folders_shows_markdown_here_and_leaves_the_rest_to_the_system() {
    assert_eq!(opening("dir", "a.md", false, false), Opening::Enter);
    assert_eq!(opening("file", "README.MD", false, false), Opening::Here);
    for name in ["a.txt", "b.rs", "c", "d.pdf"] {
        assert_eq!(opening("file", name, name.ends_with("pdf"), false), Opening::System, "{name}");
    }
    assert_eq!(opening("file", "a.txt", false, true), Opening::Here, "a text of another computer is shown here");
    assert!(matches!(opening("file", "a.pdf", true, true), Opening::Not(_)));
    assert!(matches!(opening("link", "a.md", false, false), Opening::Not(_)));
}

#[test]
fn an_entry_has_the_picture_of_what_it_is() {
    for (kind, name, want) in [
        ("dir", "photo.png", Sort::Folder), ("file", "photo.PNG", Sort::Picture), ("file", "a.mp4", Sort::Film), ("file", "a.flac", Sort::Sound), ("file", "a.tar.gz", Sort::Archive),
        ("file", "a.html", Sort::Web), ("file", "a.sh", Sort::Program), ("file", "notes.md", Sort::Text), ("file", "Makefile", Sort::Other), ("file", ".png", Sort::Other), ("link", "a.md", Sort::Broken),
    ] {
        assert_eq!(sort_of(kind, name), want, "{kind} {name}");
    }
}

#[test]
fn a_change_is_told_by_the_clock_near_and_by_the_date_far() {
    let now = 1_798_250_400; // 2026-12-26 02:00:00 UTC
    assert_eq!(changed(Some(now - 60), now, 0), "Today 01:59");
    assert_eq!(changed(Some(now - 3 * 3600), now, 0), "Yesterday 23:00");
    assert_eq!(changed(Some(now - 3 * 3600), now, 9 * 3600), "Today 08:00", "the day is the day of the person");
    assert_eq!(changed(Some(now - 40 * 86_400), now, 0), "2026-11-16");
    assert_eq!(changed(Some(now + 2 * 86_400), now, 0), "2026-12-28", "a clock that is ahead is no reason to say today");
    assert_eq!(changed(None, now, 0), "");
}

#[test]
fn folders_stay_first_in_every_order_and_a_second_press_turns_it_round() {
    let facts = [("b", true, 0, 5), ("a.txt", false, 9, 1), ("C.txt", false, 3, 7), ("d.txt", false, 3, 7)];
    let sorted = |order: Order| {
        let mut v: Vec<Facts> = facts.iter().map(|&(name, folder, size, changed)| Facts { name, folder, size, changed: Some(changed) }).collect();
        v.sort_by(|a, b| order.compare(a, b));
        v.iter().map(|f| f.name.to_string()).collect::<Vec<_>>()
    };
    let mut order = Order::default();
    assert_eq!(sorted(order), ["b", "a.txt", "C.txt", "d.txt"]);
    order.press(Column::Name);
    assert_eq!(sorted(order), ["b", "d.txt", "C.txt", "a.txt"]);
    order.press(Column::Size);
    assert_eq!(sorted(order), ["b", "a.txt", "C.txt", "d.txt"], "the biggest first");
    order.press(Column::Changed);
    assert_eq!(sorted(order), ["b", "C.txt", "d.txt", "a.txt"], "the newest first");
    order.press(Column::Changed);
    assert_eq!(sorted(order), ["b", "a.txt", "C.txt", "d.txt"]);
}

#[test]
fn back_and_forward_walk_the_folders_visited() {
    let mut t = Trail::default();
    assert!(!t.can_back() && !t.can_forward() && t.back("/a").is_none() && t.forward("/a").is_none());
    t.went("/a", "/a/b");
    t.went("/a/b", "/a/b/c");
    t.went("/a/b/c", "/a/b/c");
    assert_eq!(t.back("/a/b/c").as_deref(), Some("/a/b"));
    assert_eq!(t.back("/a/b").as_deref(), Some("/a"));
    assert!(!t.can_back() && t.can_forward());
    assert_eq!(t.forward("/a").as_deref(), Some("/a/b"));
    t.went("/a/b", "/z");
    assert!(!t.can_forward(), "a new way forgets the old one");
    assert_eq!(t.back("/z").as_deref(), Some("/a/b"));
    for i in 0..300 {
        t.went(&format!("/{i}"), "/x");
    }
    assert_eq!(t.behind.len(), KEPT);
}

#[test]
fn the_list_moves_no_further_than_its_last_page_and_follows_the_selected_line() {
    assert_eq!(scrolled(0, 3, 100, 20), 3);
    assert_eq!(scrolled(0, -3, 100, 20), 0);
    assert_eq!(scrolled(79, 9, 100, 20), 80);
    assert_eq!(scrolled(5, 1, 10, 20), 0, "all of it is on the screen");
    assert_eq!(following(0, 19, 100, 20), 0);
    assert_eq!(following(0, 20, 100, 20), 1);
    assert_eq!(following(50, 10, 100, 20), 10);
    assert_eq!(following(0, 99, 100, 20), 80);
    assert_eq!(following(0, 0, 0, 20), 0);
    assert_eq!(thumb(0, 20, 20, 100.0, 10.0), None);
    assert_eq!(thumb(0, 200, 20, 100.0, 5.0), Some((0.0, 10.0)));
    assert_eq!(thumb(180, 200, 20, 100.0, 5.0), Some((90.0, 100.0)));
    assert_eq!(thumb(9980, 10_000, 20, 100.0, 12.0), Some((88.0, 100.0)), "it can always be seen");
}

#[test]
fn two_presses_on_one_entry_soon_after_each_other_are_a_double_click() {
    let (mut p, t) = (Press::default(), Instant::now());
    let ms = |n: u64| t + Duration::from_millis(n);
    assert!(!p.on("a", ms(0)));
    assert!(p.on("a", ms(200)));
    assert!(!p.on("a", ms(300)), "a third press begins anew");
    assert!(!p.on("b", ms(400)), "another entry");
    assert!(!p.on("b", ms(1000)), "too late");
    p.forget();
    assert!(!p.on("b", ms(1100)));
}
