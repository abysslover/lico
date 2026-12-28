//! A card of Chats shows what the person said, and not what a program wrote in their place.

use lico_stage::accounts::account;
use lico_stage::{seeds, Folder};
use serde_json::{json, Value};

use crate::talks::common::{card, chats, chats_host, home_of, path, place};

const AGY: &str = "11111111-aaaa-4bbb-8ccc-000000000001";
const WAKE_UP: &str = "You have 1 orchestration message. Run `orca orchestration check --terminal term_1`.";
/// A slash command as Claude keeps it, and what it printed.
const COMMAND: &str = "<command-name>/model</command-name>\n            <command-message>model</command-message>\n            <command-args></command-args>";
const OUTPUT: &str = "<local-command-stdout>Kept model as `Sonnet`</local-command-stdout>";
const WITH_WORDS: &str = "<command-message>orchestration</command-message>\n<command-name>/orchestration</command-name>\n<command-args>fix the bug</command-args>";

#[test]
fn a_command_its_output_and_the_wake_up_of_another_program_are_no_title_and_no_turn() {
    let folder = Folder::new();
    let project = place(&folder, "proj-alpha");
    let run = chats_host(&folder, vec![]);
    let mut conn = run.conn();
    let claude = account(&mut conn, "claude", "LocalClaude");
    let home = home_of(&folder, &claude, "claude");
    let at = 1_760_000_000;
    // (the number, what the person said before the answer, the title and the turns of its card)
    let chat: [(&str, &[&str], bool, &str, u32); 5] = [
        ("cl-cmd", &[COMMAND, OUTPUT, "plan the release"], true, "plan the release", 2),
        ("cl-bare", &[COMMAND, OUTPUT, WAKE_UP], false, "claude (cl-bare)", 0),
        ("cl-words", &[WITH_WORDS, "second thing"], true, "second thing", 3), // a command with words is a turn, never a title
        ("cl-wake", &[WAKE_UP, "the real question"], true, "the real question", 2),
        ("cl-plain", &["You have 3 apples"], true, "You have 3 apples", 2), // it only begins alike
    ];
    for (n, (id, said, answered, ..)) in chat.iter().enumerate() {
        let mut record: Vec<Value> = said.iter().map(|words| seeds::claude_said(path(&project), "user", words)).collect();
        if *answered {
            record.push(seeds::claude_said(path(&project), "assistant", "ok"));
        }
        // only the first line names the folder
        record[1..].iter_mut().for_each(|line| drop(line.as_object_mut().unwrap().remove("cwd")));
        seeds::record(&seeds::claude_place(&home, "proj-alpha", id), &record, at + 10 * n as u64);
    }
    let prompt = |words: &str, second: u64| seeds::agy_prompt(words, (at + second) * 1000, "/work/one", Some(AGY));
    seeds::agy_history(&folder.join("home"), &[prompt(WAKE_UP, 60), prompt("the real agy question", 61)]);

    let all = chats(&mut conn, json!({"all": true, "agy": true}));
    for (id, _, _, title, turns) in chat {
        assert_eq!((&card(&all, id)["title"], &card(&all, id)["turns"]), (&json!(title), &json!(turns)), "{id}");
    }
    assert_eq!(card(&all, AGY)["title"], "the real agy question");
    let whole = all.to_string();
    assert!(!whole.contains("<command-name>") && !whole.contains("orchestration message"), "{whole}");
}
