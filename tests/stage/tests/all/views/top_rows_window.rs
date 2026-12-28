//! The top rows of the window (M24-P11g): the menu bar at the right and the tabs of the left column are one row high, and the row of icons is as high as the two rows under
//! the tabs (nav + host in Directories, host + filter in Chats), so that the two horizontal lines across the top of the window are level.

use lico_stage::{centre, claude_args, Desk, Window};
use serde_json::Value;

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("expected rect, got {value}")))
}

#[track_caller]
fn check_level(window: &Window, tab: &str) {
    let u = window.ui();
    let sb = &u["sidebar"];
    assert_eq!(sb["tab"], tab, "{sb}");
    let menu_bottom = rect(&u["menu"]["titles"][0]["rect"])[3];
    let icon = rect(&u["toolbar"]["buttons"][0]["rect"]);
    let (first, second) = if tab == "directories" {
        (rect(&sb["back_rect"]), rect(&sb["host_rect"]))
    } else {
        (rect(&sb["host_rect"]), rect(&sb["filter_rect"]))
    };
    let dir_tab = rect(&sb["dir_tab_rect"]);
    assert!((dir_tab[3] + 1.0 - menu_bottom).abs() < 0.5, "menu and tabs end on one line: {dir_tab:?} vs {menu_bottom}");

    let gap = first[1] - menu_bottom;
    let row = first[3] - first[1];
    assert!(gap > 0.0 && row > 0.0, "gap {gap}, row {row}");
    assert!(((second[3] - second[1]) - row).abs() < 0.5 && ((second[1] - first[3]) - gap).abs() < 0.5, "two equal rows with equal gap: {first:?} {second:?} gap={gap} row={row}");
    assert!(((icon[3] - icon[1]) - (2.0 * row)).abs() < 0.5, "icon height is two rows: {icon:?} row={row}");

    let pad = icon[1] - menu_bottom;
    let left_bottom = second[3] + gap;
    let right_bottom = icon[3] + pad;
    assert!((left_bottom - right_bottom).abs() < 0.5, "second block ends on one line: {left_bottom} vs {right_bottom}");

    let shot = window.shot();
    let (wx, wy, ..) = window.display.place(window.id());
    let (wx, wy) = (wx.max(0) as usize, wy.max(0) as usize);
    let x_left = wx + 5;
    let x_right = wx + u["layout"]["list_w"].as_u64().unwrap() as usize + 300;
    for y in [menu_bottom as usize - 1, right_bottom as usize - 1] {
        let py = wy + y;
        assert_eq!(shot.gray(x_left, py), shot.gray(x_right, py), "line at row {y} differs left vs right");
        assert_ne!(shot.gray(x_left, py), shot.gray(x_left, py - 4), "line at row {y} matches ground above");
    }
}

#[test]
fn the_lines_across_the_top_of_the_window_are_level_in_both_tabs() {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));
    let window = desk.open();
    window.send("load");
    window.until(|u| {
        u["sidebar"]["dir_tab_rect"].is_array()
            && u["menu"]["titles"].as_array().is_some_and(|t| !t.is_empty())
            && u["toolbar"]["buttons"].as_array().is_some_and(|b| !b.is_empty())
    });
    check_level(&window, "directories");

    window.click(centre(&window.ui()["sidebar"]["chats_tab_rect"]));
    window.until(|u| u["sidebar"]["tab"] == "chats" && u["sidebar"]["filter_rect"].is_array());
    check_level(&window, "chats");

    window.click(centre(&window.ui()["sidebar"]["dir_tab_rect"]));
    window.until(|u| u["sidebar"]["tab"] == "directories" && u["sidebar"]["back_rect"].is_array());
    check_level(&window, "directories");
}
