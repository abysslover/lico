//! Files dropped onto a chat of another computer (M29-P15): they are copied there and the paths of the copies go into the box; a picture goes as a picture.

use super::{account_there, bench, mode, picks, text, BOX};
use lico_png::testing::read_png;
use lico_stage::pictures::make_png;
use lico_stage::{claude_args, drag_onto, protocol, wait_for, Desk, Window};
use lico_util::base64::base64_decode;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MIB3: usize = 3 * 1024 * 1024;

fn editor(window: &Window) -> Value {
    window.ui()["editor"].take()
}

/// The person drops these files, by the encoded addresses of them, and the window takes them.
#[track_caller]
fn drops(window: &Window, addresses: &[String]) {
    let list: String = addresses.iter().map(|at| format!("file://{at}\r\n")).collect();
    assert!(drag_onto(window, vec![("text/uri-list", list.into_bytes())], true, None));
}

/// The folders in the temporary folder of the computer.
fn copies(temporary: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(temporary).unwrap().map(|entry| entry.unwrap().path()).collect()
}

/// The content of the message with a picture the program there was given.
fn picture_there(received: &Path) -> Option<Value> {
    let whole = std::fs::read_to_string(received).unwrap_or_default();
    let messages = whole.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    messages.map(|mut m| m["message"]["content"].take()).find(|content| content[0]["type"] == "image")
}

#[test]
fn files_dropped_onto_a_chat_of_another_computer_are_copied_there_and_their_paths_go_into_its_box() {
    let desk = Desk::new();
    let bench = bench(&desk.folder);
    let root = desk.folder.path().canonicalize().unwrap();
    let (notes, data, temporary) = (root.join("my notes.txt"), root.join("data.bin"), bench.home.with_file_name("tmp"));
    std::fs::write(&notes, "read me\n").unwrap();
    let bytes = lico_png::testing::noise(1000, 1667, 7); // 5 MB
    std::fs::write(&data, &bytes).unwrap();
    desk.host(0, &[claude_args(&desk.folder), bench.computers.args()].concat());
    let mut conn = desk.conn();
    let account = account_there(&mut conn, "claude", "Far", BOX);
    let far = conn.ok(json!({"op": "session.create", "kind": "claude", "account": account, "cwd": "~/projects/experiment"}))["session"].as_str().unwrap().to_string();

    // the operation: an answer of the protocol's shape, and nothing but absolute paths of a session
    let asks = |paths: Value| json!({"op": "files.place", "session": far, "paths": paths});
    let one = asks(json!([notes]));
    let placed = conn.ok(one.clone());
    assert!(protocol::request(&one).is_empty() && protocol::reply("files.place", &placed).is_empty(), "{placed}");
    for wrong in [json!([]), json!(["notes.txt"]), json!(vec![&notes; 33])] {
        assert_eq!(conn.call(asks(wrong.clone()))["error"], "bad_request", "{wrong}");
    }
    assert_eq!(conn.call(asks(json!([root])))["error"], "file_not_regular");
    let first = copies(&temporary);

    // M29-P19: the strip shows the tabs of the place on the left, and another computer is one place whatever folder of it is listed
    let window = desk.open();
    window.until(|u| u["rows"].as_array().is_some_and(|rows| !rows.is_empty()));
    assert!(!super::tabs(&window.settled()).contains(&far.as_str()), "a conversation of another computer is no tab among the folders of this one");
    let left = picks(&window, BOX);
    window.until(|u| u["tabs"]["folder"]["workspace"] == "gpu-box:");
    assert_ne!(left["cwd"], "~/projects/experiment", "the left side lists the home of that computer, not the folder of the conversation");

    window.click(window.tab_body(&far));
    window.until(|u| u["drag"]["takes"] == true);
    let two = [format!("{}/my%20notes.txt", text(&root)), text(&data).to_string()];
    drops(&window, &two);
    let written = window.when(|u| u["editor"]["text"].as_str().filter(|text| !text.is_empty()).map(str::to_string));
    let made: Vec<_> = copies(&temporary).into_iter().filter(|at| !first.contains(at)).collect();
    let [made] = &made[..] else { panic!("one new folder: {made:?}") };
    let (notes_there, data_there) = (made.join("my notes.txt"), made.join("data.bin"));
    assert_eq!(written, format!("'{}' {} ", text(&notes_there), text(&data_there)));
    assert_eq!(std::fs::read_to_string(&notes_there).unwrap(), "read me\n");
    assert!(std::fs::read(&data_there).unwrap() == bytes, "the copy holds the same bytes");
    assert_eq!((mode(made), mode(&data_there)), (0o700, 0o600));

    // one picture over 3 MiB: a smaller copy of it is the chip, and the program on the other computer gets its bytes
    let (big, _) = make_png(1300, 1000, true);
    assert!(big.len() > MIB3);
    std::fs::write(root.join("big.png"), big).unwrap();
    drops(&window, &[text(&root.join("big.png")).to_string()]);
    window.until(|u| u["editor"]["picture"].is_object());
    let shown = editor(&window);
    let (chip, size) = (&shown["picture"], shown["picture"]["bytes"].as_u64().unwrap());
    assert!(chip["width"] == 1024 && chip["height"] == 788 && size as usize <= MIB3, "{chip}");
    assert_eq!(shown["chip"], format!("[picture {} KiB, 1024x788, made smaller] - Esc removes it", (size + 512) / 1024));
    assert!(shown["note"].is_null() && shown["text"] == written, "{shown}");
    window.key("Return");
    let sent = wait_for(|| picture_there(&bench.computers.received(BOX, "claude")));
    let png = base64_decode(sent[0]["source"]["data"].as_str().unwrap()).unwrap();
    let picture = read_png(&png).unwrap();
    assert_eq!((sent[0]["source"]["media_type"].as_str(), png.len() as u64, picture.w, picture.h), (Some("image/png"), size, 1024, 788));
    assert_eq!(sent[1]["text"].as_str().unwrap().trim(), written.trim());
    window.until(|u| u["editor"]["text"] == "");

    // the computer answers no more: the reason under the box, and nothing in the box
    std::fs::rename(&bench.home, bench.home.with_file_name("gone")).unwrap();
    drops(&window, &two);
    window.until(|u| u["editor"]["note"] == "Not copied: gpu-box did not answer.");
    assert_eq!(editor(&window)["text"], "");
}
