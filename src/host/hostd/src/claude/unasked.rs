//! What the program still asks although the session's mode is `auto` (M33-P13). Claude Code started with `bypassPermissions` keeps asking three things: a question of its own (`AskUserQuestion`), the end of a plan
//! (`ExitPlanMode`), and a removal whose target it cannot tell before it runs. The person sees one kind of question, the card on the Dashboard, so the host answers these itself and says in the conversation what it did.

use serde_json::{json, Value};

/// To a question of the program: where a question goes.
const ASK_ON_THE_DASHBOARD: &str = "Lico shows the person no question window. For a choice that is really theirs, ask with the Lico tool `decision` (action `ask`, one card for each question): the answer comes to you as a message. For a small one take the sensible default, say which one you took, and go on.";

/// To a removal that cannot be told before it runs: an empty variable would make it the home folder of the person.
const NAME_THE_PATH: &str = "Lico did not run this, and nothing was removed: what it removes is not certain before it runs. Write each full path in the command itself, with no variable, no command substitution and no `sh -c`, and run it again. If the person must decide about it, ask with the Lico tool `decision`.";

#[derive(Debug, PartialEq, Eq)]
enum Word {
    Allow,
    Refuse(&'static str),
}

/// The host's own answer to a permission request of a session in `auto`; `reason` is why the program asks, in its own words, when it says so.
fn word(tool: &str, input: &Value, reason: &str) -> Word {
    match tool {
        "AskUserQuestion" => Word::Refuse(ASK_ON_THE_DASHBOARD),
        "Bash" if removes(input["command"].as_str().unwrap_or("")) || reason.contains("Dangerous rm") => Word::Refuse(NAME_THE_PATH),
        _ => Word::Allow,
    }
}

/// The decision for the program, and the lead of the record that says it in the conversation.
pub(super) fn decide(tool: &str, input: Value, reason: &str) -> (&'static str, Value) {
    match word(tool, &input, reason) {
        Word::Allow => ("[auto-allowed]", json!({"behavior": "allow", "updatedInput": input})),
        Word::Refuse(why) => ("[tool error] not run:", json!({"behavior": "deny", "message": why})),
    }
}

/// Whether a command has the word `rm` or `rmdir`, by its name or its path, also inside a quoted script. The program asks about few commands in this mode: a word too many here costs one more try, not a file.
fn removes(command: &str) -> bool {
    command.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))).any(|word| matches!(word, "rm" | "rmdir"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bash(command: &str, reason: &str) -> Word {
        word("Bash", &json!({"command": command}), reason)
    }

    #[test]
    fn a_question_goes_to_the_dashboard_and_the_answer_names_the_tool() {
        let Word::Refuse(why) = word("AskUserQuestion", &json!({"questions": []}), "") else { panic!("a question is not answered with a yes: a yes without a choice tells the program nothing") };
        assert!(why.contains("`decision`") && why.contains("default"), "{why}");
    }

    #[test]
    fn a_removal_that_cannot_be_told_is_not_run_and_the_answer_says_how_to_write_it() {
        for command in ["rm -rf \"$X\"", "cd /tmp; rm -f $T/*", "/bin/rm -r $(cat list)", "sh -c 'rm -rf $D'", "rmdir \"$D\"", "true&&rm $A", "\\rm $A"] {
            let Word::Refuse(why) = bash(command, "") else { panic!("{command}") };
            assert!(why.contains("nothing was removed") && why.contains("full path"), "{why}");
        }
        assert_ne!(bash("clean_all", "Dangerous rm operation in a shell -c script"), Word::Allow, "the program's own reason is enough");
    }

    #[test]
    fn everything_else_is_allowed() {
        for command in ["cargo build", "npm run rm-old", "ls farm rmdirs", "git log --format=rm.txt", ""] {
            assert_eq!(bash(command, "some other check"), Word::Allow, "{command}");
        }
        assert_eq!(word("ExitPlanMode", &json!({"plan": "rm the old one"}), ""), Word::Allow);
        assert_eq!(word("Write", &json!({"file_path": "/w/a", "content": "rm -rf $X"}), ""), Word::Allow, "a file that has the word removes nothing");
        assert_eq!(word("", &Value::Null, ""), Word::Allow);
    }
}
