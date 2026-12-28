//! Scrolling up in a conversation of agy (M25-P26): above the end that was copied, the lines come from the program's store, a page at a time, with numbers below zero and with their times.

use lico_stage::agy::{agy_host, conversation, put_store};
use lico_stage::{lines, new_session, records, registered, wait_until, Conn, Folder, Host};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use super::store::{open, put_no_log, turns, BASE};

/// Every step of the store has so many numbers (`agy_store::LINES`).
const LINES: i64 = 16;

/// The number of the first line of a step: the newest step below the copied end has the last ones below zero.
fn seq(idx: i64, cursor: i64) -> i64 {
    (idx - cursor) * LINES
}

/// Where the host keeps at which step the copied end begins.
fn keeper(host: &Host, session: &str) -> PathBuf {
    PathBuf::from(format!("{}.agy", host.log.display())).join(format!("{session}.agybefore"))
}

fn kept(host: &Host, session: &str) -> i64 {
    std::fs::read_to_string(keeper(host, session)).unwrap().trim().parse().unwrap()
}

/// A conversation of forty turns in a session: the host, the session, its generation and the store.
fn opened(folder: &Folder) -> (Host, Conn, String, i64, PathBuf) {
    let store = put_store(folder, conversation(), &turns(40));
    let host = agy_host(folder);
    let mut conn = host.conn();
    let made = open(folder, &mut conn);
    (host, conn, made["session"].as_str().unwrap().into(), made["generation"].as_i64().unwrap(), store)
}

fn first_of(host: &Host, session: &str) -> i64 {
    records(&host.log, session)[0].0 as i64
}

/// The lines of the answer to `history`: number and text.
fn page(conn: &mut Conn, session: &str, before: i64, limit: i64) -> (Vec<(i64, String)>, i64) {
    let said = conn.ok(json!({"op": "history", "session": session, "before": before, "limit": limit}));
    let line = |l: &Value| (l[0].as_i64().unwrap(), l[1].as_str().unwrap().to_string());
    (said["lines"].as_array().unwrap().iter().map(line).collect(), said["oldest"].as_i64().unwrap())
}

fn stamps(conn: &mut Conn, session: &str, from: i64, until: i64) -> Vec<[i64; 2]> {
    let said = conn.ok(json!({"op": "stamps", "session": session, "from": from, "until": until}));
    assert!(said["from"] == from && said["until"] == until, "{said}");
    serde_json::from_value(said["stamps"].clone()).unwrap()
}

#[test]
fn the_pages_above_go_down_to_the_first_word_and_then_the_host_says_that_nothing_is_above() {
    let folder = Folder::new();
    let (host, mut conn, sid, ..) = opened(&folder);
    let first = first_of(&host, &sid);
    let tail = lines(&host.log, &sid);
    assert!(tail.iter().any(|l| l == ">> question 39") && !tail.iter().any(|l| l == ">> question 31"), "{tail:?}");
    let (near, oldest) = page(&mut conn, &sid, first + 3, 2);
    assert!(near.iter().map(|l| l.0).eq([first + 1, first + 2]) && oldest == first - 1, "the record answers and says that there is more: {near:?} {oldest}");

    // what the window does: ask for what is above its first line until that is the oldest
    let (mut above, mut front, mut pages) = (Vec::new(), first, 0);
    loop {
        let (lines, oldest) = page(&mut conn, &sid, front, 100);
        pages += 1;
        assert!(pages < 40 && lines.iter().all(|l| l.0 < front), "a page ends where the one under it begins");
        let top = lines.first().map(|l| l.0);
        above.splice(0..0, lines);
        match top {
            Some(top) if top > oldest => front = top,
            _ => break,
        }
    }
    assert!((2..=9).contains(&pages), "{pages}");
    assert!(above.is_sorted_by(|a, b| a.0 < b.0) && above.last().unwrap().0 < 0, "in the order of the conversation, below every line of a record");
    let text: Vec<_> = above.iter().map(|l| l.1.as_str()).collect();
    let asked: Vec<i64> = text.iter().filter_map(|l| l.split(">> question ").nth(1)?.trim().parse().ok()).collect();
    assert_eq!(asked, (0..32).collect::<Vec<_>>(), "what the end does not hold, once each");
    let all = text.join("\n");
    assert!((0..32).all(|n| all.contains(&format!("shown {n}")) && all.contains(&format!("answer {n}"))));
    assert!(!["plain ", "TOOL-OUTPUT", "THINKING-NEVER-SAID"].iter().any(|never| all.contains(never)));
    let top = above[0].0;
    assert_eq!(page(&mut conn, &sid, top, 100), (vec![], top));
}

#[test]
fn a_line_from_the_store_has_the_time_the_store_holds() {
    let folder = Folder::new();
    let (host, mut conn, sid, ..) = opened(&folder);
    let first = first_of(&host, &sid);
    let (lines, _) = page(&mut conn, &sid, first, 100);
    let cursor = kept(&host, &sid);
    assert_eq!(cursor, 5 * 32 + 2, "the end begins with the words of the person in turn 32");
    let newest = seq(5 * 31 + 4, cursor);
    assert!(lines.last().unwrap().0 == newest && (-48..0).contains(&newest), "{newest}");
    let at = |n: i64, after: i64| BASE as i64 + 14 * n + after;
    let turns = 32 - lines.len() as i64 / 3..32;
    let want: Vec<_> = turns.flat_map(|n| [2, 3, 4].map(|step| [seq(5 * n + step, cursor), at(n, step + 2)])).collect();
    let whole = stamps(&mut conn, &sid, lines[0].0, first);
    assert_eq!(whole[..want.len()], want);
    let answer = seq(5 * 31 + 3, cursor);
    assert_eq!(stamps(&mut conn, &sid, answer + 1, newest), [[answer, at(31, 5)]], "a range that begins inside a saying has the time of the saying");
    let across = stamps(&mut conn, &sid, newest, first + 2);
    assert!(across[0] == [newest, at(31, 6)] && across.iter().any(|run| run[0] >= first), "those of the store and of the record: {across:?}");
}

#[test]
fn a_store_being_written_and_a_wild_number_break_nothing_and_below_zero_there_is_only_a_store() {
    let folder = Folder::new();
    let (host, mut conn, sid, _, store) = opened(&folder);
    let first = first_of(&host, &sid);
    let log = put_no_log(&store);
    assert_eq!(page(&mut conn, &sid, first, 100), (vec![], first), "not read while the program writes it, and the window asks no more");
    std::fs::remove_file(log).unwrap();
    for wild in [-1, -(1 << 62), i64::MIN, 1 << 62] {
        page(&mut conn, &sid, wild, 5);
    }
    let (plain, _) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work2")}));
    let (lines, oldest) = page(&mut conn, &plain, 0, 100);
    assert!(lines.is_empty() && oldest >= 0);
    let stamps = |from: i64, until: i64| json!({"op": "stamps", "session": plain, "from": from, "until": until});
    let below = json!({"op": "history", "session": plain, "before": -1, "limit": 5});
    for request in [below, stamps(-50, 5), stamps(0, -1)] {
        assert_eq!(conn.refused(request.clone()), "bad_request", "{request}");
    }
    conn.ok(stamps(0, 5));
    page(&mut conn, &plain, 0, 5);
}

#[test]
fn where_the_end_began_is_kept_for_the_owner_alone_and_goes_with_the_session() {
    let folder = Folder::new();
    let (host, mut conn, sid, generation, _) = opened(&folder);
    let file = keeper(&host, &sid);
    assert!(kept(&host, &sid) > 0 && file.metadata().unwrap().permissions().mode() & 0o777 == 0o600);
    conn.ok(json!({"op": "session.purge", "session": sid, "generation": generation}));
    assert!(!file.exists());
}

#[test]
fn a_new_host_removes_what_was_kept_of_sessions_it_does_not_know_and_nothing_else() {
    let folder = Folder::new();
    let (mut first, _, sid, ..) = opened(&folder);
    wait_until(|| registered(&folder, &sid).is_some());
    let file = keeper(&first, &sid);
    assert!(file.is_file());
    first.stop();
    let (stray, half, foreign) = (file.with_file_name("zzzzzzzz.agybefore"), file.with_file_name("yyyyyyyy.agybefore.tmp"), file.with_file_name("notes.txt"));
    std::fs::write(&stray, "7").unwrap();
    std::fs::write(&half, "7").unwrap();
    std::fs::write(&foreign, "mine").unwrap();
    let host = agy_host(&folder);
    wait_until(|| !stray.exists() && !half.exists());
    assert_eq!(std::fs::read_to_string(&foreign).unwrap(), "mine");
    assert!(kept(&host, &sid) > 0);
}
