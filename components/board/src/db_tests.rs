//! Tests of the database of a board (M27-P01): how it opens, its mode, its migrations, the append-only rules, and a damaged file. Each test works in a temporary folder of its own.

use super::*;
use lico_os::unix::fs::MetadataExt;
use crate::testing::scratch;

#[test]
fn a_new_database_is_made_owner_only_with_its_folder_and_has_the_version_of_the_program() {
    let dir = scratch();
    let path = dir.join("boards").join("a").join("board.sqlite");
    let conn = db::open(&path).unwrap();
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
    assert_eq!(path.parent().unwrap().metadata().unwrap().mode() & 0o777, 0o700);
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(version, db::schema_version());
    assert_eq!(db::check(&conn).unwrap(), vec!["ok".to_string()]);
}

#[test]
fn a_database_file_with_a_wider_mode_is_narrowed_when_it_is_opened() {
    use lico_os::unix::fs::PermissionsExt;
    let dir = scratch();
    let path = dir.join("board.sqlite");
    drop(Board::open(&path).unwrap());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    drop(Board::open(&path).unwrap());
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
}

#[test]
fn the_files_the_engine_adds_beside_the_database_are_owner_only_too() {
    let dir = scratch();
    let path = dir.join("board.sqlite");
    let mut board = Board::open(&path).unwrap();
    board.card_put(&store::NewCard { id: None, expect_ver: None, title: "t", body: "", options: "[]", asker: "s" }).unwrap();
    for suffix in ["-wal", "-shm"] {
        let side = dir.join(format!("board.sqlite{suffix}"));
        assert!(side.exists(), "{suffix} is there while the board is open");
        assert_eq!(side.metadata().unwrap().mode() & 0o777, 0o600, "{suffix}");
    }
}

#[test]
fn a_database_that_is_opened_again_keeps_what_was_written() {
    let dir = scratch();
    let path = dir.join("board.sqlite");
    {
        let mut board = Board::open(&path).unwrap();
        board.note_put("plan", "first", None).unwrap();
    }
    let board = Board::open(&path).unwrap();
    assert_eq!(board.note_get("plan").unwrap().text, "first");
}

#[test]
fn a_database_made_by_a_newer_program_is_refused_and_left_as_it_is() {
    let dir = scratch();
    let path = dir.join("board.sqlite");
    drop(Board::open(&path).unwrap());
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", db::schema_version() + 1).unwrap();
    drop(conn);
    let before = std::fs::read(&path).unwrap();
    assert_eq!(Board::open(&path).err(), Some(Error::Newer(db::schema_version() + 1)));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn a_file_that_is_not_a_database_is_damaged_and_is_not_replaced_by_an_empty_board() {
    let dir = scratch();
    let path = dir.join("board.sqlite");
    std::fs::write(&path, b"this is not a database, it is only text that is long enough to be read as a page header").unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(Board::open(&path).err(), Some(Error::Damaged(_))));
    assert_eq!(std::fs::read(&path).unwrap(), before, "the file is untouched");
}

#[test]
fn a_damaged_database_is_set_aside_with_its_side_files_only_when_asked_and_a_new_one_opens() {
    let dir = scratch();
    let path = dir.join("board.sqlite");
    std::fs::write(&path, vec![7u8; 4096]).unwrap();
    std::fs::write(dir.join("board.sqlite-wal"), b"w").unwrap();
    let aside = db::set_aside(&path, 42).unwrap();
    assert!(aside.ends_with("board.sqlite.damaged-42") && aside.exists());
    assert!(dir.join("board.sqlite.damaged-42-wal").exists());
    assert!(!path.exists());
    assert_eq!(Board::open(&path).unwrap().counts().unwrap().cards, 0);
}

#[test]
fn an_answer_and_an_event_can_be_neither_changed_nor_removed_even_by_a_statement_of_the_engine() {
    let dir = scratch();
    let path = dir.join("board.sqlite");
    let mut board = Board::open(&path).unwrap();
    let card = board.card_put(&store::NewCard { id: None, expect_ver: None, title: "Which?", body: "", options: "[]", asker: "s" }).unwrap();
    board.answer(card.id, "other", "yes", "window").unwrap();
    board.note_put("k", "text", None).unwrap();
    for sql in ["UPDATE answers SET option = 'B'", "DELETE FROM answers", "UPDATE events SET body = 'x'", "DELETE FROM events", "DELETE FROM cards", "DELETE FROM notes"] {
        let said = board.conn.execute(sql, []).err().map(Error::from);
        assert!(matches!(said, Some(Error::Refused(_))), "{sql}: {said:?}");
    }
    let counts = board.counts().unwrap();
    assert_eq!((counts.cards, counts.answers), (1, 1));
}

#[test]
fn a_killed_writer_leaves_a_database_that_opens_with_nothing_half_written() {
    // a child process makes writes in a loop and is killed; the board opens and every card has its event
    let dir = scratch();
    let path = dir.join("board.sqlite");
    drop(Board::open(&path).unwrap());
    let me = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(me).args(["--exact", "db_tests::the_writer_the_killed_test_starts", "--nocapture", "--ignored"]).env("LICO_BOARD_KILL_PATH", &path).stdout(std::process::Stdio::piped()).spawn().unwrap();
    // killed once it has made progress (not after a fixed time: a loaded machine may start the child late)
    let watcher = Board::open(&path).unwrap();
    let began = std::time::Instant::now();
    while watcher.counts().unwrap().cards < 3 && began.elapsed() < std::time::Duration::from_secs(20) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(watcher);
    child.kill().unwrap();
    child.wait().unwrap();
    let board = Board::open(&path).unwrap();
    assert_eq!(db::check(&board.conn).unwrap(), vec!["ok".to_string()]);
    let counts = board.counts().unwrap();
    let made: i64 = board.conn.query_row("SELECT count(*) FROM events WHERE kind = 'card.made'", [], |r| r.get(0)).unwrap();
    assert!(counts.cards > 0, "the writer made progress before it was killed");
    assert_eq!(counts.cards, made, "a card and its event are one write: {counts:?}");
}

#[test]
#[ignore = "the writer that the test above starts as a process and kills"]
fn the_writer_the_killed_test_starts() {
    let Ok(path) = std::env::var("LICO_BOARD_KILL_PATH") else { return };
    let mut board = Board::open(std::path::Path::new(&path)).unwrap();
    for i in 0.. {
        let _ = board.card_put(&store::NewCard { id: None, expect_ver: None, title: &format!("card {i}"), body: "", options: "[]", asker: "s" });
    }
}

#[test]
fn a_database_made_by_the_first_migration_is_upgraded_with_its_cards_kept_and_still_found_by_search() {
    let dir = scratch();
    let path = dir.join("board.sqlite");
    {
        // the board as P01 left it: only migration 1, one answered card and one open card
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(schema::MIGRATIONS[0]).unwrap();
        conn.execute_batch("INSERT INTO cards(title, body, options, asker, created_at, updated_at) VALUES ('Old question', 'body words', '[\"yes\",\"no\"]', 's1', 1, 1), ('Open one', '', '[]', '', 2, 2);
                            INSERT INTO answers(card, option, note, by, at) VALUES (1, 'yes', 'long ago', 'window', 3);
                            UPDATE cards SET state = 'answered' WHERE id = 1;
                            PRAGMA user_version = 1;")
            .unwrap();
    }
    let mut board = Board::open(&path).unwrap();
    let version: i64 = board.conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(version, db::schema_version(), "the upgrade ran to the last migration");
    let old = board.card_get(1).unwrap();
    assert_eq!((old.title.as_str(), old.state.as_str(), old.recommendation.as_str(), old.req.as_str(), old.replaces), ("Old question", "answered", "", "", 0), "a card of P01 has empty new fields");
    assert_eq!(board.counts().unwrap().answers, 1);
    assert_eq!(board.search("body", 5).unwrap().len(), 1, "the full-text index survived the new columns");
    assert_eq!(board.delivery_get(1).err(), Some(Error::NotFound), "an answer of P01 has no delivery: it was never to be told");
    let (card, _) = board.ask(&cards::Ask { title: "New", options: "[]", asker: "s2", ..cards::Ask::default() }).unwrap();
    assert_eq!(card.id, 3, "ids go on where they were");
    assert_eq!(board.search("New", 5).unwrap().len(), 1, "a card made after the upgrade is searched too");
}

#[test]
fn a_database_of_the_second_migration_is_upgraded_a_stalled_delivery_is_told_and_what_was_told_is_remembered() {
    let dir = scratch();
    let path = dir.join("board.sqlite");
    {
        // the board as P02 left it: two answered cards, one told twice and stalled, one never told; no column of migration 3
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(schema::MIGRATIONS[0]).unwrap();
        conn.execute_batch(schema::MIGRATIONS[1]).unwrap();
        conn.execute_batch(
            "INSERT INTO cards(title, options, asker, created_at, updated_at, state) VALUES ('Told', '[{\"id\":\"A\",\"text\":\"yes\"}]', 's1', 1, 1, 'answered'), ('Never', '[{\"id\":\"A\",\"text\":\"yes\"}]', 's1', 2, 2, 'answered');
             INSERT INTO answers(card, option, note, by, at) VALUES (1, 'A', '', 'window', 3), (2, 'A', '', 'window', 4);
             INSERT INTO deliveries(card, lineage, answered_at, told, last_told_at, first_told_at, state) VALUES (1, 's1', 3, 2, 100, 50, 'stalled'), (2, 's1', 4, 0, 0, 0, 'pending');
             PRAGMA user_version = 2;",
        )
        .unwrap();
    }
    let b = Board::open(&path).unwrap();
    let version: i64 = b.conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(version, db::schema_version(), "the upgrade ran to the last migration");
    let d = b.delivery_get(1).unwrap();
    assert_eq!((d.state.as_str(), d.told, d.told_option.as_str(), d.change_due), ("told", 2, "A", false), "stalled counts as delivered now, and the board remembers what the session was told");
    assert_eq!((b.delivery_get(2).unwrap().told_option.as_str(), b.delivery_get(2).unwrap().state.as_str()), ("", "pending"));
    let a = b.answer_get(1).unwrap();
    assert_eq!((a.rev, a.tell), (1, true), "an old answer is the first and was to be told");
    assert_eq!(b.card_get(1).unwrap().amended_by, "");
    assert_eq!(b.deliveries_live().unwrap().len(), 1, "only the never told one is left for the tick");
}

#[test]
fn cache_size_is_capped_at_512_kib_and_shrink_memory_is_non_blocking_across_16_boards() {
    let dir = scratch();
    let boards = Boards::new(&dir);
    let ids: Vec<String> = (0..16).map(|i| format!("{i:012x}")).collect();
    for (i, id) in ids.iter().enumerate() {
        boards.with(id, |b| {
            let cache: i64 = b.conn.pragma_query_value(None, "cache_size", |r| r.get(0))?;
            assert_eq!(cache, -512);
            b.note_put("k", &format!("v{i}"), None).map(|_| ())
        }).unwrap();
    }
    // Holding one board's mutex must not deadlock shrink_memory().
    let busy = boards.open.lock().unwrap().get(&ids[0]).unwrap().clone();
    let held = busy.lock().unwrap();
    boards.shrink_memory();
    drop(held);
    boards.shrink_memory();
    for (i, id) in ids.iter().enumerate() {
        let got = boards.with(id, |b| Ok(b.note_get("k")?.text)).unwrap();
        assert_eq!(got, format!("v{i}"));
    }
}
