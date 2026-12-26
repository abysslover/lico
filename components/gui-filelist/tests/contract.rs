//! Public contract of `lico-gui-filelist`: what a files window may ask of its model.

use lico_gui_filelist::{changed, crumbs, fit, following, is_markdown, opening, scrolled, sort_of, thumb, Column, Facts, Opening, Order, Press, Sort, Trail, DOUBLE};
use std::time::Instant;

#[test]
fn a_walk_through_folders_goes_there_and_back() {
    let path = crumbs("/srv/work", None);
    assert_eq!(path.last().map(|c| (c.label.as_str(), c.path.as_str())), Some(("work", "/srv/work")));
    assert_eq!(fit(&[1.0, 1.0], 0.0, 2.0), 0);
    let mut trail = Trail::default();
    trail.went("/srv", "/srv/work");
    assert!(trail.can_back() && !trail.can_forward());
    assert_eq!(trail.back("/srv/work").as_deref(), Some("/srv"));
    assert_eq!(trail.forward("/srv").as_deref(), Some("/srv/work"));
}

#[test]
fn an_entry_says_its_picture_and_what_opening_it_does() {
    assert_eq!(sort_of("dir", "x"), Sort::Folder);
    assert_eq!(opening("dir", "x", false, false), Opening::Enter);
    assert!(is_markdown("a.md") && opening("file", "a.md", false, false) == Opening::Here);
    assert_eq!(opening("file", "a.png", true, false), Opening::System);
}

#[test]
fn the_list_is_ordered_scrolled_and_pressed() {
    let mut order = Order::default();
    order.press(Column::Size);
    let of = |name, size| Facts { name, folder: false, size, changed: None };
    assert!(order.compare(&of("a", 1), &of("b", 2)).is_gt());
    assert_eq!((Column::ALL.len(), scrolled(0, 5, 100, 10), following(0, 10, 100, 10)), (3, 5, 1));
    assert!(thumb(0, 100, 10, 200.0, 8.0).is_some());
    let (mut press, now) = (Press::default(), Instant::now());
    assert!(!press.on("a", now) && press.on("a", now + DOUBLE / 2));
    assert_eq!(changed(Some(0), 0, 0), "Today 00:00");
}
