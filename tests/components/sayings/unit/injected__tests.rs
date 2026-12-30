use super::*;

#[test]
fn the_wake_up_sentence_is_known_by_its_shape_and_not_by_one_wording() {
    for yes in [
        "You have 1 orchestration message.",
        "You have 12 orchestration messages. Run `orca orchestration check --terminal term_1`.",
        "  \n\tYou have 3 orchestration message. A preview of it follows",
    ] {
        assert!(orchestration_wakeup(yes), "{yes:?}");
    }
    for no in ["", "You have orchestration message", "You have  1 orchestration message", "You have  orchestration message", "You have 1 orchestrations", "you have 1 orchestration message", "Do you have 1 orchestration message?", "You have 1 message", "You have 1"] {
        assert!(!orchestration_wakeup(no), "{no:?}");
    }
}

#[test]
fn a_command_is_the_words_the_person_typed_or_nothing_and_markup_is_nothing() {
    let record = |name: &str, args: &str| format!("<command-message>x</command-message>\n  <command-name>{name}</command-name>\n  <command-args>{args}</command-args>");
    assert_eq!(person_text(&record("/model", "")), None);
    assert_eq!(person_text(&record("/model", "  \n ")), None, "white space is no words");
    assert_eq!(person_text(&record("/orchestration", " fix the bug ")).as_deref(), Some("/orchestration fix the bug"));
    assert_eq!(person_text(&record("model", "opus")).as_deref(), Some("/model opus"), "the name is shown with its slash");
    assert_eq!(person_text("<command-name>/model</command-name>"), None, "a record with no arguments element says nothing");
    assert_eq!(person_text("<command-name></command-name><command-args>x</command-args>"), None, "no name");
    assert_eq!(person_text("<command-name>/x</command-name><command-args>never closed"), None, "a damaged record says nothing");
    for markup in ["<local-command-stdout>Kept</local-command-stdout>", "  <local-command-caveat>x", "<task-notification>x", "<teammate-message id=\"1\">x"] {
        assert_eq!(person_text(markup), None, "{markup}");
    }
    assert_eq!(person_text("You have 1 orchestration message. Run `orca orchestration check`."), None);
    let long = format!("<local-command-stdout>{}", "a line of output\n".repeat(40));
    assert!(written_by_a_program(&long[..60]) && written_by_a_program("  You have 2 orchestration messages") && written_by_a_program("<task-notification>"), "the beginning is enough");
    assert!(!written_by_a_program("<command-name>/orchestration</command-name>") && !written_by_a_program("the output was <local-command-stdout>"), "a command may hold words of the person, and markup later in a text is the person's text");
    for said in ["a question", "  indented words", "You have 3 apples", "about <command-name> in general", "<b>bold</b>", "<task-notifications are fine to discuss"] {
        assert_eq!(person_text(said).as_deref(), Some(said), "{said}: the text is returned as it is, not trimmed");
    }
}

#[test]
fn a_line_that_cannot_title_a_chat_is_a_slash_a_line_of_the_host_markup_or_the_wake_up_sentence() {
    for line in ["/model sonnet", "[from session abc]", "[a long line 5000 characters]", "<command-name>/model</command-name>", "<command-args></command-args>", "<local-command-stdout>x", "<task-notification>x", "<teammate-message id=\"1\">x", "You have 1 orchestration message."] {
        assert!(not_a_title_line(line), "{line}");
    }
    for line in ["the real question", "You have 3 apples", "[a note]", "a / b", "<b>bold</b>"] {
        assert!(!not_a_title_line(line), "{line}");
    }
}
