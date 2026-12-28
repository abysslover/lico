//! Frame cost: line/probe/label caching on unchanged frames, pixel identity of font shortcuts vs plain fonts,
//! scroll-step incremental painting vs full repaint, `--no-scroll-step`, and the two font-path workloads.

use lico_stage::proc::signal;
use lico_stage::{host, Desk, Folder, Shot, Start, Window, TEXT_X};
use serde_json::{json, Value};
use std::time::Duration;

fn client_on(desk: &Desk, extra: &[&str]) -> Window {
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let mut args = vec!["--ui"];
    args.extend_from_slice(extra);
    let client = desk.candidate(&args);
    client.until(|u| u["frame"]["frames"].as_u64() >= Some(1));
    client.focus();
    client.quiet(Duration::from_millis(50));
    client
}

/// The picture with the bottom-left memory-total corner blanked (3 rows of 18 px, left of `TEXT_X - 4`).
fn without_total_line(shot: &Shot) -> Shot {
    let mut out = shot.clone();
    let list_w = (TEXT_X - 4).min(out.width);
    for y in out.height.saturating_sub(3 * 18)..out.height {
        out.pixels[y * out.width..y * out.width + list_w].fill(0);
    }
    out
}

fn differing_rows(a: &Shot, b: &Shot) -> Vec<usize> {
    without_total_line(a).differing_rows(&without_total_line(b))
}

struct Resume(i32);

impl Drop for Resume {
    fn drop(&mut self) {
        signal(self.0, libc::SIGCONT);
    }
}

#[test]
fn an_unchanged_frame_shapes_no_line_and_probes_no_character() {
    let folder = Folder::new();
    let host = host(&folder, Start { sessions: 1, producing: 0, history: 60, ..Start::default() }.args(["--text", "--payload", "110"]));
    host.conn().ok(json!({"op": "settings.set", "fold_answers": false}));
    let desk = Desk::beside(&host);
    let client = client_on(&desk, &[]);
    client.show(&host.sessions[0], 35);

    let state = client.ui();
    let first = state["frame"].clone();
    let mut totals = vec![state["memory"]["total"].clone()]; // memory in whole MiB may move: a new figure is a new label, shaped once
    assert!(first["lines_shaped"].as_u64() >= Some(20) && first["probes"].as_u64() > Some(0) && first["frames"].as_u64() > Some(0), "{first}");
    assert!(first["layout_us"].as_u64() > Some(0) && first["layout_us"].as_u64() <= first["total_us"].as_u64() && first["paint_us"].as_u64() > Some(0), "{first}");

    let first_frames = first["frames"].as_u64().unwrap();
    for _ in 0..3 {
        let before = client.frames();
        client.send("redraw");
        client.until(|u| u["frame"]["frames"].as_u64() > Some(before));
        totals.push(client.ui()["memory"]["total"].take());
    }
    let after = client.until(|u| u["frame"]["frames"].as_u64() >= Some(first_frames + 3));
    let again = &after["frame"];
    totals.push(after["memory"]["total"].clone());
    let moved = totals.windows(2).filter(|pair| pair[0] != pair[1]).count() as u64;
    assert!(again["frames"].as_u64() >= Some(first_frames + 3), "{again}");
    assert_eq!(again["lines_shaped"], first["lines_shaped"], "an unchanged line was shaped again");
    assert_eq!(again["probes"], first["probes"], "a character was looked up again");
    let shaped = again["label_shapes"].as_u64().unwrap() - first["label_shapes"].as_u64().unwrap();
    assert!(shaped <= moved, "an unchanged label was shaped again: {shaped} labels shaped, memory total changed {moved} times ({totals:?})");
}

#[test]
fn lines_in_several_scripts_look_the_same_with_and_without_the_font_shortcuts() {
    for workload in ["--text", "--realistic-text"] {
        let folder = Folder::new();
        let host = host(&folder, Start { sessions: 1, producing: 0, history: 60, ..Start::default() }.args([workload, "--payload", "110"]));
        let sid = &host.sessions[0];
        let desk = Desk::beside(&host);
        let capture = |extra: &[&str]| -> (Shot, Value) {
            let client = client_on(&desk, extra);
            client.show(sid, 35);
            let shot = desk.display.shot();
            let frame = client.ui()["frame"].take();
            client.send("quit");
            assert!(client.ends_within(Duration::from_secs(10)).is_some());
            (shot, frame)
        };
        let (a, fast) = capture(&[]);
        let (b, plain) = capture(&["--plain-fonts"]);
        assert!(fast["probes"].as_u64() > Some(0), "the picture must come from the shortcut ({workload}): {fast}");
        assert_eq!(plain["probes"], 0, "--plain-fonts keeps the old search ({workload}): {plain}");
        assert!(a.pixels.len() == b.pixels.len() && a.pixels.len() * 3 > 1_000_000);
        let background = a.colours((0, 0, a.width, a.height))[0].1;
        assert!(background < (a.pixels.len() as f64 * 0.97) as usize, "pictures must hold text ({workload})");
        let rows = differing_rows(&a, &b);
        assert!(rows.is_empty(), "{workload}: {} pixel rows differ, y={}..{}", rows.len(), rows[0], rows[rows.len() - 1]);
    }
}

#[test]
fn the_picture_comparison_leaves_out_the_corner_with_the_memory_total_and_nothing_else() {
    let (width, height) = (1200, 800);
    let plain = Shot { width, height, pixels: vec![0; width * height] };
    let mut in_corner = plain.clone();
    in_corner.pixels[(height - 12) * width + (TEXT_X - 5)] = 7; // the total line, under the list, in its last column
    let mut above = plain.clone();
    above.pixels[(height - 55) * width + 100] = 7; // one row above the three lines
    let mut beside = plain.clone();
    beside.pixels[(height - 12) * width + (TEXT_X - 4)] = 7; // the first column right of the list: the transcript's side
    assert_eq!(differing_rows(&plain, &in_corner), Vec::<usize>::new());
    assert_eq!(differing_rows(&plain, &above), vec![height - 55]);
    assert_eq!(differing_rows(&plain, &beside), vec![height - 12]);
}

#[test]
fn a_flowing_stream_drawn_by_scroll_steps_looks_like_a_full_repaint_on_the_x_server() {
    let folder = Folder::new();
    let host = host(&folder, Start { sessions: 1, producing: 1, history: 60, ..Start::default() }.args(["--realistic-text", "--payload", "110"]));
    host.conn().ok(json!({"op": "settings.set", "fold_answers": false}));
    let desk = Desk::beside(&host);
    let client = client_on(&desk, &["--menu"]);
    client.show(&host.sessions[0], 35);

    let seen = client.until(|u| u["frame"]["causes"]["shift"].as_u64() >= Some(12));
    let flowing = &seen["frame"];
    let list_w = seen["layout"]["list_w"].as_f64().unwrap();
    client.click((list_w + 20.0, 10.0)); // first menu title (to the right of the left column)
    client.until(|u| u["frame"]["causes"]["menu"].as_u64() >= Some(1));
    std::thread::sleep(Duration::from_millis(250)); // output flows behind the open menu
    client.key("Escape");
    let want_shift = flowing["causes"]["shift"].as_u64().unwrap() + 3;
    client.until(|u| u["frame"]["causes"]["menu"].as_u64() >= Some(2) && u["frame"]["causes"]["shift"].as_u64() > Some(want_shift));

    signal(host.pid, libc::SIGSTOP); // freeze the host so nothing new arrives during comparison
    let _resume = Resume(host.pid);
    client.quiet(Duration::from_millis(150));
    let state = client.ui()["frame"].take();
    let stepped = desk.display.shot();
    let first_before = state["causes"]["first"].as_u64().unwrap();
    client.send("repaint");
    client.until(|u| u["frame"]["causes"]["first"].as_u64() >= Some(first_before + 1));
    client.quiet(Duration::from_millis(100));
    let repainted = desk.display.shot();
    let after = client.ui()["frame"].take();

    let causes = &state["causes"];
    assert!(flowing["causes"]["shift"].as_u64() >= Some(10), "{}", flowing["causes"]);
    assert!(causes["shift"].as_u64() > flowing["causes"]["shift"].as_u64(), "{causes}");
    assert!(causes["menu"].as_u64() >= Some(2), "frames with menu open and after close: {causes}");
    assert!(state["kept_rows"].as_u64() > Some(0) && state["scroll_step"] == true, "{state}");
    assert!(causes["buffer_age"].as_u64() <= Some(2), "softbuffer buffer age must stay 1 on this server: {causes}");
    assert_eq!(after["causes"]["first"].as_u64(), Some(first_before + 1), "repaint is a full repaint");
    assert!(stepped.pixels.len() == repainted.pixels.len() && stepped.pixels.len() * 3 > 1_000_000);
    let rows = differing_rows(&stepped, &repainted);
    assert!(rows.is_empty(), "{} pixel rows differ between stepped and full repaint, y={}..{}; causes {causes}", rows.len(), rows[0], rows[rows.len() - 1]);
}

#[test]
fn with_the_scroll_step_off_every_frame_is_a_full_repaint() {
    let folder = Folder::new();
    let host = host(&folder, Start { sessions: 1, producing: 1, history: 60, ..Start::default() }.args(["--realistic-text", "--payload", "110"]));
    let desk = Desk::beside(&host);
    let client = client_on(&desk, &["--menu", "--no-scroll-step"]);
    client.show(&host.sessions[0], 35);
    let frame = client.until(|u| u["frame"]["frames"].as_u64() >= Some(12))["frame"].take();
    assert!(frame["scroll_step"] == false && frame["kept_rows"] == 0, "{frame}");
    assert!(frame["causes"]["shift"] == 0 && frame["causes"]["disabled"] == frame["frames"], "{}", frame["causes"]);
}

#[test]
fn the_two_text_workloads_take_the_two_font_paths() {
    let run = |flag: &str| -> (Value, Vec<String>) {
        let folder = Folder::new();
        let host = host(&folder, Start { sessions: 1, producing: 0, history: 60, ..Start::default() }.args([flag, "--payload", "110"]));
        host.conn().ok(json!({"op": "settings.set", "fold_answers": false}));
        let desk = Desk::beside(&host);
        let client = client_on(&desk, &[]);
        client.show(&host.sessions[0], 35);
        let text: Vec<String> = client.lines().into_iter().map(|v| v.as_str().unwrap().to_string()).collect();
        (client.ui()["frame"].take(), text)
    };
    let (real, real_lines) = run("--realistic-text");
    let (mixed, mixed_lines) = run("--text");

    assert!(real["lines_shaped"].as_u64() >= Some(20) && real["lines_exact"] == 0, "{real}");
    assert!(!real_lines.iter().any(|l| l.contains("שלום") || l.contains('\u{0301}')));
    assert!(real_lines.iter().any(|l| l.contains('\u{2192}')) && real_lines.iter().any(|l| l.contains('\u{2713}')));
    assert!(
        mixed["lines_shaped"].as_u64() >= Some(20) && mixed["lines_exact"].as_u64().unwrap() * 2 > mixed["lines_shaped"].as_u64().unwrap(),
        "{mixed}"
    );
    assert!(mixed_lines.iter().any(|l| l.contains("שלום")) && mixed_lines.iter().any(|l| l.contains('\u{0301}')));
}
