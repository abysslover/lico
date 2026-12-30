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
