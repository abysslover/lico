//! M24-P10a/b/c: the right-click menu of the Directories list (Open terminal, New folder, Rename, Delete, Extract, Compress),
//! archive safety vetting, serialization of archive jobs, and late-read Unicode typing (M29-P13).

use lico_stage::proc::signal;
use lico_stage::{centre, wait_until, Desk, Window};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const LINES: [&str; 7] = ["Open terminal", "New folder", "Rename", "Delete", "Extract", "Compress", "Migrate project..."];

fn start(window: &Window, project: &Path) -> Value {
    let want = project.to_str().unwrap();
    window.when(|u| {
        let s = &u["sidebar"];
        let entries = s["entries"].as_array()?;
        let ok = s["cwd"] == want && s["loading"].is_null() && s["load_count"].as_u64() > Some(0) && !entries.is_empty() && entries.iter().all(|e| e["rect"].is_array());
        ok.then(|| s.clone())
    })
}

fn row(side: &Value, name: &str) -> Value {
    side["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).cloned().unwrap_or_else(|| panic!("no row {name:?} in {side}"))
}

fn menu(window: &Window) -> Value {
    window.ui()["sidebar"]["dirmenu"].take()
}

fn open_menu_on(window: &Window, at: (f64, f64)) -> Value {
    window.clicks(at, 3, 1);
    window.when(|u| {
        let m = &u["sidebar"]["dirmenu"];
        let items = m["items"].as_array()?;
        (m["open"] == true && items.iter().all(|i| i["rect"].is_array())).then(|| m.clone())
    })
}

fn empty_space(side: &Value) -> (f64, f64) {
    let [x0, _, x1, y1] = [0, 1, 2, 3].map(|i| side["list_rect"][i].as_f64().unwrap());
    let last = side["entries"].as_array().unwrap().iter().map(|e| e["rect"][3].as_f64().unwrap()).fold(0.0f64, f64::max);
    assert!(last + 12.0 < y1, "need empty room under rows: last={last} y1={y1}");
    ((x0 + x1) / 2.0, (last + y1) / 2.0 - 4.0)
}

fn project_tree(root: &Path) -> PathBuf {
    let project = root.canonicalize().unwrap().join("project");
    std::fs::create_dir_all(project.join("inner")).unwrap();
    std::fs::write(project.join("note.txt"), "a note\n").unwrap();
    project
}

fn items_summary(m: &Value) -> Vec<(&str, bool, Option<&str>)> {
    m["items"].as_array().unwrap().iter().map(|i| (i["label"].as_str().unwrap(), i["enabled"].as_bool().unwrap(), i["reason"].as_str())).collect()
}

fn sorted_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn flash_of(window: &Window, prefix: &str) -> String {
    window.when(|u| u["sidebar"]["dirmenu"]["flash"].as_str().filter(|f| f.starts_with(prefix)).map(str::to_string))
}

fn unzip_names(archive: &Path) -> Vec<String> {
    let out = Command::new("unzip").args(["-Z1", archive.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().lines().map(str::to_string).collect()
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Minimal STORE zip writer supporting arbitrary member names and Unix symlink attributes.
fn write_zip(path: &Path, entries: &[(&str, &[u8], u16, u32)]) {
    let (mut buf, mut cd) = (Vec::new(), Vec::new());
    for &(name, data, made_by, ext_attr) in entries {
        let off = buf.len() as u32;
        let (nb, crc, len) = (name.as_bytes(), crc32(data), data.len() as u32);
        buf.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        buf.extend_from_slice(&crc.to_le_bytes());
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(nb);
        buf.extend_from_slice(data);
        cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        cd.extend_from_slice(&made_by.to_le_bytes());
        cd.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&len.to_le_bytes());
        cd.extend_from_slice(&len.to_le_bytes());
        cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        cd.extend_from_slice(&[0; 8]);
        cd.extend_from_slice(&ext_attr.to_le_bytes());
        cd.extend_from_slice(&off.to_le_bytes());
        cd.extend_from_slice(nb);
    }
    let cd_off = buf.len() as u32;
    let cd_len = cd.len() as u32;
    let count = entries.len() as u16;
    buf.extend_from_slice(&cd);
    buf.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
    buf.extend_from_slice(&count.to_le_bytes());
    buf.extend_from_slice(&count.to_le_bytes());
    buf.extend_from_slice(&cd_len.to_le_bytes());
    buf.extend_from_slice(&cd_off.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    std::fs::write(path, buf).unwrap();
}

/// Minimal POSIX ustar archive holding one symlink entry.
fn write_tar_symlink(path: &Path, name: &str, target: &str) {
    let mut hdr = [0u8; 512];
    hdr[..name.len()].copy_from_slice(name.as_bytes());
    hdr[100..108].copy_from_slice(b"0000777\0");
    hdr[108..116].copy_from_slice(b"0000000\0");
    hdr[116..124].copy_from_slice(b"0000000\0");
    hdr[124..136].copy_from_slice(b"00000000000\0");
    hdr[136..148].copy_from_slice(b"00000000000\0");
    hdr[148..156].copy_from_slice(b"        ");
    hdr[156] = b'2'; // SYMTYPE
    hdr[157..157 + target.len()].copy_from_slice(target.as_bytes());
    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");
    let sum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
    hdr[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let mut out = Vec::with_capacity(1536);
    out.extend_from_slice(&hdr);
    out.resize(1536, 0);
    std::fs::write(path, out).unwrap();
}

#[test]
fn right_click_opens_on_folder_file_empty_space_edge_and_ignores_header() {
    let desk = Desk::new();
    desk.plain_shell();
    let project = project_tree(desk.folder.path());
    desk.host(0, &[]);
    desk.last_in(&project, json!({}));
    let window = desk.open();
    let side = start(&window, &project);
    assert!(side["dirmenu"]["open"] == false && side["list_rect"].is_array());

    // Header tabs, filter box, and middle button open no menu.
    window.clicks(centre(&side["dir_tab_rect"]), 3, 1);
    assert_eq!(menu(&window)["open"], false);
    window.clicks(centre(&side["filter_rect"]), 3, 1);
    assert_eq!(menu(&window)["open"], false);
    window.clicks(centre(&row(&side, "inner")["rect"]), 2, 1);
    assert!(menu(&window)["open"] == false && window.ui()["sidebar"]["cwd"] == project.to_str().unwrap());

    // Right click on a folder row opens the menu with Open terminal first and launches shell in that folder.
    let m = open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    assert_eq!(
        items_summary(&m),
        [
            (LINES[0], true, None),
            (LINES[1], true, None),
            (LINES[2], true, None),
            (LINES[3], true, None),
            (LINES[4], false, Some("not an archive")),
            (LINES[5], true, None),
            (LINES[6], true, None),
        ]
    );
    assert!(m["folder"] == project.join("inner").to_str().unwrap() && m["row"] == json!(["inner", "dir"]) && m["selected"] == 0, "{m}");
    assert!(m["items"][0]["rect"][3].as_f64().unwrap() <= m["items"][1]["rect"][1].as_f64().unwrap() + 1.0);
    let [_, sy0, sx1, _] = [0, 1, 2, 3].map(|i| side["list_rect"][i].as_f64().unwrap());
    let [x0, y0, x1, y1] = [0, 1, 2, 3].map(|i| m["rect"][i].as_f64().unwrap());
    let win_h = window.ui()["layout"]["window_size"][1].as_f64().unwrap();
    assert!(x0 >= 0.0 && x1 <= sx1 + 1.0 && y0 >= sy0 - 40.0 && y1 <= win_h, "rect={:?} list={:?}", m["rect"], side["list_rect"]);
    window.key("Escape");
    window.until(|u| u["sidebar"]["dirmenu"]["open"] == false);

    // File row and empty space target the folder the list shows.
    let m = open_menu_on(&window, centre(&row(&side, "note.txt")["rect"]));
    assert!(m["folder"] == project.to_str().unwrap() && m["row"] == json!(["note.txt", "file"]));
    window.key("Escape");
    window.until(|u| u["sidebar"]["dirmenu"]["open"] == false);
    let m = open_menu_on(&window, empty_space(&side));
    assert!(m["folder"] == project.to_str().unwrap() && m["row"].is_null());
    window.click(centre(&m["items"][0]["rect"]));
    window.until(|u| u["terminal"]["shown"] == true && u["terminal"]["tabs"].as_array().is_some_and(|t| t.iter().any(|tab| tab["cwd"] == project.to_str().unwrap())));

    // Folder row Open terminal opens in the clicked folder.
    let m = open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.click(centre(&m["items"][0]["rect"]));
    let inner_dir = project.join("inner");
    let inner_s = inner_dir.to_str().unwrap();
    let started = window.when(|u| {
        let tabs = u["terminal"]["tabs"].as_array()?;
        (u["terminal"]["shown"] == true && tabs.iter().any(|tab| tab["cwd"] == inner_s)).then(|| u["terminal"].clone())
    });
    assert!(started["tabs"].as_array().unwrap().iter().any(|tab| tab["cwd"] == inner_s) && menu(&window)["open"] == false);

    // Right edge clamps menu inside left column and window, and clicks on moved lines still work.
    let [_, ly0, lx1, ly1] = [0, 1, 2, 3].map(|i| side["list_rect"][i].as_f64().unwrap());
    let m = open_menu_on(&window, (lx1 - 2.0, (ly0 + ly1) / 2.0));
    let [mx0, _, mx1, my1] = [0, 1, 2, 3].map(|i| m["rect"][i].as_f64().unwrap());
    assert!(mx1 - mx0 > 20.0 && mx0 >= 0.0 && mx1 <= lx1 + 1.0 && my1 <= win_h, "{m}");
    assert!(m["items"].as_array().unwrap().iter().all(|i| i["rect"][0].as_f64().unwrap() >= mx0 && i["rect"][2].as_f64().unwrap() <= mx1));
    window.click(centre(&m["items"][1]["rect"]));
    window.until(|u| u["panel"]["text_entry"] == true);
}

#[test]
fn keys_pointer_escape_and_click_away_control_the_menu() {
    let desk = Desk::new();
    desk.plain_shell();
    let project = project_tree(desk.folder.path());
    desk.host(0, &[]);
    desk.last_in(&project, json!({}));
    let window = desk.open();
    let side = start(&window, &project);

    open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.key("Down");
    assert_eq!(menu(&window)["selected"], 1);
    window.keys(&["Down", "Down"]);
    assert_eq!(menu(&window)["selected"], 3);
    window.key("Down");
    assert_eq!(menu(&window)["selected"], 5, "steps over greyed Extract to Compress");
    window.key("Down");
    assert_eq!(menu(&window)["selected"], 6, "steps to Migrate project...");
    window.key("Down");
    assert_eq!(menu(&window)["selected"], 6, "stops at the last line");
    window.keys(&["Up", "Up", "Up", "Up", "Up"]);
    assert_eq!(menu(&window)["selected"], 0);
    window.key("Escape");
    assert!(menu(&window)["open"] == false && window.ui()["panel"].is_null() && window.ui()["terminal"]["tabs"].as_array().unwrap().is_empty());

    open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.click(empty_space(&side));
    assert!(menu(&window)["open"] == false && window.ui()["sidebar"]["cwd"] == project.to_str().unwrap());

    open_menu_on(&window, centre(&row(&side, "note.txt")["rect"]));
    window.click(centre(&row(&side, "inner")["rect"])); // click on row while open only closes menu
    assert!(menu(&window)["open"] == false && window.ui()["sidebar"]["cwd"] == project.to_str().unwrap());

    let m = open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.point(centre(&m["items"][1]["rect"]));
    assert_eq!(menu(&window)["selected"], 1);
    window.point(centre(&m["items"][0]["rect"]));
    assert_eq!(menu(&window)["selected"], 0);
    window.key("Escape");

    open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.key("Return");
    let started = window.when(|u| (u["terminal"]["shown"] == true && u["terminal"]["tabs"].as_array().is_some_and(|t| !t.is_empty())).then(|| u["terminal"].clone()));
    assert_eq!(started["tabs"][0]["cwd"], project.join("inner").to_str().unwrap());
}

#[test]
fn new_folder_creates_in_target_and_greyed_lines_on_open_screen_or_empty_space_do_nothing() {
    let desk = Desk::new();
    desk.plain_shell();
    let project = project_tree(desk.folder.path());
    desk.host(0, &[]);
    desk.last_in(&project, json!({}));
    let window = desk.open();
    let side = start(&window, &project);

    // On empty space, Rename/Delete/Extract/Compress are greyed and do nothing.
    let m = open_menu_on(&window, empty_space(&side));
    let pt = Some("point at a file or folder");
    assert_eq!(items_summary(&m), [(LINES[0], true, None), (LINES[1], true, None), (LINES[2], false, pt), (LINES[3], false, pt), (LINES[4], false, pt), (LINES[5], false, pt), (LINES[6], true, None)]);
    assert_eq!(m["selected"], 0);
    window.click(centre(&m["items"][2]["rect"]));
    assert!(menu(&window)["open"] == false && window.ui()["panel"].is_null() && sorted_names(&project) == ["inner", "note.txt"]);

    // New folder opens question, refuses taken name, and greyed lines on open screen do nothing.
    let m = open_menu_on(&window, empty_space(&side));
    window.click(centre(&m["items"][1]["rect"]));
    let panel = window.when(|u| Some(u["panel"].clone()).filter(|p| p["text_entry"] == true));
    assert!(panel["title"].as_str().unwrap().contains("New folder") && panel["body"].to_string().contains(project.to_str().unwrap()) && menu(&window)["open"] == false);

    window.type_text("abc");
    let m_open = open_menu_on(&window, empty_space(&window.ui()["sidebar"]));
    let shut = Some("close the open screen first");
    assert_eq!(items_summary(&m_open), [(LINES[0], true, None), (LINES[1], false, shut), (LINES[2], false, shut), (LINES[3], false, shut), (LINES[4], false, pt), (LINES[5], false, pt), (LINES[6], false, shut)]);
    assert_eq!(m_open["selected"], 0);
    window.click(centre(&m_open["items"][1]["rect"]));
    assert!(menu(&window)["open"] == false && window.ui()["panel"]["text_entry"] == true && window.ui()["panel"]["input_len"] == 3);

    window.key("ctrl+u");
    window.type_text("inner");
    window.key("Return");
    let refused = window.when(|u| Some(u["panel"].clone()).filter(|p| p["body"].to_string().contains("taken")));
    assert!(refused["input_len"] == 5 && sorted_names(&project) == ["inner", "note.txt"]);

    window.key("ctrl+u");
    window.type_text("made here");
    window.key("Return");
    window.until(|u| u["panel"].is_null());
    assert!(project.join("made here").is_dir());
    let side = window.when(|u| u["sidebar"]["entries"].as_array()?.iter().any(|e| e["name"] == "made here" && e["kind"] == "dir").then(|| u["sidebar"].clone()));
    assert_eq!(side["cwd"], project.to_str().unwrap());

    let m = open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.click(centre(&m["items"][1]["rect"]));
    window.until(|u| u["panel"]["text_entry"] == true);
    window.type_text("deeper");
    window.key("Return");
    window.until(|u| u["panel"].is_null());
    assert!(project.join("inner/deeper").is_dir() && !project.join("deeper").exists());

    let m = open_menu_on(&window, empty_space(&window.ui()["sidebar"]));
    window.click(centre(&m["items"][1]["rect"]));
    window.until(|u| u["panel"]["text_entry"] == true);
    window.type_text("never");
    window.key("Escape");
    window.until(|u| u["panel"].is_null());
    assert!(!project.join("never").exists());
}

#[test]
fn rename_asks_with_old_name_and_never_replaces() {
    let desk = Desk::new();
    desk.plain_shell();
    let project = project_tree(desk.folder.path());
    std::fs::write(project.join("inner/child.txt"), "child\n").unwrap();
    desk.host(0, &[]);
    desk.last_in(&project, json!({}));
    let window = desk.open();
    let side = start(&window, &project);

    let m = open_menu_on(&window, centre(&row(&side, "note.txt")["rect"]));
    assert!(m["items"].as_array().unwrap()[..4].iter().all(|i| i["enabled"] == true));
    window.click(centre(&m["items"][2]["rect"]));
    let panel = window.when(|u| Some(u["panel"].clone()).filter(|p| p["text_entry"] == true));
    assert!(panel["title"].as_str().unwrap().contains("Rename") && panel["body"].to_string().contains("note.txt") && panel["input_len"] == 8 && menu(&window)["open"] == false);

    window.key("ctrl+u");
    window.type_text("inner");
    window.key("Return");
    let refused = window.when(|u| Some(u["panel"].clone()).filter(|p| p["body"].to_string().contains("Not renamed: that name is taken")));
    assert!(refused["input_len"] == 5 && sorted_names(&project) == ["inner", "note.txt"] && project.join("inner/child.txt").is_file());

    window.key("ctrl+u");
    window.type_text("note.txt");
    window.key("Return");
    window.until(|u| u["panel"]["body"].to_string().contains("its name already"));

    window.key("ctrl+u");
    window.type_text("메모");
    window.key("Return");
    window.until(|u| u["panel"].is_null());
    assert!(std::fs::read_to_string(project.join("메모")).unwrap() == "a note\n" && !project.join("note.txt").exists());
    let side = window.when(|u| {
        let entries = u["sidebar"]["entries"].as_array()?;
        (entries.iter().any(|e| e["name"] == "메모") && !entries.iter().any(|e| e["name"] == "note.txt")).then(|| u["sidebar"].clone())
    });

    let m = open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.click(centre(&m["items"][2]["rect"]));
    window.until(|u| u["panel"]["text_entry"] == true);
    window.key("ctrl+u");
    window.type_text("never");
    window.key("Escape");
    window.until(|u| u["panel"].is_null());
    assert!(project.join("inner").is_dir() && !project.join("never").exists());

    let m = open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.click(centre(&m["items"][2]["rect"]));
    window.until(|u| u["panel"]["text_entry"] == true);
    window.key("ctrl+u");
    window.type_text("outer");
    window.key("Return");
    window.until(|u| u["panel"].is_null());
    assert!(std::fs::read_to_string(project.join("outer/child.txt")).unwrap() == "child\n" && !project.join("inner").exists());
}

#[test]
fn delete_confirms_n_and_escape_keep_y_removes_and_links_go_as_links() {
    let desk = Desk::new();
    desk.plain_shell();
    let project = project_tree(desk.folder.path());
    let outside = desk.folder.path().canonicalize().unwrap().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("precious.txt"), "precious\n").unwrap();
    std::fs::write(project.join("inner/deep.txt"), "deep\n").unwrap();
    symlink(&outside, project.join("inner/to-outside")).unwrap();
    symlink(&outside, project.join("pointer")).unwrap();
    desk.host(0, &[]);
    desk.last_in(&project, json!({}));
    let window = desk.open();
    let side = start(&window, &project);

    let m = open_menu_on(&window, centre(&row(&side, "note.txt")["rect"]));
    window.click(centre(&m["items"][3]["rect"]));
    let panel = window.when(|u| Some(u["panel"].clone()).filter(|p| p["text_entry"] == false && p["title"].as_str().is_some_and(|t| t.contains("Delete"))));
    let body = panel["body"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect::<Vec<_>>().join("\n");
    assert!(body.contains("note.txt") && body.contains("a file of 7 bytes") && body.contains("cannot be undone") && body.contains("The file is removed for good."), "{body}");
    assert!(panel["body"].as_array().unwrap().iter().any(|l| l.as_str().unwrap().starts_with('Y')) && panel["body"].as_array().unwrap().iter().any(|l| l.as_str().unwrap().starts_with('N')));
    window.key("n");
    window.until(|u| u["panel"].is_null());
    assert!(project.join("note.txt").is_file());

    let m = open_menu_on(&window, centre(&row(&side, "note.txt")["rect"]));
    window.click(centre(&m["items"][3]["rect"]));
    window.until(|u| u["panel"]["title"].as_str().is_some_and(|t| t.contains("Delete")));
    window.key("Escape");
    window.until(|u| u["panel"].is_null());
    assert!(project.join("note.txt").is_file());

    let m = open_menu_on(&window, centre(&row(&side, "note.txt")["rect"]));
    window.click(centre(&m["items"][3]["rect"]));
    window.until(|u| u["panel"]["title"].as_str().is_some_and(|t| t.contains("Delete")));
    window.key("y");
    window.until(|u| u["panel"].is_null());
    assert!(!project.join("note.txt").exists());
    let side = window.when(|u| (!u["sidebar"]["entries"].as_array()?.iter().any(|e| e["name"] == "note.txt")).then(|| u["sidebar"].clone()));

    let m = open_menu_on(&window, centre(&row(&side, "pointer")["rect"]));
    window.click(centre(&m["items"][3]["rect"]));
    let panel = window.when(|u| Some(u["panel"].clone()).filter(|p| p["title"].as_str().is_some_and(|t| t.contains("Delete"))));
    let body = panel["body"].to_string();
    assert!(body.contains("a link to") && body.contains("Only the link"), "{body}");
    window.key("y");
    window.until(|u| u["panel"].is_null());
    assert!(!project.join("pointer").exists() && outside.join("precious.txt").is_file());
    let side = window.when(|u| (!u["sidebar"]["entries"].as_array()?.iter().any(|e| e["name"] == "pointer")).then(|| u["sidebar"].clone()));

    let m = open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.click(centre(&m["items"][3]["rect"]));
    let panel = window.when(|u| Some(u["panel"].clone()).filter(|p| p["title"].as_str().is_some_and(|t| t.contains("Delete"))));
    let body = panel["body"].to_string();
    assert!(body.contains("a folder with 2 items") && body.contains("The folder and all that is in it are removed for good"), "{body}");
    window.key("y");
    window.until(|u| u["panel"].is_null());
    assert!(!project.join("inner").exists() && std::fs::read_to_string(outside.join("precious.txt")).unwrap() == "precious\n");
}

#[test]
fn the_home_folder_is_protected_with_its_reason() {
    let desk = Desk::new();
    desk.plain_shell();
    let people = desk.folder.path().canonicalize().unwrap().join("people");
    let home = people.join("me");
    std::fs::create_dir_all(home.join("work")).unwrap();
    desk.set("HOME", &home);
    desk.host(0, &[]);
    desk.last_in(&people, json!({}));
    let window = desk.open();
    let side = start(&window, &people);
    let m = open_menu_on(&window, centre(&row(&side, "me")["rect"]));
    assert_eq!(
        items_summary(&m),
        [
            (LINES[0], true, None),
            (LINES[1], true, None),
            (LINES[2], false, Some("protected")),
            (LINES[3], false, Some("protected")),
            (LINES[4], false, Some("not an archive")),
            (LINES[5], true, None),
            (LINES[6], true, None),
        ]
    );
    window.click(centre(&m["items"][3]["rect"]));
    assert!(window.ui()["panel"].is_null() && home.is_dir() && home.join("work").is_dir());
}

#[test]
fn compress_makes_a_zip_beside_the_row_and_never_replaces() {
    let desk = Desk::new();
    desk.plain_shell();
    let project = project_tree(desk.folder.path());
    std::fs::write(project.join("inner/자료.txt"), "한글\n").unwrap();
    std::fs::create_dir(project.join("inner/sub")).unwrap();
    std::fs::write(project.join("inner/sub/deep.txt"), "deep\n").unwrap();
    desk.host(0, &[]);
    desk.last_in(&project, json!({}));
    let window = desk.open();
    let side = start(&window, &project);

    let m = open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    assert!(m["items"][5]["label"] == "Compress" && m["items"][5]["enabled"] == true);
    window.click(centre(&m["items"][5]["rect"]));
    assert_eq!(flash_of(&window, "Compressed:"), "Compressed: inner.zip");
    let names: HashSet<String> = unzip_names(&project.join("inner.zip")).into_iter().collect();
    for want in ["inner/", "inner/sub/", "inner/sub/deep.txt", "inner/자료.txt"] {
        assert!(names.contains(want), "missing {want} in {names:?}");
    }
    assert!(!sorted_names(&project).iter().any(|n| n.starts_with('.')), "no half-made dotfile left");
    let side = window.when(|u| u["sidebar"]["entries"].as_array()?.iter().any(|e| e["name"] == "inner.zip" && e["kind"] == "file").then(|| u["sidebar"].clone()));
    assert_eq!(menu(&window)["archive_busy"], false);

    let first = std::fs::read(project.join("inner.zip")).unwrap();
    let m = open_menu_on(&window, centre(&row(&side, "inner")["rect"]));
    window.click(centre(&m["items"][5]["rect"]));
    assert_eq!(flash_of(&window, "Compressed:"), "Compressed: inner 2.zip");
    assert!(std::fs::read(project.join("inner.zip")).unwrap() == first && project.join("inner 2.zip").is_file());

    let side = window.when(|u| u["sidebar"]["entries"].as_array()?.iter().any(|e| e["name"] == "note.txt").then(|| u["sidebar"].clone()));
    let m = open_menu_on(&window, centre(&row(&side, "note.txt")["rect"]));
    window.click(centre(&m["items"][5]["rect"]));
    assert_eq!(flash_of(&window, "Compressed:"), "Compressed: note.txt.zip");
    assert_eq!(unzip_names(&project.join("note.txt.zip")), ["note.txt"]);

    let m = open_menu_on(&window, empty_space(&window.ui()["sidebar"]));
    assert!(m["items"][5]["enabled"] == false && m["items"][5]["reason"] == "point at a file or folder");
}

#[test]
fn extract_opens_zip_and_tar_gz_and_refuses_unsafe_archives() {
    let desk = Desk::new();
    desk.plain_shell();
    let root = desk.folder.path().canonicalize().unwrap();
    let project = project_tree(&root);
    let unix_file = (3u16 << 8) | 20;
    write_zip(
        &project.join("bundle.zip"),
        &[
            ("docs/a.txt", b"alpha\n", unix_file, 0o100644 << 16),
            ("docs/b.txt", b"beta\n", unix_file, 0o100644 << 16),
            ("top.txt", b"top\n", unix_file, 0o100644 << 16),
            ("empty/", b"", unix_file, 0o040755 << 16),
        ],
    );
    std::fs::create_dir(project.join("fake.zip")).unwrap();
    symlink(project.join("bundle.zip"), project.join("alias.zip")).unwrap();
    let stage = root.join("tar_stage");
    std::fs::create_dir_all(stage.join("data")).unwrap();
    std::fs::write(stage.join("data/payload.txt"), "tar payload\n").unwrap();
    assert!(Command::new("tar").args(["-czf", project.join("data.tar.gz").to_str().unwrap(), "-C", stage.to_str().unwrap(), "data/payload.txt"]).status().unwrap().success());
    write_zip(&project.join("up.zip"), &[("ok.txt", b"fine\n", unix_file, 0o100644 << 16), ("../escaped.txt", b"out\n", unix_file, 0o100644 << 16)]);
    write_zip(&project.join("abs.zip"), &[("/escaped-abs.txt", b"out\n", unix_file, 0o100644 << 16)]);
    write_zip(&project.join("link.zip"), &[("shortcut", b"/etc", unix_file, 0o120777 << 16)]);
    write_tar_symlink(&project.join("link.tar"), "shortcut", "/etc");

    desk.host(0, &[]);
    desk.last_in(&project, json!({}));
    let window = desk.open();
    let side = start(&window, &project);

    let m = open_menu_on(&window, centre(&row(&side, "bundle.zip")["rect"]));
    assert!(m["items"][4]["label"] == "Extract" && m["items"][4]["enabled"] == true && m["items"][4]["reason"].is_null());
    window.click(centre(&m["items"][4]["rect"]));
    assert_eq!(flash_of(&window, "Extracted:"), "Extracted: bundle");
    assert!(
        std::fs::read_to_string(project.join("bundle/docs/a.txt")).unwrap() == "alpha\n"
            && std::fs::read_to_string(project.join("bundle/top.txt")).unwrap() == "top\n"
            && project.join("bundle/empty").is_dir()
    );

    let side = window.when(|u| {
        (u["sidebar"]["dirmenu"]["archive_busy"] == false && u["sidebar"]["entries"].as_array()?.iter().any(|e| e["name"] == "bundle" && e["kind"] == "dir"))
            .then(|| u["sidebar"].clone())
    });
    let m = open_menu_on(&window, centre(&row(&side, "bundle.zip")["rect"]));
    window.click(centre(&m["items"][4]["rect"]));
    assert_eq!(flash_of(&window, "Extracted: bundle 2"), "Extracted: bundle 2");
    assert!(project.join("bundle 2/top.txt").is_file() && project.join("bundle/top.txt").is_file());

    let side = window.when(|u| {
        (u["sidebar"]["dirmenu"]["archive_busy"] == false && u["sidebar"]["entries"].as_array()?.iter().any(|e| e["name"] == "bundle 2" && e["kind"] == "dir"))
            .then(|| u["sidebar"].clone())
    });
    let m = open_menu_on(&window, centre(&row(&side, "data.tar.gz")["rect"]));
    window.click(centre(&m["items"][4]["rect"]));
    assert_eq!(flash_of(&window, "Extracted: data"), "Extracted: data");
    assert_eq!(std::fs::read_to_string(project.join("data").join("data").join("payload.txt")).unwrap(), "tar payload\n");

    let side = window.when(|u| {
        (u["sidebar"]["dirmenu"]["archive_busy"] == false && u["sidebar"]["entries"].as_array()?.iter().any(|e| e["name"] == "data" && e["kind"] == "dir"))
            .then(|| u["sidebar"].clone())
    });
    let m = open_menu_on(&window, centre(&row(&side, "note.txt")["rect"]));
    assert!(m["items"][4]["enabled"] == false && m["items"][4]["reason"] == "not an archive");
    let before = sorted_names(&project);
    window.click(centre(&m["items"][4]["rect"]));
    assert!(menu(&window)["open"] == false && sorted_names(&project) == before);

    let side = start(&window, &project);
    let m = open_menu_on(&window, centre(&row(&side, "fake.zip")["rect"]));
    assert!(m["items"][4]["enabled"] == false && m["items"][4]["reason"] == "not an archive");
    window.key("Escape");
    let m = open_menu_on(&window, centre(&row(&side, "alias.zip")["rect"]));
    assert_eq!(m["items"][4]["enabled"], true);
    window.click(centre(&m["items"][4]["rect"]));
    assert_eq!(flash_of(&window, "Extracted: alias"), "Extracted: alias");
    assert_eq!(std::fs::read_to_string(project.join("alias/top.txt")).unwrap(), "top\n");
    window.until(|u| u["sidebar"]["dirmenu"]["archive_busy"] == false && u["sidebar"]["entries"].as_array().is_some_and(|es| es.iter().any(|e| e["name"] == "alias")));

    let before_unsafe = sorted_names(&project);
    for (name, word) in [("up.zip", "goes up"), ("abs.zip", "root"), ("link.zip", "link"), ("link.tar", "link")] {
        let side = start(&window, &project);
        let m = open_menu_on(&window, centre(&row(&side, name)["rect"]));
        window.click(centre(&m["items"][4]["rect"]));
        let why = flash_of(&window, "Not extracted:");
        assert!(why.contains(word), "{name}: {why}");
        window.until(|u| u["sidebar"]["dirmenu"]["archive_busy"] == false);
    }
    assert_eq!(sorted_names(&project), before_unsafe, "no folder made by refused archives");
    assert!(!project.join("escaped.txt").exists() && !root.join("escaped.txt").exists() && !Path::new("/escaped-abs.txt").exists());
}

#[test]
fn a_second_archive_waits_for_the_first_and_the_other_lines_do_not() {
    let desk = Desk::new();
    desk.plain_shell();
    let project = project_tree(desk.folder.path());
    std::fs::create_dir(project.join("heavy")).unwrap();
    {
        let mut out = std::fs::File::create(project.join("heavy/random.bin")).unwrap();
        let mut s = 0x9E37_79B9_7F4A_7C15u64;
        let mut chunk = vec![0u8; 1 << 20];
        for _ in 0..96 {
            for word in chunk.chunks_exact_mut(8) {
                s ^= s >> 12;
                s ^= s << 25;
                s ^= s >> 27;
                word.copy_from_slice(&s.wrapping_mul(0x2545_F491_4F6C_DD1D).to_le_bytes());
            }
            out.write_all(&chunk).unwrap();
        }
    }
    desk.host(0, &[]);
    desk.last_in(&project, json!({}));
    let window = desk.open();
    let side = start(&window, &project);

    let m = open_menu_on(&window, centre(&row(&side, "heavy")["rect"]));
    window.click(centre(&m["items"][5]["rect"]));
    window.until(|u| u["sidebar"]["dirmenu"]["archive_busy"] == true);
    assert_eq!(menu(&window)["flash"], "Compressing heavy...");

    let m = open_menu_on(&window, centre(&row(&side, "note.txt")["rect"]));
    let busy = Some("an archive is being made");
    assert_eq!(&items_summary(&m)[4..], [(LINES[4], false, busy), (LINES[5], false, busy), (LINES[6], true, None)]);
    assert!(m["items"].as_array().unwrap()[..4].iter().all(|i| i["enabled"] == true));
    window.click(centre(&m["items"][5]["rect"]));
    assert_eq!(menu(&window)["flash"], "Compress: an archive is being made.");
    assert_eq!(flash_of(&window, "Compressed:"), "Compressed: heavy.zip");
    assert!(menu(&window)["archive_busy"] == false && !project.join("note.txt.zip").exists());
    let zips: Vec<_> = sorted_names(&project).into_iter().filter(|n| n.ends_with(".zip")).collect();
    assert_eq!(zips, ["heavy.zip"]);
}

struct Resume(i32);

impl Drop for Resume {
    fn drop(&mut self) {
        signal(self.0, libc::SIGCONT);
    }
}

#[test]
fn late_key_reading_keeps_every_script_and_too_many_chars_are_refused() {
    let desk = Desk::new();
    let window = desk.open();
    for text in ["é漢字שלום", "메모 안녕", "café èêë абвгд", "plain ascii"] {
        window.key("ctrl+u");
        window.until(|u| u["input"] == "");
        signal(window.pid(), libc::SIGSTOP);
        {
            let _resume = Resume(window.pid());
            window.display.type_text(text, Duration::from_millis(2));
        }
        wait_until(|| window.ui()["input"].as_str().is_some_and(|s| s.chars().count() >= text.chars().count()));
        assert_eq!(window.ui()["input"], text);
    }

    window.key("ctrl+u");
    window.until(|u| u["input"] == "");
    let too_many: String = (0..200u32).map(|n| char::from_u32(0xAC00 + n).unwrap()).collect();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| window.display.type_text(&too_many, Duration::from_millis(2))));
    let msg = caught.expect_err("expected refusal for 200 distinct Unicode chars");
    let text = msg.downcast_ref::<String>().map(String::as_str).or_else(|| msg.downcast_ref::<&str>().copied()).unwrap_or("");
    assert!(text.contains("type the text in parts"), "{text}");
    assert_eq!(window.ui()["input"], "");
}
