//! The files window without a real window: what is drawn can be pressed, and what a press, the menu and a failing program do.

use super::super::files_ui::{Explorer, FileItem};
use super::super::Step;
use super::*;
use crate::gui::scroll_oracle::app;

const W: usize = 1200;
const H: usize = 800;

fn item(name: &str, kind: &str, size: u64, modified: i64) -> FileItem {
    FileItem { name: name.into(), kind: kind.into(), size, is_html: false, external: false, modified: Some(modified) }
}

fn window(host: Option<&str>, entries: Vec<FileItem>) -> App {
    let mut app = app(1.0, false);
    let mut ex = Explorer::new(host.map(str::to_string), Vec::new(), "/srv/work".into());
    ex.parent = Some("/srv".into());
    ex.entries = entries;
    app.panel_open(Step::Files);
    app.ui.panel.as_mut().unwrap().files = Some(ex);
    draw(&mut app);
    app
}

fn draw(app: &mut App) {
    let mut buf = vec![0u32; W * H];
    assert!(app.compose(&mut buf, W, H, 0).is_some());
}

fn middle(app: &App, spot: FileSpot) -> (f32, f32) {
    let r = app.ui.toolbar_geom.files.iter().find(|(s, _)| *s == spot).unwrap_or_else(|| panic!("{spot:?} is not drawn")).1;
    ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5)
}

fn names(app: &App) -> Vec<String> {
    app.files_ref().unwrap().entries.iter().map(|e| e.name.clone()).collect()
}

fn three() -> Vec<FileItem> {
    vec![item("sub", "dir", 0, 5), item("a.txt", "file", 10, 30), item("b.txt", "file", 700, 20)]
}

#[test]
fn what_is_drawn_is_what_a_press_there_means() {
    let app = window(None, three());
    for spot in [FileSpot::Up, FileSpot::Crumb(0), FileSpot::OpenExternal, FileSpot::Heading(0), FileSpot::Heading(1), FileSpot::Heading(2), FileSpot::Entry(0), FileSpot::Entry(1), FileSpot::Entry(2)] {
        let (x, y) = middle(&app, spot);
        assert_eq!(app.ui.controls.hit_at(x, y), Some(Action::Files(spot)));
    }
    assert!(!app.ui.toolbar_geom.files.iter().any(|(s, _)| matches!(s, FileSpot::Back | FileSpot::Forward)), "there is no folder to go back to yet");
    let far = window(Some("box"), three());
    assert!(!far.ui.toolbar_geom.files.iter().any(|(s, _)| *s == FileSpot::OpenExternal), "SSH remote files hide Open folder button");
}

#[test]
fn a_heading_orders_the_list_and_the_selected_entry_stays_selected() {
    let mut app = window(None, three());
    app.files_spot(FileSpot::Entry(1));
    app.files_spot(FileSpot::Heading(1));
    assert_eq!(names(&app), ["sub", "b.txt", "a.txt"], "the largest first, folders before files");
    assert_eq!(app.files_ref().unwrap().selected_entry().unwrap().name, "a.txt");
    app.files_spot(FileSpot::Heading(1));
    assert_eq!(names(&app), ["sub", "a.txt", "b.txt"]);
}

#[test]
fn the_menu_opens_over_an_entry_and_over_the_empty_ground() {
    let labels = |app: &App| app.ui.sidebar.dirmenu.as_ref().unwrap().items.iter().map(|i| (i.label, i.reason.is_none())).collect::<Vec<_>>();
    let mut app = window(None, three());
    let (x, y) = middle(&app, FileSpot::Entry(2));
    assert!(app.files_menu_at(x, y));
    assert_eq!(app.files_ref().unwrap().cursor, 2, "the entry under the pointer is the selected one");
    assert_eq!(labels(&app)[..7].iter().map(|l| l.0).collect::<Vec<_>>(), ["Open", "Show as text", "Open terminal here", "Open in file manager", "Copy path", "Rename", "Delete"]);

    let mut empty = window(None, Vec::new());
    assert!(empty.files_menu_at(W as f32 * 0.6, H as f32 * 0.5), "far under the last line of an empty folder as well");
    assert_eq!(labels(&empty), [("New folder", true), ("Open terminal here", true), ("Open in file manager", true), ("Copy path", true)]);

    let mut far = window(Some("box"), three());
    let (x, y) = middle(&far, FileSpot::Entry(1));
    assert!(far.files_menu_at(x, y));
    let usable: Vec<_> = labels(&far).into_iter().filter(|l| l.1).map(|l| l.0).collect();
    assert_eq!(usable, ["Open", "Show as text", "Open terminal here", "Copy path"], "nothing is changed on another computer");
    let reveal_item = far.ui.sidebar.dirmenu.as_ref().unwrap().items.iter().find(|i| i.kind == Kind::Reveal).unwrap();
    assert_eq!(reveal_item.reason, Some("it is on another computer"));
}

#[test]
fn a_file_that_cannot_be_opened_is_said_and_only_while_the_person_waits_for_it() {
    let mut far = window(Some("box"), vec![FileItem { external: true, ..item("report.pdf", "file", 9, 1) }]);
    far.files_activate();
    assert!(far.ui.panel.as_ref().unwrap().notice.contains("report.pdf cannot be opened"));

    let mut app = window(None, three());
    app.on_unopened("/srv/work/b.bin");
    assert!(app.ui.panel.as_ref().unwrap().notice.is_empty(), "the person did not open this one here");
    app.files_mut().unwrap().last_opened = Some("/srv/work/b.bin".into());
    app.on_unopened("/srv/work/b.bin");
    assert_eq!(app.ui.panel.as_ref().unwrap().notice, "This computer has no program that opens b.bin.");
}

#[test]
fn a_window_too_narrow_for_the_columns_shows_its_lines_and_draws_nothing_over_them() {
    let mut app = window(None, three());
    let mut buf = vec![0u32; 420 * H];
    let _ = app.compose(&mut buf, 420, H, 0);
    assert!(app.ui.toolbar_geom.files.is_empty());
}

#[test]
fn right_clicking_a_file_offers_open_terminal_in_its_parent_folder() {
    use lico_os::unix::net::UnixListener;
    use std::io::{BufRead, BufReader, Write};

    let tmp = std::env::temp_dir().join(format!("lico_fp_term_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&tmp).unwrap();
    let sock = tmp.join("s.sock");
    let listener = UnixListener::bind(&sock).unwrap();
    let heard = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(conn.try_clone().unwrap()).read_line(&mut line).unwrap();
        let _ = conn.write_all(b"{\"ok\": 0, \"error\": \"refused\"}\n");
        serde_json::from_str::<Value>(&line).unwrap()
    });

    let mut app = window(None, three());
    app.socket = sock.to_string_lossy().into_owned();
    app.ui.sidebar.cwd = "/unrelated/other".into();
    app.ui.sidebar.workspace = Some("/unrelated/other".into());
    let (x, y) = middle(&app, FileSpot::Entry(1)); // a.txt (file) in /srv/work
    assert!(app.files_menu_at(x, y));
    let menu = app.ui.sidebar.dirmenu.as_ref().unwrap();
    assert_eq!(menu.target.folder, "/srv/work", "file row targets its parent folder");
    let item = menu.items.iter().find(|i| i.kind == Kind::OpenTerminal).expect("file menu offers Open terminal here");
    assert!(item.reason.is_none());
    let target = menu.target.clone();
    app.files_menu_run(Kind::OpenTerminal, &target);

    let req = heard.join().unwrap();
    assert_eq!(req["op"], json!("terminal.open"));
    assert_eq!(req["cwd"], json!("/srv/work"));
    assert!(req.get("workspace").is_none(), "terminal.open with explicit cwd lets hostd derive workspace: {req}");
    let _ = std::fs::remove_dir_all(tmp);
}
