//! M02-P07: memory pass (`MB-02`, `MB-06`) and full-milestone review (`R1`..`R5`) regression checks.

use lico_stage::accounts::account;
use lico_stage::{claude_args, lines, new_session, wait_until, Desk};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

fn rss_anon_kib(pid: i32) -> u64 {
    let text = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    text.lines()
        .find_map(|l| l.strip_prefix("RssAnon:")?.split_whitespace().next()?.parse::<u64>().ok())
        .unwrap_or(0)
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

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in data {
        s1 = (s1 + u32::from(b)) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}

/// Build a valid RGB PNG whose stored IDAT payload is ~2.3 MiB of incompressible pseudo-random bytes.
fn uncompressed_png(width: u32, height: u32) -> Vec<u8> {
    let row_len = 1 + (width as usize) * 3;
    let mut raw = vec![0u8; row_len * (height as usize)];
    let mut rng = 0x9E37_79B9_7F4A_7C15u64;
    for y in 0..height as usize {
        let base = y * row_len;
        raw[base] = 0;
        for b in &mut raw[base + 1..base + row_len] {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            *b = rng as u8;
        }
    }
    let mut idat = Vec::with_capacity(raw.len() + raw.len() / 65_535 * 5 + 16);
    idat.extend_from_slice(&[0x78, 0x01]);
    let mut chunks = raw.chunks(65_535).peekable();
    while let Some(part) = chunks.next() {
        let final_bit = u8::from(chunks.peek().is_none());
        let len = part.len() as u16;
        idat.push(final_bit);
        idat.extend_from_slice(&len.to_le_bytes());
        idat.extend_from_slice(&(!len).to_le_bytes());
        idat.extend_from_slice(part);
    }
    idat.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = Vec::with_capacity(idat.len() + 128);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut push_chunk = |tag: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(body);
        let mut crc_in = Vec::with_capacity(4 + body.len());
        crc_in.extend_from_slice(tag);
        crc_in.extend_from_slice(body);
        out.extend_from_slice(&crc32(&crc_in).to_be_bytes());
    };
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    push_chunk(b"IHDR", &ihdr);
    push_chunk(b"IDAT", &idat);
    push_chunk(b"IEND", b"");
    out
}

fn init_git_repo(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path).unwrap();
    let run = |args: &[&str]| {
        let st = Command::new("git").args(args).current_dir(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap();
        assert!(st.success(), "git {args:?}");
    };
    run(&["init", "-q", "-b", "main"]);
    run(&["config", "user.email", "test@example.com"]);
    run(&["config", "user.name", "Test"]);
    std::fs::write(path.join("README.md"), "# repo\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-q", "-m", "init"]);
    path.to_path_buf()
}

struct Owners {
    dir: PathBuf,
    procs: Vec<Child>,
    count: usize,
}

impl Owners {
    fn new(dir: PathBuf) -> Self {
        Self { dir, procs: Vec::new(), count: 0 }
    }

    fn png(&mut self, desk: &Desk, data: &[u8]) {
        self.nothing();
        self.count += 1;
        let file = self.dir.join(format!("owned_{}.png", self.count));
        std::fs::write(&file, data).unwrap();
        let proc = Command::new("xclip")
            .args(["-quiet", "-selection", "clipboard", "-t", "image/png", "-i"])
            .arg(&file)
            .env_clear()
            .envs(desk.environment())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("xclip");
        self.procs.push(proc);
        wait_until(|| desk.display.selection_owner("CLIPBOARD") != 0 && desk.display.selection("CLIPBOARD", "TARGETS").is_some());
    }

    fn nothing(&mut self) {
        for mut p in self.procs.drain(..) {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
}

impl Drop for Owners {
    fn drop(&mut self) {
        self.nothing();
    }
}

#[test]
fn m02_milestone_review_labels_search_cause_and_heap_trim() {
    let png = uncompressed_png(960, 800);
    assert!((2_100_000..=2_900_000).contains(&png.len()), "{}", png.len());

    let desk = Desk::new();
    let root = desk.folder.path().canonicalize().unwrap();
    let repo = init_git_repo(&root.join("myrepo"));
    let log_dir = root.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let wt_reply = conn.ok(json!({"op": "session.create", "kind": "claude", "account": &acc, "cwd": &repo, "worktree_branch": "feat/wt-unnamed"}));
    let sid_wt = wt_reply["session"].as_str().unwrap().to_string();
    let (sid_peer, _) = new_session(&mut conn, "claude", json!({"account": &acc, "mode": "auto", "name": "peer"}));

    let w = desk.open();
    let mut owners = Owners::new(root.clone());

    // R3 (before prompt): GUI list row shows 'myrepo' (and '(wt)'), never the raw session id prefix
    w.send("load");
    let ui_pre = w.until(|u| u["rows"].as_array().is_some_and(|rs| rs.len() == 2));
    let list_pre = ui_pre["list_text"].as_str().unwrap_or("");
    assert!(list_pre.contains("myrepo") && list_pre.contains("(wt)") && !list_pre.contains(&sid_wt[..7]), "{list_pre}");

    conn.ok(json!({"op": "input", "session": &sid_wt, "generation": 1, "request_id": "seed-wt", "text": "worktree_unique_needle"}));
    wait_until(|| {
        let s = conn.session(&sid_wt);
        s["activity"] == "idle" && s["seq"].as_i64().unwrap_or(0) >= 2
    });

    // R3: session.search and transfer.send both call the unnamed worktree session 'myrepo', not its raw worktree directory id
    let sr = conn.ok(json!({"op": "session.search", "query": "worktree_unique_needle"}));
    assert!(sr["total"].as_u64().unwrap_or(0) >= 1, "{sr}");
    assert!(sr["matches"].as_array().unwrap().iter().filter(|m| m["session"] == sid_wt).all(|m| m["name"] == "myrepo"), "{sr}");

    conn.ok(json!({"op": "transfer.send", "from": &sid_wt, "to": &sid_peer, "kind": "text", "text": "hello from unnamed wt"}));
    wait_until(|| lines(&log_dir, &sid_peer).iter().any(|ln| ln.contains("[from session 'myrepo'")));

    w.send("load");
    let ui0 = w.until(|u| u["rows"].as_array().is_some_and(|rs| rs.iter().any(|r| r["session"] == sid_wt && r["auto_title"] == "worktree_unique_needle")));
    let list0 = ui0["list_text"].as_str().unwrap_or("");
    assert!(list0.contains("worktree\u{2026}") && list0.contains("(wt)") && !list0.contains(&sid_wt[..7]), "{list0}");

    // Select peer session
    w.click(w.tab_body(&sid_peer));
    w.until(|u| u["selected"] == sid_peer);
    let causes_before = w.ui()["frame"]["causes"].clone();
    assert!(causes_before.get("search").is_some() && causes_before["selection"].is_u64(), "{causes_before}");

    // R1: opening and closing Ctrl+F attributes full repaint to Cause::Search, not Cause::Selection
    w.key("ctrl+f");
    let ui_search = w.until(|u| !u["search"].is_null());
    assert!(ui_search["frame"]["causes"]["search"].as_u64() > causes_before["search"].as_u64(), "{}", ui_search["frame"]["causes"]);
    assert_eq!(ui_search["frame"]["causes"]["selection"], causes_before["selection"], "{}", ui_search["frame"]["causes"]);
    w.key("Escape");
    w.until(|u| u["search"].is_null());

    // R5: selecting conversation lines and pressing plain Ctrl+C copies them to CLIPBOARD and Ctrl+V pastes them
    let screen_lines: Value = w.when(|u| Some(u["layout"]["lines"].clone()).filter(|ls| ls.as_array().is_some_and(|a| a.len() >= 2)));
    let y0 = (screen_lines[0][0].as_f64().unwrap() + screen_lines[0][1].as_f64().unwrap()) / 2.0;
    let y1 = (screen_lines[1][0].as_f64().unwrap() + screen_lines[1][1].as_f64().unwrap()) / 2.0;
    w.drag((500.0, y0), (500.0, y1), 1);
    let sel_text = w.when(|u| u["selection"].as_str().filter(|s| !s.is_empty()).map(str::to_string));
    let copied_before = w.ui()["copied"].as_u64().unwrap_or(0);
    w.key("ctrl+c");
    w.until(|u| u["copied"].as_u64().unwrap_or(0) > copied_before);
    let clip_out = desk.display.selection_text("CLIPBOARD").unwrap_or_default();
    let header = w.ui()["header"].as_str().unwrap_or("").to_string();
    assert!(clip_out == sel_text && header.contains("Copied "), "{clip_out:?} vs {sel_text:?}, header={header:?}");
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"] == sel_text);
    w.key("ctrl+u");
    w.until(|u| u["editor"]["text"] == "");
    w.key("Escape");
    w.until(|u| u["selection"].is_null());

    // R4 / MB-06: pasting a ~2.3 MiB PNG chip increases GUI RssAnon, and Escape reclaims it immediately via malloc_trim(0)
    let anon_before = rss_anon_kib(w.pid());
    owners.png(&desk, &png);
    w.key("ctrl+v");
    w.until(|u| !u["editor"]["picture"].is_null());
    owners.nothing();
    let anon_peak = rss_anon_kib(w.pid());
    assert!(anon_peak.saturating_sub(anon_before) >= 1800, "before={anon_before} peak={anon_peak}");

    w.display.keys(&["Escape"], std::time::Duration::from_millis(12)); // looked at as soon as the picture is gone
    w.until(|u| u["editor"]["picture"].is_null());
    let anon_after = rss_anon_kib(w.pid());
    assert!(anon_peak.saturating_sub(anon_after) >= 1500, "before={anon_before} peak={anon_peak} after={anon_after}");

    // MB-02: Escape with empty box hides/detaches the view cleanly
    w.key("Escape");
    w.until(|u| u["selected"].as_str().is_none_or(str::is_empty));
}
