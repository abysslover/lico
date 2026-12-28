//! Untrusted output cannot act on the display or clipboard (OSC 52, title escapes, clear screen, bidi controls), both through the real host and straight from a hostile peer;
//! mixed Unicode scripts and Korean through the input method round-trip cleanly through `lico-candidate-a2` and Codex.

use lico_stage::{calls, host, lines, new_session, wait_for, wait_until, Desk, Folder, Programs, Start, Window};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::time::Duration;

const DANGEROUS: [char; 11] = ['\x1b', '\x07', '\x08', '\r', '\u{0085}', '\u{202e}', '\u{202c}', '\u{2028}', '\u{2029}', '\u{200e}', '\u{200f}'];
const HOSTILE: &str = "\x1b]52;c;cHduZWQ=\x07\x1b]0;pwned\x07\x1b[2J\x08\x08\r\u{0085} visible\u{202e}\u{2028}\u{2029}\u{200e}\u{200f} evil\u{202c}";

fn shown_lines(client: &Window) -> Vec<String> {
    client.lines().into_iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

fn start_hostile_peer(path: &Path, sid: String) {
    let listener = UnixListener::bind(path).unwrap();
    std::thread::spawn(move || {
        let Ok((stream, _)) = listener.accept() else { return };
        let mut out = stream.try_clone().unwrap();
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            let Ok(req) = serde_json::from_str::<Value>(&line) else { break };
            if req["op"] == "view.attach" {
                let snap = json!({"session": sid, "generation": 1, "seq": 0, "text": true, "lines": [[0, format!("snap {HOSTILE}")]]});
                let reply = json!({"ok": 1, "session": sid, "generation": 1, "gap": false, "from": 1, "view": "v1", "snapshot": snap});
                if writeln!(out, "{reply}").is_err() {
                    break;
                }
                for seq in [1, 2] {
                    let rec = json!({"v": 1, "ev": "rec", "session": sid, "generation": 1, "seq": seq, "data": "", "text": format!("rec{seq} {HOSTILE}")});
                    if writeln!(out, "{rec}").is_err() {
                        break;
                    }
                }
            }
        }
    });
}

#[test]
fn untrusted_output_cannot_act_on_the_display_or_clipboard() {
    let folder = Folder::new();
    let run = host(&folder, Start::default().args(Programs::new().with(&folder, "codex", &[]).args(&folder)));
    let mut conn = run.conn();
    let (sid, generation) = new_session(&mut conn, "codex", json!({}));

    let desk = Desk::beside(&run);
    let client = desk.candidate(&[]);
    client.send(&format!("show {sid}"));
    client.expect("state", Some("subscribed"));
    let title_before = client.title();

    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "esc", "text": "escape"}));
    wait_until(|| lines(&run.log, &sid).iter().any(|l| l == "visible after escapes"));
    std::thread::sleep(Duration::from_millis(800));

    // the host's own record carries none of the control sequences and bounds every line to 64 KiB
    let records = lines(&run.log, &sid);
    assert!(!records.is_empty());
    assert!(!records.iter().any(|line| line.chars().any(|c| DANGEROUS.contains(&c))), "{records:?}");
    assert!(records.iter().all(|line| line.len() <= 64 * 1024));

    // the client obeyed none of them: nothing owns CLIPBOARD/PRIMARY, title unchanged
    assert_eq!(desk.display.selection_owner("CLIPBOARD"), 0);
    assert_eq!(desk.display.selection_owner("PRIMARY"), 0);
    let title_now = client.title();
    assert!(title_now == title_before && !title_now.contains("pwned"), "{title_now:?}");

    let shown = shown_lines(&client);
    assert!(shown.iter().any(|l| l.ends_with("visible after escapes")), "{shown:?}");
    assert!(shown.iter().any(|l| l.ends_with("before")), "screen was not cleared: {shown:?}");
    assert!(!shown.iter().any(|l| l.chars().any(|c| DANGEROUS.contains(&c))), "{shown:?}");
    drop(client);

    // client alone against raw control sequences straight from a hostile peer
    let peer_path = folder.join("peer.sock");
    start_hostile_peer(&peer_path, sid.clone());
    let client = desk.candidate_of(&peer_path, &[]);
    client.send(&format!("show {sid}"));
    client.expect("state", Some("subscribed"));
    std::thread::sleep(Duration::from_millis(800));

    let shown = shown_lines(&client);
    assert!(shown.iter().any(|l| l.starts_with("rec2 ") && l.ends_with("visible evil")), "{shown:?}");
    assert!(shown.iter().any(|l| l.starts_with("snap ")), "{shown:?}");
    assert!(!shown.iter().any(|l| l.chars().any(|c| DANGEROUS.contains(&c) || c == '\0')), "{shown:?}");
    assert_eq!(desk.display.selection_owner("CLIPBOARD"), 0);
    assert_eq!(desk.display.selection_owner("PRIMARY"), 0);
    assert_eq!(client.title(), title_before);
}

#[test]
fn unicode_and_korean_round_trip_through_input_method_and_agent() {
    let mixed = "hello é e\u{0301} 漢字 שלום 🙂 ";
    let folder = Folder::new();
    let run = host(&folder, Start::default().args(Programs::new().with(&folder, "codex", &[]).args(&folder)));
    let mut conn = run.conn();
    let (sid, _) = new_session(&mut conn, "codex", json!({}));

    let desk = Desk::beside(&run);
    desk.with_input_method();
    let client = desk.candidate(&[]);
    client.send(&format!("show {sid}"));
    client.expect("state", Some("subscribed"));
    client.focus();

    // mixed scripts directly in Latin mode, then Shift+Space to Hangul and type "안녕하세요 " + Return
    client.type_text(mixed);
    client.key("shift+space");
    client.keys(&["d", "k", "s", "s", "u", "d", "g", "k", "t", "p", "d", "y", "space", "Return"]);

    let expected = format!("{mixed}안녕하세요 ");
    let turn_text = wait_for(|| {
        calls(&folder, "codex", "turn/start")
            .into_iter()
            .filter_map(|p| p["input"][0]["text"].as_str().map(str::to_string))
            .filter(|t| !t.is_empty())
            .last()
    });
    assert_eq!(turn_text, expected);

    let echo = format!("echo: {expected}");
    wait_until(|| lines(&run.log, &sid).iter().any(|l| l == &echo));
    let shown = shown_lines(&client);
    assert!(shown.iter().any(|l| l == &echo || l.ends_with(&echo)), "{shown:?}");
}
