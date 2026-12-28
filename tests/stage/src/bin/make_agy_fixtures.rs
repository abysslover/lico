//! Makes the stores of `components/agy-store/fixtures` with the real SQLite library (`rusqlite`): `paged.db`, `paged.json`, `walled.db` with its `walled.db-wal`, `running.db`, `other.db`,
//! `measured.db`, `format.db` and `layout.db`. `walled.db` and its log hold the salts of SQLite and differ at every run, so what was measured of a store can be made alone (`measured`).
//!
//! Usage: `make-agy-fixtures [--out DIR] [measured]` (default DIR: `<repo>/components/agy-store/fixtures`).

use lico_stage::agy_store::{Step, Store};
use lico_stage::repo;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

struct Said {
    idx: i64,
    user: bool,
    at: u64,
    text: String,
}

fn write_paged_json(path: &Path, steps: usize, said: &[Said]) {
    let mut out = format!("{{\n\"steps\": {steps},\n\"said\": [\n");
    for (i, item) in said.iter().enumerate() {
        let text = serde_json::to_string(&item.text).unwrap();
        let comma = if i + 1 < said.len() { "," } else { "" };
        out.push_str(&format!("{{\n\"idx\": {},\n\"user\": {},\n\"at\": {},\n\"text\": {text}\n}}{comma}\n", item.idx, item.user, item.at));
    }
    out.push_str("]\n}\n");
    std::fs::write(path, out).unwrap();
}

fn make_main(dir: &Path) {
    let mut rows: Vec<Step> = Vec::new();
    let mut said: Vec<Said> = Vec::new();
    let (mut idx, mut now) = (0i64, 1_764_000_000u64);
    for turn in 0..40usize {
        for _ in 0..(3 + turn % 4) {
            rows.push(Step::tool(idx, Some(now), &format!("TOOL-{idx} {}", "t".repeat((turn * 37) % 900))));
            idx += 1;
            now += 2;
        }
        let tail = if turn % 5 == 0 { " 길게".repeat((turn * 53) % 300) } else { String::new() };
        let ask = format!("질문 {turn}: 이 파일을 읽고 요약해 주세요.\n두 번째 줄 {turn}{tail}");
        rows.push(Step::person(idx, Some(now), &ask));
        said.push(Said { idx, user: true, at: now, text: ask });
        idx += 1;
        now += 5;
        for part in 0..(1 + turn % 3) {
            let plain = format!("answer {turn}.{part} {}", "word ".repeat((turn * 61) % 700));
            if part == 1 {
                let shown = format!("rendered {turn}.{part} {}", "shown ".repeat((turn * 7) % 300));
                rows.push(Step::program(idx, Some(now), Some(&plain), Some("THINKING never said"), Some(&shown)));
                said.push(Said { idx, user: false, at: now, text: shown });
            } else {
                rows.push(Step::program(idx, Some(now), Some(&plain), Some("THINKING never said"), None));
                said.push(Said { idx, user: false, at: now, text: plain });
            }
            idx += 1;
            now += 9;
        }
    }
    rows.push(Step::program(idx, None, Some("no time here"), None, None));
    said.push(Said { idx, user: false, at: 0, text: "no time here".into() });
    idx += 1;
    rows.push(Step::program(idx, Some(now), Some(""), Some("only thinking"), None));

    let small = Store { page: 512, wal: true, user_version: 0 };
    small.make(&dir.join("paged.db"), &rows);
    let split = rows.len() - 14;
    small.make_with_log(&dir.join("walled.db"), &rows[..split], &rows[split..]);
    write_paged_json(&dir.join("paged.json"), rows.len(), &said);

    let running = vec![
        Step::tool(0, Some(1_764_100_000), "TOOL-0"),
        Step::person(1, Some(1_764_100_005), "first question"),
        Step::program(2, Some(1_764_100_010), Some("first answer"), None, None),
        Step::person(3, Some(1_764_100_020), "second question"),
        Step::program(4, Some(1_764_100_025), Some("second answer, half of it"), None, None).with_status(1),
        Step::tool(5, Some(1_764_100_026), "TOOL-5").with_status(1),
    ];
    small.make(&dir.join("running.db"), &running);

    let other = dir.join("other.db");
    let _ = std::fs::remove_file(&other);
    let db = Connection::open(&other).unwrap();
    db.execute_batch("CREATE TABLE steps (idx integer PRIMARY KEY, body blob); INSERT INTO steps VALUES (1, x'00');").unwrap();
}

fn make_measured(dir: &Path) {
    let rows = vec![
        Step::tool(0, Some(1_764_200_000), "TOOL-0 never said"),
        Step::person(1, Some(1_764_200_005), "first question"),
        Step::program(2, Some(1_764_200_010), Some("first answer"), Some("THINKING never said"), None),
        Step::person(3, Some(1_764_200_030), "second question\nin two lines"),
        Step::program(4, Some(1_764_200_055), Some("second answer"), None, None),
        Step::tool(5, Some(1_764_200_056), "TOOL-5 never said"),
        Step::program(6, None, Some("an answer with no time"), None, None),
    ];
    let store = Store { page: 4096, wal: true, user_version: 1 };
    store.make(&dir.join("measured.db"), &rows);
    let format_path = dir.join("format.db");
    store.make(&format_path, &rows);
    let db = Connection::open(&format_path).unwrap();
    db.execute("UPDATE steps SET step_format = 1 WHERE idx = 3", []).unwrap();
    db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
    drop(db);

    let layout = dir.join("layout.db");
    let _ = std::fs::remove_file(&layout);
    let db = Connection::open(&layout).unwrap();
    db.execute("CREATE TABLE steps (idx integer, step_type integer, step_payload blob, step_format integer, PRIMARY KEY (idx))", []).unwrap();
    let p = Step::person(1, Some(1_764_200_005), "first question").payload;
    db.execute("INSERT INTO steps VALUES (1, 14, ?, 0)", params![p]).unwrap();
    db.pragma_update(None, "user_version", 1).unwrap();
}

fn main() {
    let mut out_dir = repo().join("components/agy-store/fixtures");
    let mut only_measured = false;
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--out" => out_dir = PathBuf::from(it.next().expect("--out needs a directory")),
            "measured" => only_measured = true,
            other => {
                eprintln!("unknown argument {other}; usage: make-agy-fixtures [--out DIR] [measured]");
                std::process::exit(1);
            }
        }
    }
    std::fs::create_dir_all(&out_dir).unwrap();
    if !only_measured {
        make_main(&out_dir);
    }
    make_measured(&out_dir);
}
