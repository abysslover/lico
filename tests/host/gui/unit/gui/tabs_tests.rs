use super::super::super::scroll_oracle::app;
use super::super::Row;

#[test]
fn a_tab_says_its_kind_by_the_picture_at_its_front_and_its_caption_is_the_name_alone() {
    use super::super::super::App;
    use super::Icon;
    let a = app(1.0, false);
    let row = |provider: &str| Row { session: "s".into(), provider: provider.into(), name: "n".into(), cwd: "/w".into(), state: "running".into(), ..Default::default() };
    let picture = |r: &Row| App::tab_picture(r).0;
    assert_eq!(["claude", "agy", "codex", "local"].map(|k| picture(&row(k))), [Icon::Claude, Icon::Agy, Icon::Codex, Icon::Local], "the picture of the program, as on its card in Chats");
    assert_eq!(["claude", "agy", "codex", "local"].map(|k| a.tab_caption(&row(k))), ["n", "n", "n", "n"], "no letter and no slash before the name (M29-P22)");
    let no_folder = Row { cwd: String::new(), ..row("local") };
    assert_eq!(picture(&no_folder), Icon::Local);
    let colours: Vec<u32> = [row("claude"), row("agy"), row("codex"), row("local")].iter().map(|r| App::tab_picture(r).1).collect();
    assert!(colours.iter().enumerate().all(|(i, c)| colours[..i].iter().all(|d| d != c)), "each kind has a colour of its own: {colours:x?}");
}

fn draw_strip(a: &mut super::super::super::App, width: usize) {
    let mut buf = vec![0u32; width * 60];
    a.ui.controls.begin(1.0, 14.0);
    a.draw_tab_bar(&mut buf, width, 60, 200, 0.0, 26.0);
}

fn seed_chat(a: &mut super::super::super::App, id: &str, name: &str) {
    a.ui.rows.push(Row { session: id.into(), provider: "claude".into(), name: name.into(), cwd: "/work/repo".into(), state: "running".into(), ..Default::default() });
    a.ui.numbered.push(id.into());
}

fn seed_dashboard(a: &mut super::super::super::App, dir: &str, card_id: i64, solo: bool) {
    use super::super::super::dashboard_ui::{CardView, Dashboard};
    use super::super::super::panel::Step;
    a.panel_open(Step::Dashboard);
    let card = CardView { id: card_id, title: "Pick one".into(), state: "open".into(), asker: "s1".into(), ..CardView::default() };
    a.ui.panel.as_mut().unwrap().dashboard = Some(Dashboard { dir: dir.into(), cards: vec![card], expanded: Some(card_id), solo, tell: true, ..Dashboard::default() });
}

#[test]
fn dashboard_and_search_tabs_stay_in_strict_order_after_chats_and_never_clip_on_overflow() {
    let mut a = app(1.0, false);
    seed_chat(&mut a, "s1", "First chat");
    seed_chat(&mut a, "s2", "Second chat");
    a.session = "s1".into();
    // Open Search FIRST, then Dashboard SECOND: order must still be [Chats] [Dashboard] [Search].
    a.words_tab_activate();
    seed_dashboard(&mut a, "/work/repo", 1, false);
    draw_strip(&mut a, 1200);
    let last_chat_x1 = a.ui.tabs_geom.items.last().unwrap().rect[2];
    let dash = a.ui.tabs_geom.dashboard_tab.as_ref().expect("dashboard tab drawn");
    let search = a.ui.tabs_geom.search_tab.as_ref().expect("search tab drawn");
    assert!(last_chat_x1 < dash.rect[0] && dash.rect[2] < search.rect[0], "order violated: chat={last_chat_x1}, dash={:?}, search={:?}", dash.rect, search.rect);
    assert!(dash.selected && !search.selected);
    assert!(a.ui.tabs_geom.items.iter().all(|t| !t.selected), "no chat tab stays selected while Dashboard is active");
    let tj = a.tabs_json();
    assert_eq!(tj["dashboard_tab"]["label"], "Dashboard");
    assert_eq!(tj["search_tab"]["label"], "Search");

    // Overflow: 12 long chat tabs in a narrow 900px window must still keep Dashboard and Search inside prev_rect.
    for i in 3..=12 {
        seed_chat(&mut a, &format!("s{i}"), &format!("Very Long Chat Title {i}"));
    }
    draw_strip(&mut a, 900);
    let prev = a.ui.tabs_geom.prev_rect.expect("overflow nav shown");
    let dash = a.ui.tabs_geom.dashboard_tab.as_ref().expect("dashboard tab visible on overflow");
    let search = a.ui.tabs_geom.search_tab.as_ref().expect("search tab visible on overflow");
    assert!(dash.rect[2] < search.rect[0] && search.rect[2] <= prev[0], "clipped: dash={:?}, search={:?}, prev={prev:?}", dash.rect, search.rect);
    assert_eq!(a.ui.numbered.len(), 12, "special tabs never enter numbered/drag list");
}

#[test]
fn switching_keeps_special_tabs_open_preserves_all_three_drafts_and_solo_never_clobbers_dashboard() {
    let mut a = app(1.0, false);
    seed_chat(&mut a, "s1", "Chat");
    a.session = "s1".into();
    a.ed.set("chat msg".into());

    // Open Dashboard with expanded open card and type note draft.
    seed_dashboard(&mut a, "/work/repo", 10, false);
    assert_eq!(a.ed.text(), "");
    a.ed.set("card note".into());

    // Switch to Search: parks Dashboard (saving card note) and opens Search tab.
    a.words_tab_activate();
    assert!(a.dashboard_tab_open() && !a.dashboard_tab_active() && a.words_tab_active());
    assert_eq!(a.ed.text(), "");
    a.ed.set("find me".into());

    // Switch to Chat tab: closes panel, keeps BOTH tabs open, restores chat draft.
    a.panel_close();
    assert!(a.ui.panel.is_none() && a.dashboard_tab_open() && a.words_tab_open());
    assert_eq!(a.ed.text(), "chat msg");

    // Round-trip back to Dashboard and Search: both drafts stay intact.
    a.dashboard_tab_activate();
    assert_eq!(a.ed.text(), "card note");
    a.words_tab_activate();
    assert_eq!(a.ed.text(), "find me");

    // Solo popup while Dashboard is active parks non-solo Dashboard without replacing or closing it.
    a.dashboard_tab_activate();
    seed_dashboard(&mut a, "/work/repo", 99, true);
    assert!(a.dashboard_tab_open() && !a.dashboard_tab_active());
    assert_eq!(a.ui.dashboard_tab.as_ref().map(|d| d.expanded), Some(Some(10)));
    a.panel_close(); // closes solo overlay only
    assert!(a.dashboard_tab_open());
    assert_eq!(a.ui.dashboard_tab.as_ref().map(|d| d.expanded), Some(Some(10)));

    // Closing Search removes only Search; closing Dashboard removes only Dashboard.
    a.words_tab_close();
    assert!(!a.words_tab_open() && a.dashboard_tab_open());
    a.dashboard_tab_close();
    assert!(!a.dashboard_tab_open() && a.ui.panel.is_none());
    assert_eq!(a.ed.text(), "chat msg");
}

#[test]
fn file_tab_draws_after_dashboard_and_search_with_dirty_indicator() {
    use super::super::super::panel::files_ui::Explorer;
    use super::super::super::panel::Step;
    use serde_json::json;

    let mut a = app(1.0, false);
    seed_chat(&mut a, "s1", "Chat");
    a.session = "s1".into();
    a.words_tab_activate();
    seed_dashboard(&mut a, "/work/repo", 1, false);

    a.panel_open(Step::Files);
    let mut ex = Explorer::new(None, Vec::new(), "/work/repo".into());
    let reply = json!({"ok": 1, "path": "/work/repo/notes.md", "cwd": "/work/repo", "name": "notes.md", "size": 5, "binary": false, "truncated": false, "text": "hello"});
    ex.take_preview(&reply, "/work/repo/notes.md", 80, 20);
    a.ui.panel.as_mut().unwrap().files = Some(ex);
    a.files_edit_toggle();
    assert!(a.files_edit_commit("!"));

    draw_strip(&mut a, 1200);
    let dash = a.ui.tabs_geom.dashboard_tab.as_ref().expect("dashboard tab");
    let search = a.ui.tabs_geom.search_tab.as_ref().expect("search tab");
    let file = a.ui.tabs_geom.file_tab.as_ref().expect("file tab");
    assert!(dash.rect[2] < search.rect[0] && search.rect[2] < file.rect[0]);
    assert_eq!(file.label, "notes.md *");
    assert!(file.selected);
    assert!(a.ui.tabs_geom.items.iter().all(|t| !t.selected));
    assert_eq!(a.tabs_json()["file_tab"]["label"], "notes.md *");
    assert_eq!(a.ui.controls.hit_at(file.rect[0] + 10.0, file.rect[1] + 5.0), Some(super::Action::FileTab));
    assert_eq!(a.ui.controls.hit_at(file.close_rect[0] + 4.0, file.close_rect[1] + 4.0), Some(super::Action::CloseFileTab));
}
