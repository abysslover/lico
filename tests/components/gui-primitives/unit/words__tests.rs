use super::*;

#[test]
fn a_code_is_said_in_words_and_one_that_is_not_known_can_still_be_told() {
    assert_eq!(clause("folder_missing"), "that folder is not there any more");
    assert_eq!(sentence("folder_missing"), "That folder is not there any more.");
    assert_eq!(sentence("some_new_code"), "Something went wrong (some_new_code).");
    assert_eq!(tail("the engine could not be started: engine_failed"), "the engine could not be started: the browser could not start");
    assert_eq!((tail("it stopped: by itself"), tail("stopped")), ("it stopped: by itself".into(), "stopped".into()));
}
