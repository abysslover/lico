//! The contract of `lico-bots` (M28-P04): the public names the host uses, each named once with its shape, and the invariants a caller leans on, exercised through the public surface only.

use lico_bots::bot_cli;
use lico_bots::bot_memory::{self, Meta, Note, Saved};
use lico_bots::bots::{self, Bot};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn state() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("lico-bots-contract-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn bot(n: u8, dir: &str) -> Bot {
    Bot { id: format!("{n:012x}"), dir: dir.into(), session: format!("s{n:016x}"), program: "claude".into(), created_at: 1, paused: false, origin: None, pinned_at: 1, former: Vec::new() }
}

#[test]
fn the_names_the_host_uses_exist_with_their_shapes() {
    let _: fn(&Path) -> Result<Vec<Bot>, String> = bots::load;
    let _: fn(&Path, &str) -> Option<Bot> = bots::of_session;
    let _: fn(&Path, &str) -> Option<Bot> = bots::of_dir;
    let _: fn(&Path, Bot) -> Result<(), &'static str> = bots::add;
    let _: fn(&Path, &str) -> Result<Bot, &'static str> = bots::remove;
    let _: fn(&Path, &str, &str) -> Result<Bot, &'static str> = bots::set_dir;
    let _: fn(&Path, &str, bool) = bots::set_paused;
    let _: fn(&Path, &[serde_json::Value]) -> Vec<serde_json::Value> = bots::unpinned;
    let _: fn(&Path, &mut serde_json::Value, &str) = bots::annotate;
    let _: fn(&Path, &str, bool) -> Option<String> = bots::note_for;
    let _: fn(&Path, &str, bool, Option<&str>) -> Option<String> = bots::note_for_agy;
    let _: fn(&str) -> bool = bots::valid_text;
    let _: fn(&str) -> Option<&str> = bots::parse_memory_address;
    let _: fn(&str) -> bool = bots::pinning;
    assert_eq!(bots::ID_LEN, 12);
    let _: fn(&Path, &str) -> Option<Meta> = bot_memory::meta;
    let _: fn(&Path, &str, bool) -> Result<Option<Note>, &'static str> = bot_memory::read;
    let _: fn(&Path, &str, &str) -> Result<Saved, &'static str> = bot_memory::write;
    let _: fn(Option<Meta>, u64) -> String = bot_memory::words;
    let _: fn(&str, &[&str], &Path) -> Result<serde_json::Value, &'static str> = bot_cli::request;
    let _: fn(serde_json::Value) = bot_cli::finish;
}

#[test]
fn the_record_is_owner_only_and_a_pin_goes_in_and_out_with_one_bot_for_each_directory() {
    let state = state();
    assert_eq!(bots::load(&state).unwrap(), Vec::new(), "no record yet is no Bot");
    bots::add(&state, bot(1, "/work/a")).unwrap();
    let file = state.join("bots.json");
    assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600);
    assert_eq!(bots::of_dir(&state, "/work/a").unwrap().id, "000000000001");
    assert_eq!(bots::of_session(&state, &bot(1, "").session).unwrap().dir, "/work/a");
    assert!(bots::add(&state, bot(2, "/work/a")).is_err(), "one Bot for each directory");
    assert_eq!(bots::remove(&state, "000000000001").unwrap().dir, "/work/a");
    assert_eq!(bots::load(&state).unwrap(), Vec::new());
}

#[test]
fn a_record_that_cannot_be_read_is_never_replaced_by_an_empty_one() {
    let state = state();
    std::fs::write(state.join("bots.json"), "{ this is not json").unwrap();
    assert!(bots::load(&state).is_err());
    assert!(bots::add(&state, bot(1, "/work/a")).is_err(), "no operation writes over a file it cannot read");
    assert_eq!(std::fs::read_to_string(state.join("bots.json")).unwrap(), "{ this is not json");
}

#[test]
fn an_address_names_twelve_lowercase_hex_digits_and_nothing_else() {
    for good in ["000000000001", "lico://bot/000000000001", "lico://bot/000000000001/memory", "000000000001/memory"] {
        assert_eq!(bots::parse_memory_address(good), Some("000000000001"), "{good:?}");
    }
    for bad in ["", "lico://bot/00000000000G/memory", "000000000001/other", "lico://bot/0000000000011/memory", "lico://bot//memory"] {
        assert_eq!(bots::parse_memory_address(bad), None, "{bad:?}");
    }
}

#[test]
fn a_note_is_written_whole_with_the_one_before_it_and_a_write_of_the_same_text_changes_nothing() {
    let state = state();
    let id = "000000000001";
    assert!(bot_memory::meta(&state, id).is_none());
    let first = bot_memory::write(&state, id, "2026-12-02 decided: x\n").unwrap();
    assert!(first.changed);
    assert_eq!(bot_memory::read(&state, id, false).unwrap().unwrap().text, "2026-12-02 decided: x\n");
    assert!(!bot_memory::write(&state, id, "2026-12-02 decided: x\n").unwrap().changed);
    bot_memory::write(&state, id, "2026-12-03 decided: y\n").unwrap();
    assert_eq!(bot_memory::read(&state, id, true).unwrap().unwrap().text, "2026-12-02 decided: x\n", "the note before it is kept");
    assert!(bot_memory::write(&state, "not-an-id", "x").is_err());
}

#[test]
fn the_request_of_a_command_takes_the_flags_it_knows_and_a_usage_error_is_said() {
    let cwd = Path::new("/work");
    assert_eq!(bot_cli::request("list", &[], cwd).unwrap()["op"], "bot.list");
    assert!(bot_cli::request("list", &["extra"], cwd).is_err());
    assert!(bot_cli::request("nonsense", &[], cwd).is_err());
}
