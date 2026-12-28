//! Pasted and dragged pictures in the window (XF-05): Ctrl+V PNG chips, multi-picture messages, Escape order, 3 MiB/8000 px downscaling and 4-pic/12 MiB limits,
//! slot busy and stale-generation recovery, and pure-X11 Xdnd drag-and-drop (proxy and direct winit fallback, INCR chunks, JPEG/PNG/multi-file paths, Codex).

use lico_stage::pictures::{forged_head, make_png};
use lico_stage::{drag_onto, lines, new_session, sent, wait_for, wait_until, wait_upto, Desk, Folder, Owners, Programs, Window};
use lico_util::base64::base64_decode;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use x11rb::protocol::xproto::ConnectionExt as _;

const MIB3: usize = 3 * 1024 * 1024;
const FRAME: u32 = 0x56B4FF;

fn fill_noise(len: usize, seed: u64) -> Vec<u8> {
    let mut s = seed | 1;
    (0..len)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 24) as u8
        })
        .collect()
}

struct ResumeGuard(i32);
impl Drop for ResumeGuard {
    fn drop(&mut self) {
        unsafe { libc::kill(self.0, libc::SIGCONT) };
    }
}

fn both_programs(folder: &Folder) -> Vec<std::ffi::OsString> {
    Programs::new().with(folder, "claude", &[]).with(folder, "codex", &[]).args(folder)
}

fn editor(w: &Window) -> Value {
    w.ui()["editor"].take()
}

fn shown(w: &Window, note: &str) {
    w.until(|u| u["editor"]["note"] == note);
}

fn pasted_dir(desk: &Desk) -> PathBuf {
    desk.state().join("pasted")
}

fn pasted_files(desk: &Desk) -> Vec<String> {
    std::fs::read_dir(pasted_dir(desk))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

fn sent_users(folder: &Folder) -> Vec<Value> {
    sent(folder, "claude").into_iter().filter(|m| m["type"] == "user").collect()
}

fn picture_sent(folder: &Folder) -> Vec<Value> {
    sent_users(folder)
        .into_iter()
        .filter(|m| m["message"]["content"].as_array().is_some_and(|a| a.iter().any(|b| b["type"] == "image")))
        .collect()
}

fn fast_type(w: &Window, text: &str) {
    w.type_text(text);
    w.until(|u| u["editor"]["text"] == text);
}

fn start_sessions(desk: &Desk, with_codex: bool) -> (Window, PathBuf, Option<String>, String, String, String) {
    let log = desk.folder.join("log");
    let mut args = both_programs(&desk.folder);
    args.extend(["--log-dir".into(), log.clone().into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let codex = with_codex.then(|| new_session(&mut conn, "codex", json!({})).0);
    let (a, _) = new_session(&mut conn, "claude", json!({"name": "alpha"}));
    let (b, _) = new_session(&mut conn, "claude", json!({"name": "beta"}));
    let (c, _) = new_session(&mut conn, "claude", json!({"name": "gamma"}));
    let w = desk.open();
    let expected = if with_codex { 4 } else { 3 };
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == expected));
    (w, log, codex, a, b, c)
}

#[test]
fn ctrl_v_of_a_png_shows_a_chip_enter_sends_it_to_claude_before_the_text_and_the_chip_and_the_file_are_gone() {
    let png = make_png(40, 30, false).0;
    let desk = Desk::new();
    let (w, log, _, sid, sid_b, _) = start_sessions(&desk, false);
    let mut owners = Owners::new(&w.display);

    w.click(w.tab_body(&sid));
    assert_eq!(w.ui()["selected"], sid);

    // plain text pastes as text, no chip
    owners.own(b"plain words", "clipboard", None);
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"] == "plain words");
    assert!(editor(&w)["picture"].is_null() && editor(&w)["chip"].is_null());
    w.key("ctrl+u");

    // Ctrl+V of PNG: chip + line, box untouched
    owners.png(&png);
    fast_type(&w, "what is this?");
    w.key("ctrl+v");
    let state = wait_for(|| {
        let e = editor(&w);
        e["picture"].is_object().then_some(e)
    });
    assert_eq!(state["picture"], json!({"bytes": png.len(), "width": 40, "height": 30}));
    assert!(state["chip"] == "[picture 1 KiB, 40x30] - Esc removes it" && state["text"] == "what is this?", "{state}");

    // Escape removes chip, text stays, still in session
    w.key("Escape");
    let state = editor(&w);
    assert!(state["picture"].is_null() && state["chip"].is_null() && state["text"] == "what is this?" && w.ui()["selected"] == sid);

    // Shift+Insert reads PRIMARY (never carries PNG)
    owners.png(&png);
    w.key("shift+Insert");
    shown(&w, "Nothing to paste.");
    assert!(editor(&w)["picture"].is_null() && editor(&w)["chip"].is_null());
    w.key("ctrl+u");
    fast_type(&w, "what is this?");

    // Ctrl+V with empty clipboard: Nothing to paste
    owners.nothing();
    w.key("ctrl+v");
    shown(&w, "Nothing to paste.");
    assert!(editor(&w)["picture"].is_null());

    // paste PNG back, Enter sends image block before text, clears chip and pasted file
    owners.png(&png);
    w.key("ctrl+v");
    w.until(|u| u["editor"]["picture"].is_object());
    w.key("Return");
    let msgs = wait_for(|| {
        let m = picture_sent(&desk.folder);
        (!m.is_empty()).then_some(m)
    });
    let content = msgs[0]["message"]["content"].as_array().unwrap();
    let types: Vec<&str> = content.iter().filter_map(|b| b["type"].as_str()).collect();
    assert_eq!(types, ["image", "text"]);
    assert_eq!(base64_decode(content[0]["source"]["data"].as_str().unwrap()).unwrap(), png);
    assert_eq!(content[1]["text"], "what is this?");
    wait_until(|| lines(&log, &sid).iter().any(|l| l == ">> [picture 1 KiB] what is this?"));
    let state = editor(&w);
    assert!(state["picture"].is_null() && state["chip"].is_null() && state["text"] == "");
    wait_until(|| pasted_files(&desk).is_empty());

    // Enter with chip and empty box sends nothing
    let before = sent_users(&desk.folder).len();
    w.key("ctrl+v");
    w.until(|u| u["editor"]["picture"].is_object());
    w.key("Return");
    shown(&w, "Type a line to go with the picture.");
    assert!(editor(&w)["picture"].is_object() && sent_users(&desk.folder).len() == before && pasted_files(&desk).is_empty());

    // Escape drops selection first while keeping chip
    let hit_lines = wait_for(|| {
        let ls = w.ui()["layout"]["lines"].as_array()?.clone();
        (ls.len() >= 2).then_some(ls)
    });
    let y0 = (hit_lines[0][0].as_f64().unwrap() + hit_lines[0][1].as_f64().unwrap()) / 2.0;
    let y1 = (hit_lines[1][0].as_f64().unwrap() + hit_lines[1][1].as_f64().unwrap()) / 2.0;
    w.drag((500.0, y0), (500.0, y1), 2);
    w.until(|u| u["selection"].is_string());
    w.key("Escape");
    assert!(w.ui()["selection"].is_null() && editor(&w)["picture"].is_object());

    // chip stays with its session across switches
    w.click(w.tab_body(&sid_b));
    assert!(w.ui()["selected"] == sid_b && editor(&w)["picture"].is_null() && editor(&w)["chip"].is_null());
    w.click(w.tab_body(&sid));
    assert_eq!(editor(&w)["picture"]["bytes"].as_u64(), Some(png.len() as u64));

    // second picture stands beside first, Escape removes last then first then leaves session
    let png2 = make_png(50, 20, false).0;
    owners.png(&png2);
    w.key("ctrl+v");
    let state = wait_for(|| {
        let e = editor(&w);
        (e["picture"]["width"] == 50).then_some(e)
    });
    assert!(state["note"].is_null() && state["chip"] == "[2 pictures: 1 KiB, 40x30 | 1 KiB, 50x20] - Esc removes the last", "{state}");
    w.key("Escape");
    assert!(editor(&w)["picture"]["width"] == 40 && editor(&w)["chip"] == "[picture 1 KiB, 40x30] - Esc removes it");
    w.key("Escape");
    assert!(editor(&w)["picture"].is_null() && w.ui()["selected"] == sid);
    w.key("Escape");
    w.until(|u| u["selected"] != sid);

    // reopen session, paste two pictures and send as one message in order
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid);
    owners.png(&png);
    w.key("ctrl+v");
    let state = wait_for(|| {
        let e = editor(&w);
        e["picture"].is_object().then_some(e)
    });
    assert_eq!(state["chip"], "[picture 1 KiB, 40x30] - Esc removes it");
    owners.png(&png2);
    w.key("ctrl+v");
    w.until(|u| u["editor"]["picture"]["width"] == 50);
    let before = picture_sent(&desk.folder).len();
    fast_type(&w, "compare the two");
    w.key("Return");
    let sent_msg = wait_for(|| {
        let all = picture_sent(&desk.folder);
        (all.len() > before).then(|| all.last().unwrap().clone())
    });
    let blocks = sent_msg["message"]["content"].as_array().unwrap();
    let decoded: Vec<Vec<u8>> = blocks.iter().filter(|b| b["type"] == "image").map(|b| base64_decode(b["source"]["data"].as_str().unwrap()).unwrap()).collect();
    assert_eq!(decoded, [png, png2]);
    assert!(blocks.last().unwrap()["text"].as_str().unwrap().contains("compare the two"));
    w.until(|u| u["editor"]["picture"].is_null());
    wait_until(|| !pasted_files(&desk).iter().any(|f| f.ends_with(".png")));
}

#[test]
fn a_picture_that_cannot_be_taken_gives_its_sentence_and_no_chip_and_the_limits_of_four_and_of_twelve_mib_hold() {
    let desk = Desk::new();
    let (w, _, codex, sid_a, _, sid_c) = start_sessions(&desk, true);
    let codex = codex.unwrap();
    let mut owners = Owners::new(&w.display);
    w.click(w.tab_body(&sid_a));

    let refused = |owners: &mut Owners, data: &[u8], sentence: &str, target: &str| {
        owners.own(data, "clipboard", Some(target));
        w.key("ctrl+v");
        shown(&w, sentence);
        assert!(editor(&w)["picture"].is_null() && editor(&w)["chip"].is_null());
    };

    // forged oversized headers cannot be decoded/shrunk
    let mut over3 = forged_head(40, 30);
    over3.extend(fill_noise(MIB3 + 1 - over3.len(), 11));
    refused(&mut owners, &over3, "Paste refused: the picture is too large to make smaller.", "image/png");
    let mut wide9k = forged_head(9000, 30);
    wide9k.extend(fill_noise(1200, 13));
    refused(&mut owners, &wide9k, "Paste refused: the picture is too large to make smaller.", "image/png");

    // real pictures over 3 MiB and over 8000 px are shrunk and labelled "made smaller"
    for (big, (sw, sh)) in [(make_png(1300, 1000, true).0, (1024u64, 788u64)), (make_png(9000, 12, false).0, (1568, 2))] {
        assert!(big.len() > MIB3 || sw == 1568);
        owners.png(&big);
        w.key("ctrl+v");
        let state = wait_for(|| {
            let e = editor(&w);
            e["picture"].is_object().then_some(e)
        });
        let bytes = state["picture"]["bytes"].as_u64().unwrap() as usize;
        assert!(state["picture"]["width"] == sw && state["picture"]["height"] == sh && bytes <= MIB3, "{state}");
        assert_eq!(state["chip"], format!("[picture {} KiB, {sw}x{sh}, made smaller] - Esc removes it", (bytes + 512) / 1024));
        assert!(state["note"].is_null());
        w.key("Escape");
        w.until(|u| u["editor"]["picture"].is_null());
    }

    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0];
    jpeg.extend(fill_noise(100, 17));
    refused(&mut owners, &jpeg, "Nothing to paste: only text and PNG pictures can be pasted.", "image/jpeg");
    owners.nothing();
    w.key("ctrl+v");
    shown(&w, "Nothing to paste.");

    // exactly 3 MiB x 4 = 12 MiB; 5th refused, another session refused, removing 1 frees 3 MiB
    let mut three = forged_head(40, 30);
    three.extend(fill_noise(MIB3 - three.len(), 19));
    owners.png(&three);
    w.key("ctrl+v");
    let state = wait_for(|| {
        let e = editor(&w);
        e["picture"].is_object().then_some(e)
    });
    assert!(state["picture"]["bytes"] == MIB3 && state["chip"] == "[picture 3072 KiB, 40x30] - Esc removes it", "{state}");
    for n in 2..=4 {
        w.key("ctrl+v");
        let prefix = format!("[{n} pictures: ");
        w.until(|u| u["editor"]["chip"].as_str().is_some_and(|c| c.starts_with(&prefix)));
    }
    w.key("ctrl+v");
    shown(&w, "A message takes four pictures: send these first, or press Esc to remove the last.");

    w.click(w.tab_body(&codex));
    assert_eq!(w.ui()["selected"], codex);
    w.key("ctrl+v");
    shown(&w, "Too many pictures wait in this window: send or remove some first.");
    assert!(editor(&w)["picture"].is_null());

    w.click(w.tab_body(&sid_c));
    owners.png(&make_png(40, 30, false).0);
    w.key("ctrl+v");
    shown(&w, "Too many pictures wait in this window: send or remove some first.");
    assert!(editor(&w)["picture"].is_null());

    w.click(w.tab_body(&sid_a));
    w.key("Escape");
    w.click(w.tab_body(&sid_c));
    w.key("ctrl+v");
    w.until(|u| u["editor"]["picture"].is_object());
}

#[test]
fn a_slot_the_host_refuses_and_an_input_it_refuses_give_the_text_and_the_chip_back() {
    let png = make_png(40, 30, false).0;
    let desk = Desk::new();
    let (w, log, _, sid, _, _) = start_sessions(&desk, false);
    let mut owners = Owners::new(&w.display);
    w.click(w.tab_body(&sid));
    let mut conn = desk.conn();

    owners.png(&png);
    fast_type(&w, "kept text");
    w.key("ctrl+v");
    w.until(|u| u["editor"]["picture"].is_object());

    // 8 slots occupied -> host busy, text and chip restored
    for _ in 0..8 {
        conn.ok(json!({"op": "picture.slot"}));
    }
    w.key("Return");
    shown(&w, "Too many pictures are waiting, try again in a moment.");
    let state = editor(&w);
    assert!(state["text"] == "kept text" && state["picture"]["bytes"] == png.len() && picture_sent(&desk.folder).is_empty(), "{state}");
    for name in pasted_files(&desk) {
        let _ = std::fs::remove_file(pasted_dir(&desk).join(name));
    }

    // stale generation recovery (with retry if status tick beat key)
    let first_gen = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": sid, "generation": first_gen, "request_id": "first", "text": "first"}));
    wait_until(|| lines(&log, &sid).iter().any(|l| l == "[turn completed]"));

    let mut refused_state = None;
    let mut sent_before = 0;
    for _ in 0..6 {
        sent_before = picture_sent(&desk.folder).len();
        {
            let _resume = ResumeGuard(w.pid());
            unsafe { libc::kill(w.pid(), libc::SIGSTOP) };
            let gen = conn.session(&sid)["generation"].as_i64().unwrap();
            conn.ok(json!({"op": "session.close", "session": sid, "generation": gen}));
            wait_until(|| conn.session(&sid)["state"] == "disconnected");
            conn.ok(json!({"op": "session.resume", "session": sid, "generation": gen}));
            wait_until(|| conn.session(&sid)["state"] == "running");
            w.display.keys(&["Return"], Duration::from_millis(12));
        }
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            let e = editor(&w);
            if e["note"].as_str().is_some_and(|n| n.contains("Not sent")) {
                refused_state = Some(e);
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        if refused_state.is_some() {
            break;
        }
        assert!(picture_sent(&desk.folder).len() == sent_before + 1 && editor(&w)["picture"].is_null());
        wait_until(|| pasted_files(&desk).is_empty());
        owners.png(&png);
        fast_type(&w, "kept text");
        w.key("ctrl+v");
        w.until(|u| u["editor"]["picture"].is_object());
    }
    let state = refused_state.expect("stale generation was never triggered in 6 attempts");
    assert_eq!(state["note"], "Not sent: the session changed meanwhile; look at it and send again. The text is back in the box.");
    assert!(state["text"] == "kept text" && state["picture"].is_object() && picture_sent(&desk.folder).len() == sent_before && pasted_files(&desk).is_empty());
}

#[test]
fn a_picture_dragged_onto_the_chat_becomes_the_chip_other_files_their_paths_and_a_place_that_is_no_chat_refuses() {
    let desk = Desk::new();
    let (w, _, codex, sid_a, _, _) = start_sessions(&desk, true);
    let codex = codex.unwrap();

    let photo = desk.folder.join("my photo.jpg");
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x11, 0x08];
    jpeg.extend_from_slice(&90u16.to_be_bytes());
    jpeg.extend_from_slice(&160u16.to_be_bytes());
    jpeg.extend(fill_noise(150_000, 23));
    std::fs::write(&photo, &jpeg).unwrap();
    let uri = format!("file://{}/my%20photo.jpg\r\n", desk.folder.path().display()).into_bytes();

    // no chat open -> refused
    assert!(!drag_onto(&w, vec![("text/uri-list", uri.clone())], false, None));

    // open Claude chat, drag JPEG file -> bright frame while held, then chip, Enter sends as image/jpeg
    w.click(w.tab_body(&sid_a));
    fast_type(&w, "what is this?");
    let check_frame = || wait_until(|| w.display.pixel(1198, 400) == FRAME);
    assert!(drag_onto(&w, vec![("text/uri-list", uri.clone())], true, Some(&check_frame)));
    let state = wait_for(|| {
        let e = editor(&w);
        e["picture"].is_object().then_some(e)
    });
    assert!(state["chip"] == "[picture 147 KiB, 160x90] - Esc removes it" && state["text"] == "what is this?" && w.ui()["drag"]["over"] == false, "{state}");
    w.key("Return");
    let msgs = wait_for(|| {
        let m = picture_sent(&desk.folder);
        (!m.is_empty()).then_some(m)
    });
    let content = msgs[0]["message"]["content"].as_array().unwrap();
    assert_eq!(content[0]["source"]["media_type"], "image/jpeg");
    assert_eq!(base64_decode(content[0]["source"]["data"].as_str().unwrap()).unwrap(), jpeg);
    assert_eq!(content[1]["text"], "what is this?");

    // Chrome web-page drag (4 forms -> XdndTypeList + 2 MB INCR transfer)
    let mut png = forged_head(40, 30);
    png.extend(fill_noise(2_000_000, 29));
    let web = vec![
        ("text/x-moz-url", b"x".to_vec()),
        ("text/plain", b"http://x.test/a.png".to_vec()),
        ("text/html", b"<img>".to_vec()),
        ("application/octet-stream", png.clone()),
    ];
    assert!(drag_onto(&w, web, true, None));
    w.until(|u| u["editor"]["picture"] == json!({"bytes": png.len(), "width": 40, "height": 30}));
    w.key("Escape");

    // two files -> quoted paths at cursor, nothing sent
    let sent_n = sent_users(&desk.folder).len();
    let mut two_uris = uri.clone();
    two_uris.extend_from_slice(b"file:///etc/hostname\r\n");
    assert!(drag_onto(&w, vec![("text/uri-list", two_uris.clone())], true, None));
    let expected_paths = format!("'{}' /etc/hostname ", photo.display());
    w.until(|u| u["editor"]["text"] == expected_paths);
    assert!(editor(&w)["picture"].is_null() && sent_users(&desk.folder).len() == sent_n);

    // remove XdndProxy (GTK 4 / direct winit drop path)
    {
        let (conn, _) = x11rb::connect(Some(&w.display.name)).unwrap();
        let proxy_a = conn.intern_atom(false, b"XdndProxy").unwrap().reply().unwrap().atom;
        conn.delete_property(w.id(), proxy_a).unwrap().check().unwrap();
    }
    assert!(drag_onto(&w, vec![("text/uri-list", uri.clone())], true, Some(&check_frame)));
    w.until(|u| u["editor"]["picture"] == json!({"bytes": jpeg.len(), "width": 160, "height": 90}));
    w.key("Escape");
    assert!(drag_onto(&w, vec![("text/uri-list", two_uris)], true, None));
    let doubled = format!("{expected_paths}{expected_paths}");
    wait_upto(Duration::from_secs(10), || (editor(&w)["text"] == doubled).then_some(()));

    // Codex chat also accepts picture drop as a chip
    w.click(w.tab_body(&codex));
    assert!(drag_onto(&w, vec![("text/uri-list", uri)], true, None));
    w.until(|u| u["editor"]["picture"] == json!({"bytes": jpeg.len(), "width": 160, "height": 90}) && u["editor"]["text"] == "");
}
