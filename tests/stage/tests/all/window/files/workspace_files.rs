//! M04-P04: on-demand working-directory file viewer (`folder.list`, `folder.read`, `lico files`, `GET /v1/files*`, GUI `Files` panel, explicit `F5` / `Refresh` with zero background polling,
//! external `.html` launch via `LICO_OPEN_CMD` / `xdg-open`, and `+ New here` session creation).

use lico_stage::accounts::account;
use lico_stage::http::api;
use lico_stage::menus::VIEW;
use lico_stage::protocol;
use lico_stage::{centre, claude_args, host, new_session, wait_until, Desk, Folder, Start, Window};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::time::{Duration, SystemTime};

fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn tool_btn(u: &Value, id: &str) -> Value {
    u["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == id).cloned().unwrap_or_else(|| panic!("no toolbar button {id:?}"))
}

fn entry_names(files: &Value) -> Vec<String> {
    files["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap().to_string()).collect()
}

fn canonical(path: &Path) -> String {
    path.canonicalize().unwrap().to_string_lossy().into_owned()
}

fn has_str(array: &Value, needle: &str) -> bool {
    array.as_array().is_some_and(|a| a.iter().any(|v| v.as_str() == Some(needle)))
}

#[test]
fn folder_list_and_read_parity_and_security_across_socket_cli_and_http() {
    let folder = Folder::new();
    let token_file = folder.join("http.token");
    let work = folder.folder("workspace");
    std::fs::create_dir_all(work.join("src")).unwrap();
    std::fs::write(work.join("index.html"), "<!doctype html><title>Demo</title>\n").unwrap();
    std::fs::write(work.join("guide.pdf"), b"%PDF-1.7\n").unwrap();
    std::fs::write(work.join("notes.md"), "alpha\r\nbeta\t한글\n").unwrap();
    std::fs::write(work.join("binary.bin"), b"\x00\x01\x02\x03").unwrap();
    symlink(work.join("notes.md"), work.join("link.md")).unwrap();
    symlink(work.join("src"), work.join("src_link")).unwrap();
    symlink(work.join("missing.md"), work.join("dangling.md")).unwrap();

    let h = host(
        &folder,
        Start { sessions: 0, producing: 0, ..Start::default() }.args(["--text", "--http-port", "auto", "--http-token-file", token_file.to_str().unwrap()]),
    );
    let port = h.http_port.expect("http_port");
    let token = std::fs::read_to_string(&token_file).unwrap().trim().to_string();
    let mut conn = h.conn();

    let cap = conn.call(json!({"op": "capabilities"}));
    assert!(has_str(&cap["ops"], "folder.list") && has_str(&cap["ops"], "folder.read"));
    assert!(has_str(&cap["http_routes"], "GET /v1/files") && has_str(&cap["http_routes"], "GET /v1/files/read"));

    // 1. folder.list parity across socket, POST /v1, GET /v1/files, and CLI
    let work_str = work.to_str().unwrap();
    let req_list = json!({"op": "folder.list", "cwd": work_str});
    assert!(protocol::request(&req_list).is_empty());
    let sock_list = conn.call(req_list.clone());
    assert!(protocol::reply("folder.list", &sock_list).is_empty());
    assert_eq!(entry_names(&sock_list), ["src", "src_link", "binary.bin", "dangling.md", "guide.pdf", "index.html", "link.md", "notes.md"]);
    let by = |name: &str| sock_list["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap();
    assert!(by("src")["kind"] == "dir" && by("src")["external"] == false);
    assert!(by("src_link")["kind"] == "dir" && by("src_link")["external"] == false);
    assert!(by("dangling.md")["kind"] == "link" && by("dangling.md")["external"] == false);
    assert!(by("index.html")["is_html"] == true && by("index.html")["external"] == true);
    assert!(by("guide.pdf")["is_html"] == false && by("guide.pdf")["external"] == true);
    assert!(by("notes.md")["is_html"] == false && by("notes.md")["external"] == false);
    assert!(by("link.md")["kind"] == "file" && by("link.md")["external"] == false);

    assert_eq!(api(port, &token, "POST", "/v1", Some(req_list)), (200, sock_list.clone()));
    let q_cwd = percent_encode(work_str);
    assert_eq!(api(port, &token, "GET", &format!("/v1/files?cwd={q_cwd}"), None), (200, sock_list.clone()));

    let done_cli = h.cli(&["files", work_str]);
    assert!(done_cli.status.success());
    assert_eq!(serde_json::from_slice::<Value>(&done_cli.stdout).unwrap(), sock_list);

    // 2. folder.read parity (UTF-8 normalization + binary detection)
    let notes_path = work.join("notes.md");
    let notes_str = notes_path.to_str().unwrap();
    let req_read = json!({"op": "folder.read", "path": notes_str});
    assert!(protocol::request(&req_read).is_empty());
    let sock_read = conn.call(req_read);
    assert!(protocol::reply("folder.read", &sock_read).is_empty());
    assert!(sock_read["binary"] == false && sock_read["truncated"] == false);
    assert_eq!(sock_read["text"], "alpha\nbeta\t한글\n");

    let q_path = percent_encode(notes_str);
    assert_eq!(api(port, &token, "GET", &format!("/v1/files/read?path={q_path}"), None), (200, sock_read.clone()));

    let done_rcli = h.cli(&["files", "--read", notes_str]);
    assert!(done_rcli.status.success());
    assert_eq!(serde_json::from_slice::<Value>(&done_rcli.stdout).unwrap(), sock_read);

    let bin_read = conn.call(json!({"op": "folder.read", "path": work.join("binary.bin")}));
    assert!(protocol::reply("folder.read", &bin_read).is_empty());
    assert!(bin_read["binary"] == true && bin_read["text"] == "");

    // 3. Symlink following + security refusals on protected host state dir, broken links, relative paths
    let secret = h.log.join("probe.txt");
    std::fs::write(&secret, "nope").unwrap();
    symlink(&secret, work.join("secret_link.txt")).unwrap();
    symlink(&h.log, work.join("secret_dir_link")).unwrap();
    assert_eq!(conn.refused(json!({"op": "folder.list", "cwd": &h.log})), "folder_protected");
    assert_eq!(conn.refused(json!({"op": "folder.list", "cwd": work.join("secret_dir_link")})), "folder_protected");
    assert_eq!(conn.refused(json!({"op": "folder.read", "path": &secret})), "folder_protected");
    assert_eq!(conn.refused(json!({"op": "folder.read", "path": work.join("secret_link.txt")})), "folder_protected");
    let link_read = conn.ok(json!({"op": "folder.read", "path": work.join("link.md")}));
    assert_eq!(link_read["text"], "alpha\nbeta\t한글\n");
    let link_dir_list = conn.ok(json!({"op": "folder.list", "cwd": work.join("src_link")}));
    assert_eq!(link_dir_list["cwd"], canonical(&work.join("src")));
    assert_eq!(conn.refused(json!({"op": "folder.read", "path": work.join("dangling.md")})), "file_missing");
    assert_eq!(conn.refused(json!({"op": "folder.read", "path": "relative.txt"})), "folder_not_absolute");
    let q_miss = percent_encode(work.join("missing.md").to_str().unwrap());
    let (st_miss, body_miss) = api(port, &token, "GET", &format!("/v1/files/read?path={q_miss}"), None);
    assert!(st_miss == 404 && body_miss["error"] == "file_missing", "{st_miss} {body_miss}");
}

#[test]
fn gui_files_viewer_on_demand_f5_refresh_html_open_and_new_session_here() {
    let desk = Desk::new();
    let root = desk.folder.path();
    let proj = root.join("alpha");
    let sub = proj.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(proj.join("initial.txt"), "first file\n").unwrap();
    std::fs::write(sub.join("readme.md"), "# Subfolder Guide\nLine **two** of [the first](../initial.txt).\n").unwrap();
    std::fs::write(sub.join("report.html"), "<!doctype html><h1>Inspection OK</h1>\n").unwrap();
    std::fs::write(sub.join("slides.pdf"), b"%PDF-1.7\n").unwrap();
    std::fs::write(sub.join("raw_blob.bin"), b"\x7fELF\x00\x01\x02").unwrap();

    let opened_log = root.join("opened_targets.log");
    let opener = root.join("record_open.sh");
    lico_testkit::stand_in(&opener, &format!("#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n", opened_log.display()));

    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), root.join("logs").into()]);
    desk.set("LICO_OPEN_CMD", opener).set("LICO_NO_AUTO_OPEN", "1");
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": &proj, "name": "alpha-main"}));

    let w = desk.open();
    w.send("load");
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|items| items.iter().any(|t| t["session"] == sid)));
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid);

    // 1. View menu 'Working directory files' -> opens Files viewer in proj, exposes '+ New here' & 'Refresh'
    w.menu_click(VIEW, "Working directory files");
    let u_files = w.until(|u| {
        u["panel"]["files"].is_object()
            && u["toolbar"]["buttons"].as_array().is_some_and(|bs| !bs.is_empty() && bs.iter().all(|b| b["rect"].is_array()))
    });
    let f0 = &u_files["panel"]["files"];
    assert_eq!(f0["cwd"], canonical(&proj));
    assert!(f0["load_count"] == 1 && f0["refresh_count"] == 0);
    assert_eq!(entry_names(f0), ["sub", "initial.txt"]);
    let btns = u_files["toolbar"]["buttons"].as_array().unwrap();
    let ids: Vec<&str> = btns.iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(
        ids,
        [
            "accounts", "new_session", "new_browser", "new_terminal", "dashboard", "ncue", "dcue", "files_host", "new_here", "refresh_files", "toggle_hidden", "prev_page", "next_page",
            "words", "call_tab", "voice", "fold_answers", "chat_verbosity", "theme",
        ]
    );
    let icon = &btns[0]["rect"];
    let font = u_files["settings"]["font_px"].as_f64().unwrap();
    let title = &u_files["menu"]["titles"][0]["rect"];
    let one_line = (font + 5.0) * (title[3].as_f64().unwrap() - title[1].as_f64().unwrap()) / (font + 10.0);
    let icon_mid = (icon[1].as_f64().unwrap() + icon[3].as_f64().unwrap()) / 2.0;
    for b in &btns[7..btns.len() - 6] {
        let r = &b["rect"];
        let th = r[3].as_f64().unwrap() - r[1].as_f64().unwrap();
        let mid = (r[1].as_f64().unwrap() + r[3].as_f64().unwrap()) / 2.0;
        assert!((th - one_line).abs() <= 2.0, "{} {r} {one_line}", b["id"]);
        assert!((mid - icon_mid).abs() <= 1.0, "centred in the row: {} {r} {icon}", b["id"]);
    }

    // 2. Create a new file on disk -> NO background inotify/timer refresh occurs
    std::fs::write(proj.join("added_on_disk.txt"), "created later\n").unwrap();
    std::thread::sleep(Duration::from_millis(1300));
    let f_quiet = w.ui()["panel"]["files"].clone();
    assert!(f_quiet["load_count"] == 1 && f_quiet["refresh_count"] == 0);
    assert_eq!(entry_names(&f_quiet), ["sub", "initial.txt"]);

    // 3. Explicit F5 refreshes immediately; toolbar 'Refresh' click refreshes again
    w.key("F5");
    let u_f5 = w.until(|u| u["panel"]["files"]["refresh_count"] == 1);
    assert_eq!(u_f5["panel"]["files"]["load_count"], 2);
    assert_eq!(entry_names(&u_f5["panel"]["files"]), ["sub", "added_on_disk.txt", "initial.txt"]);
    assert!(u_f5["panel"]["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains("Refreshed."))));

    std::fs::write(proj.join("added_via_toolbar.txt"), "second refresh\n").unwrap();
    w.click(centre(&tool_btn(&u_f5, "refresh_files")["rect"]));
    let u_tb_ref = w.until(|u| u["panel"]["files"]["refresh_count"] == 2);
    assert!(entry_names(&u_tb_ref["panel"]["files"]).iter().any(|n| n == "added_via_toolbar.txt"));

    // 4. M32: one click selects and stays, two clicks enter 'sub'
    w.click(w.files_spot("entry", "added_via_toolbar.txt"));
    w.until(|u| {
        let f = &u["panel"]["files"];
        let c = f["cursor"].as_u64().unwrap_or(u64::MAX) as usize;
        f["entries"].as_array().and_then(|e| e.get(c)).is_some_and(|e| e["name"] == "added_via_toolbar.txt")
    });
    assert!(!opened_log.exists() && w.ui()["panel"]["files"]["mode"] == "dir");
    w.open_entry("sub");
    let u_sub = w.until(|u| u["panel"]["files"]["cwd"] == canonical(&sub) && u["layout"]["lines"].as_array().is_some_and(|l| l.len() >= 4));
    assert_eq!(entry_names(&u_sub["panel"]["files"]), ["raw_blob.bin", "readme.md", "report.html", "slides.pdf"]);
    let body_text: Vec<&str> = u_sub["panel"]["body"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(!body_text.join("\n").contains("V view HTML source"));

    // 5. Two clicks on 'readme.md' -> Markdown as a page, raw toggle by key & spot, link asks, Back returns, Escape returns to sub/
    let reads = |w: &Window, name: &str, lines: &[&str]| -> Value {
        let want: BTreeSet<&str> = lines.iter().copied().collect();
        w.when(|u| {
            let p = &u["panel"];
            let f = &p["files"];
            if f["mode"] != "preview" || f["preview"]["name"] != name {
                return None;
            }
            let body: BTreeSet<&str> = p["body"].as_array()?.iter().filter_map(Value::as_str).collect();
            want.is_subset(&body).then(|| f.clone())
        })
    };
    w.open_entry("readme.md");
    let page = ["Subfolder Guide", "Line two of the first."];
    assert_eq!(reads(&w, "readme.md", &page)["preview"]["page"], true);
    w.key("t");
    assert_eq!(reads(&w, "readme.md", &["# Subfolder Guide", "Line **two** of [the first](../initial.txt)."])["preview"]["page"], false);
    w.click(w.files_spot("shape", ""));
    reads(&w, "readme.md", &page);
    w.click(w.files_spot("link", "../initial.txt"));
    let menu = w.when(|u| {
        let m = &u["chatmenu"];
        (m["open"] == true && m["items"][0]["rect"].is_array()).then(|| m.clone())
    });
    let labels: Vec<&str> = menu["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Open file", "Open externally", "Open folder", "Copy path"]);
    w.key("Return");
    reads(&w, "initial.txt", &["first file"]);
    w.click(w.files_spot("back", ""));
    reads(&w, "readme.md", &page);
    w.key("Escape");
    let u_back = w.until(|u| u["panel"]["files"]["mode"] == "dir");
    assert_eq!(u_back["panel"]["files"]["cwd"], canonical(&sub));

    // 6. Two clicks on 'report.html', 'slides.pdf', and binary 'raw_blob.bin' -> invoke LICO_OPEN_CMD; 'v' does NOT preview HTML source
    for target_name in ["report.html", "slides.pdf", "raw_blob.bin"] {
        w.open_entry(target_name);
        let expected = canonical(&sub.join(target_name));
        wait_until(|| std::fs::read_to_string(&opened_log).is_ok_and(|t| t.contains(&expected)));
        let u_opened = w.until(|u| u["panel"]["files"]["last_opened"] == expected);
        assert_eq!(u_opened["panel"]["files"]["mode"], "dir");
        let notice = format!("Opened with system default: {target_name}");
        assert!(u_opened["panel"]["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains(&notice))));
    }
    w.key("v");
    std::thread::sleep(Duration::from_millis(120));
    let u_dir_again = w.ui();
    assert_eq!(u_dir_again["panel"]["files"]["mode"], "dir");

    // 7. Click Toolbar '+ New here' -> opens New session pre-filled with sub/ and launches session there
    w.click(centre(&tool_btn(&u_dir_again, "new_here")["rect"]));
    let u_form = w.until(|u| u["panel"]["title"] == "New session" && u["panel"]["form"].is_object());
    assert_eq!(u_form["panel"]["form"]["folder"], canonical(&sub));
    w.key("Return");
    let u_created = w.until(|u| u["panel"].is_null() && u["selected"].as_str().is_some_and(|s| !s.is_empty() && s != sid));
    let new_sid = u_created["selected"].as_str().unwrap().to_string();
    assert_eq!(conn.session(&new_sid)["cwd"], canonical(&sub));
    w.until(|u| u["header"].as_str().is_some_and(|h| h.ends_with("/alpha/sub")));
}

#[test]
fn the_files_window_walks_orders_asks_and_says_when_the_system_cannot_open_a_file() {
    let desk = Desk::new();
    let root = desk.folder.path();
    let (proj, inner) = (root.join("alpha"), root.join("alpha/inner"));
    std::fs::create_dir_all(&inner).unwrap();
    for (name, size, at) in [("a.txt", 5usize, 3_000u64), ("b.log", 900, 1_000), ("c.dat", 50, 2_000)] {
        let data: Vec<u8> = if name == "c.dat" { vec![0; size] } else { b"words\n".repeat(size)[..size].to_vec() };
        let path = proj.join(name);
        std::fs::write(&path, data).unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(at)).unwrap();
    }
    let opener = root.join("refuse.sh");
    lico_testkit::stand_in(&opener, "#!/bin/sh\nexit 3\n");

    desk.set("LICO_OPEN_CMD", opener);
    desk.host(0, &[]);
    desk.conn().ok(json!({"op": "settings.set", "last_cwd": &proj, "last_view": "files"}));

    let w = desk.open();
    let shown = |want: &dyn Fn(&Value) -> bool| -> Value {
        w.when(|u| {
            let f = &u["panel"]["files"];
            (f["mode"] == "dir" && f["spots"].as_array().is_some_and(|s| !s.is_empty()) && want(f)).then(|| f.clone())
        })
    };
    let menu = |what: &str, name: &str, label: &str| {
        w.clicks(w.files_spot(what, name), 3, 1);
        let m = w.when(|u| {
            let m = &u["sidebar"]["dirmenu"];
            (m["open"] == true && m["items"].as_array().is_some_and(|is| !is.is_empty() && is.iter().all(|i| i["rect"].is_array()))).then(|| m.clone())
        });
        let item = m["items"].as_array().unwrap().iter().find(|i| i["label"] == label).unwrap();
        w.click(centre(&item["rect"]));
    };
    let said = |words: &str| -> Value {
        w.when(|u| {
            let p = &u["panel"];
            p["body"].as_array().is_some_and(|b| b.iter().any(|l| l.as_str().is_some_and(|s| s.contains(words)))).then(|| p.clone())
        })
    };

    // the order by a heading; folders stay first, and a second press turns it round
    let first = shown(&|f| f["cwd"] == canonical(&proj));
    let mods: Vec<u64> = first["entries"].as_array().unwrap()[1..].iter().map(|e| e["modified"].as_u64().unwrap()).collect();
    assert!(entry_names(&first) == ["inner", "a.txt", "b.log", "c.dat"] && mods == [3_000, 1_000, 2_000]);
    w.click(w.files_spot("heading", "size"));
    shown(&|f| entry_names(f) == ["inner", "b.log", "c.dat", "a.txt"]);
    w.click(w.files_spot("heading", "changed"));
    shown(&|f| entry_names(f) == ["inner", "a.txt", "c.dat", "b.log"]);
    w.click(w.files_spot("heading", "changed"));
    shown(&|f| entry_names(f) == ["inner", "b.log", "c.dat", "a.txt"]);
    w.click(w.files_spot("heading", "name"));

    // into a folder, back, forward, up, and by a part of the path
    w.open_entry("inner");
    let empty = shown(&|f| f["cwd"] == canonical(&inner));
    assert!(empty["entries"] == json!([]) && empty["can"] == json!({"back": true, "forward": false, "up": true}));
    w.click(w.files_spot("back", ""));
    let back = shown(&|f| f["cwd"] == canonical(&proj));
    let cur = back["cursor"].as_u64().unwrap() as usize;
    assert!(back["entries"][cur]["name"] == "inner" && back["can"]["forward"] == true, "the list stands on the folder it came out of");
    w.click(w.files_spot("forward", ""));
    shown(&|f| f["cwd"] == canonical(&inner));
    w.click(w.files_spot("up", ""));
    shown(&|f| f["cwd"] == canonical(&proj));
    let root_name = root.canonicalize().unwrap().file_name().unwrap().to_string_lossy().into_owned();
    w.click(w.files_spot("crumb", &root_name));
    let up = shown(&|f| f["cwd"] == canonical(root));
    assert_eq!(up["entries"][up["cursor"].as_u64().unwrap() as usize]["name"], "alpha");
    w.key("alt+Left");
    shown(&|f| f["cwd"] == canonical(&proj));
    w.clicks(w.files_spot("entry", "a.txt"), 9, 1); // side buttons of a mouse: forward, then back
    shown(&|f| f["cwd"] == canonical(root));
    w.clicks(w.files_spot("entry", "alpha"), 8, 1);
    shown(&|f| f["cwd"] == canonical(&proj));

    // the menu of the right button: a new folder in an empty one, another name, and away with it; each time the window is there again, on what was made
    w.open_entry("inner");
    shown(&|f| f["cwd"] == canonical(&inner));
    menu("ground", "", "New folder");
    w.until(|u| u["panel"]["text_entry"] == true);
    w.type_text("made");
    w.key("Return");
    shown(&|f| entry_names(f) == ["made"] && f["cursor"] == 0 && f["cwd"] == canonical(&inner));
    menu("entry", "made", "Rename");
    w.until(|u| u["panel"]["text_entry"] == true);
    w.key("Escape");
    shown(&|f| entry_names(f) == ["made"]);
    w.key("F2");
    w.until(|u| u["panel"]["text_entry"] == true);
    w.type_text("2");
    w.key("Return");
    let renamed = shown(&|f| f["entries"].as_array().is_some_and(|e| e.len() == 1) && entry_names(f) != ["made"]);
    let new_name = entry_names(&renamed).pop().unwrap();
    assert!(inner.join(&new_name).is_dir() && !inner.join("made").exists());
    menu("entry", &new_name, "Delete");
    w.until(|u| u["panel"].is_object() && u["panel"]["files"].is_null());
    w.key("y");
    shown(&|f| f["entries"] == json!([]) && f["cwd"] == canonical(&inner));
    assert_eq!(std::fs::read_dir(&inner).unwrap().count(), 0);
    w.key("BackSpace");

    // no program of the system takes the file: a text is shown here, of anything else it is said
    shown(&|f| f["cwd"] == canonical(&proj));
    w.open_entry("a.txt");
    assert_eq!(said("its text is shown here")["files"]["preview"]["name"], "a.txt");
    w.key("Escape");
    w.open_entry("c.dat");
    assert_eq!(said("has no program that opens c.dat")["files"]["mode"], "dir");
}
