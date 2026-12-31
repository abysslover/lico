//! A file shown in the files window without a real window: a page is laid out, its links are pressed, and the place in it is kept.

use super::super::Step;
use super::*;
use crate::gui::controls::Action;
use crate::gui::scroll_oracle::app;

const W: usize = 1200;
const H: usize = 800;

fn sent(path: &str, text: &str) -> Value {
    json!({"ok": 1, "path": path, "name": path.rsplit('/').next(), "size": text.len(), "binary": false, "truncated": false, "text": text})
}

fn window(host: Option<&str>, path: &str, text: &str) -> App {
    let mut app = app(1.0, false);
    app.panel_open(Step::Files);
    app.ui.panel.as_mut().unwrap().files = Some(Explorer::new(host.map(str::to_string), Vec::new(), "/srv/work".into()));
    draw(&mut app); // (the window has a size from here on)
    show(&mut app, path, text);
    draw(&mut app);
    app
}

fn show(app: &mut App, path: &str, text: &str) {
    let (cols, page) = (app.files_row_cols(), calc_page_size(app.ui.panel_rows));
    app.files_mut().unwrap().take_preview(&sent(path, text), path, cols, page);
}

fn draw(app: &mut App) -> Vec<u32> {
    let mut buf = vec![0u32; W * H];
    assert!(app.compose(&mut buf, W, H, 0).is_some());
    buf
}

fn pv(app: &App) -> &FilePreview {
    app.files_ref().unwrap().preview.as_ref().unwrap()
}

fn spots(app: &App) -> Vec<FileSpot> {
    app.ui.toolbar_geom.files.iter().map(|(s, _)| *s).collect()
}

fn notice(app: &App) -> &str {
    &app.ui.panel.as_ref().unwrap().notice
}

fn long(n: usize) -> String {
    (0..n).map(|i| format!("## Part {i}\n\nThe words of part {i}.\n\n")).collect()
}

#[test]
fn a_page_has_its_shape_and_any_other_text_is_as_it_is_written() {
    let text = "# Plan\n\nRead **this** and [the next](next.md).\n";
    let a = window(None, "/srv/work/plan.md", text);
    assert_eq!(pv(&a).lines, ["Plan", "", "Read this and the next."]);
    assert_eq!(spots(&a), [FileSpot::Back, FileSpot::Shape, FileSpot::Edit, FileSpot::Link(0)]);
    for (spot, r) in &a.ui.toolbar_geom.files {
        assert_eq!(a.ui.controls.hit_at((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5), Some(Action::Files(*spot)), "what is drawn is what a press there means");
    }
    let b = window(None, "/srv/work/plan.txt", text);
    assert_eq!(pv(&b).lines, text.lines().collect::<Vec<_>>());
    assert_eq!(spots(&b), [FileSpot::Back, FileSpot::Edit]);
}

#[test]
fn as_it_is_written_and_back_the_place_in_the_file_stays() {
    let mut a = window(None, "/srv/work/long.md", &long(80));
    a.files_mut().unwrap().preview.as_mut().unwrap().top = pv(&a).row_at(4 * 30);
    a.files_spot(FileSpot::Shape);
    assert_eq!(pv(&a).lines[pv(&a).top], "## Part 30");
    draw(&mut a);
    assert_eq!(spots(&a), [FileSpot::Back, FileSpot::Shape, FileSpot::Edit], "what is written has no links");
    a.files_spot(FileSpot::Shape);
    assert_eq!(pv(&a).lines[pv(&a).top], "Part 30");
    // the same file read again stays where it is; another width too
    show(&mut a, "/srv/work/long.md", &long(80));
    assert_eq!(pv(&a).lines[pv(&a).top], "Part 30");
    let page = pv(&a).cols;
    a.ui.panel_cols = 40;
    a.files_fit();
    assert!(pv(&a).cols < page && pv(&a).lines[pv(&a).top] == "Part 30");
}

#[test]
fn a_link_to_a_heading_goes_there_and_one_to_nowhere_says_so() {
    let text = format!("[down](#part-50) [again](#same-1) [no](#nowhere) [odd](javascript:alert) [up](#)\n\n{}## Same\n\n## Same\n", long(60));
    let mut a = window(None, "/srv/work/long.md", &text);
    a.files_spot(FileSpot::Link(0));
    assert_eq!(pv(&a).lines[pv(&a).top], "Part 50");
    assert_eq!(pv(&a).heading("same-1"), Some(pv(&a).row_at(pv(&a).text.lines().count() - 1)));
    a.files_spot(FileSpot::Link(2));
    assert_eq!(notice(&a), "This page has no heading nowhere.");
    a.files_spot(FileSpot::Link(3));
    assert!(notice(&a).contains("does not open addresses of the kind javascript"), "{}", notice(&a));
    a.files_spot(FileSpot::Link(4));
    assert_eq!((pv(&a).top, notice(&a)), (0, ""));
}

#[test]
fn a_link_to_a_file_or_an_address_asks_before_it_opens() {
    let dir = std::env::temp_dir().join(format!("lico_page_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("doc")).unwrap();
    std::fs::write(dir.join("next page.md"), "# Next\n").unwrap();
    let mut a = window(None, dir.join("doc/a.md").to_str().unwrap(), "[next](../next%20page.md#next) [gone](gone.md) [web](https://example.org/x)");
    a.files_spot(FileSpot::Link(0));
    let menu = a.ui.chatmenu.take().expect("the menu of a file");
    assert_eq!(menu.file, Some((dir.join("next page.md"), None)));
    assert_eq!(a.files_ref().unwrap().asked.as_ref().map(|x| x.1.as_str()), Some("next"));
    a.files_spot(FileSpot::Link(1));
    assert!(a.ui.chatmenu.is_none() && notice(&a).starts_with("There is no file at "), "{}", notice(&a));
    a.files_spot(FileSpot::Link(2));
    assert_eq!(a.ui.chatmenu.take().and_then(|m| m.web).as_deref(), Some("https://example.org/x"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_file_that_a_link_opened_begins_where_the_link_goes() {
    let mut a = window(None, "/srv/work/a.md", "text");
    a.files_mut().unwrap().land = Some(Land::Line(4 * 20 + 1));
    show(&mut a, "/srv/work/b.md", &long(80));
    assert_eq!(pv(&a).lines[pv(&a).top], "Part 20");
    a.files_mut().unwrap().land = Some(Land::Heading("part-7".into()));
    show(&mut a, "/srv/work/c.md", &long(80));
    assert_eq!(pv(&a).lines[pv(&a).top], "Part 7");
    a.files_mut().unwrap().land = Some(Land::Row(9, true));
    show(&mut a, "/srv/work/b.md", &long(80));
    assert_eq!((pv(&a).top, pv(&a).written, a.files_ref().unwrap().land.is_none()), (9, true, true));
}

#[test]
fn where_a_link_goes_is_read_from_its_address() {
    let file = |path: &str, line, heading: Option<&str>| Goal::File { path: path.into(), line, heading: heading.map(str::to_string) };
    assert_eq!(goal("#a-b"), Goal::Heading("a-b".into()));
    assert_eq!(goal("HTTPS://x.y"), Goal::Web("HTTPS://x.y".into()));
    assert_eq!(goal("//x.y/z"), Goal::Web("https://x.y/z".into()));
    assert_eq!(goal("mailto:a@b.c"), Goal::Mail("mailto:a@b.c".into()));
    assert_eq!(goal("data:text/html,x"), Goal::Unknown("data".into()));
    assert_eq!(goal("src/main.rs:12"), file("src/main.rs", Some(12), None));
    assert_eq!(goal("Makefile:7"), file("Makefile", Some(7), None));
    assert_eq!(goal("a.rs#L3-L9"), file("a.rs", Some(3), None));
    assert_eq!(goal("../b.md#the-end"), file("../b.md", None, Some("the-end")));
    assert_eq!(goal("file:///srv/x.md"), file("/srv/x.md", None, None));
    assert_eq!(tidy(Path::new("/a/b/../c/./d.md")), Path::new("/a/c/d.md"));
    assert_eq!(slug(" The `Plan`, part 2: 계획_1 "), "the-plan-part-2-계획_1");
}

#[test]
fn a_page_of_another_computer_opens_none_of_its_own_addresses_here() {
    let mut a = window(Some("far"), "/srv/a.md", "[here](http://localhost:8888/) [web](https://example.org/)");
    a.files_spot(FileSpot::Link(0));
    assert!(a.ui.chatmenu.is_none() && notice(&a).contains("of the other computer"));
    a.files_spot(FileSpot::Link(1));
    assert!(a.ui.chatmenu.is_some());
}
