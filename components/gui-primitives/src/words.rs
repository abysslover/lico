//! M33-P04: what the window says instead of a code of the host. The host answers a request it does not carry out with one word (`folder_missing`), which is for programs; a person reads the words of this
//! table. A place that knows more about what was asked has a better sentence of its own and comes here for every other code.

/// The words for a code, without a capital and without a full stop, to stand after a colon. `None`: the table does not have it.
pub fn known(code: &str) -> Option<&'static str> {
    Some(match code {
        // the host and this window
        "host_unreachable" => "Lico's background program did not answer",
        "host_timeout" => "Lico's background program did not answer in time",
        "bad_request" => "Lico could not carry that out as it was asked",
        "unknown_op" | "version_unsupported" | "build_changed" => "this window and Lico's background program are of different versions; close the window and open it again",
        "stopping" => "Lico's background program is just being closed; try again in a moment",
        "busy" => "it is busy just now; try again in a moment",
        "queue_full" => "too many messages wait there already; try again in a moment",
        "settings_failed" | "board_failed" | "not_saved" => "Lico could not read or write its own files; the disk may be full",
        "too_large" => "it is too large",
        "unknown" | "refused" | "failed" | "error" => "no reason was given",
        "timeout" => "it took too long",
        "cancelled" => "it was stopped",
        // sessions and conversations
        "unknown_session" | "unknown_view" => "that conversation is not open any more",
        "stale_generation" | "generation_mismatch" => "the conversation was started again meanwhile; try again",
        "session_exited" => "that conversation has ended",
        "session_disconnected" => "that conversation is closed; Ctrl+R in it brings it back",
        "read_only" | "held" => "another program has that conversation open; close it there first",
        "no_conversation_yet" => "nothing was said in that conversation yet",
        "archived" => "that conversation is in the archive; take it out first",
        "chat_running_elsewhere" => "that conversation is open in another terminal",
        "send_limit" => "too many conversations that agents made are open; close one first",
        "option_unavailable" => "that is not possible here",
        "not_shortened" => "the conversation could not be shortened, and goes on as it was",
        "unknown_request" | "unknown_approval" => "that question does not wait any more",
        "expired" => "the time for an answer has run out",
        "unknown_call" => "that talk between two agents is gone",
        "attachment_unsupported" => "that conversation cannot take pictures",
        "attachment_too_large" => "the picture is too large",
        "attachment_gone" => "the picture is not there any more; paste it again",
        "bad_image" => "that is not a picture that can be used",
        // the record of a conversation
        "record_not_found" => "the text of that conversation was not found",
        "record_ambiguous" => "there is more than one conversation with that number",
        "record_format" | "unknown_record_version" => "that conversation was written by a version of the program that Lico does not know",
        "record_compressed" => "that conversation is packed in a way that Lico cannot read",
        "record_unreadable" | "record_refused" => "the text of that conversation cannot be read",
        "record_held" => "another Lico has that conversation open",
        "archive_unreadable" | "archive_unwritable" => "the list of archived conversations cannot be read or written",
        // accounts
        "unknown_account" => "that account is not there any more",
        "credential_store_unavailable" => "the password store of this computer does not answer; unlock it and try again",
        "login_unavailable" => "the program for signing in could not be started",
        "no_login" | "no_code_expected" => "no sign-in is waiting for a code",
        "native_off" => "using the login of this computer is turned off in the settings",
        "authentication_failed" => "sign in again",
        "oauth_org_not_allowed" => "your organization does not allow it",
        "account_on_hold" => "the account is on hold",
        "billing_error" => "there is a problem with the payment",
        "rate_limit" => "the usage limit is reached",
        "account_removed" => "the account was removed",
        // folders and files
        "folder_missing" => "that folder is not there any more",
        "folder_not_absolute" => "that is not the full path of a folder",
        "folder_not_directory" => "that is a file, not a folder",
        "folder_unreadable" => "you have no permission to open that folder",
        "folder_not_answering" => "that folder does not answer; its disk or network is not connected now",
        "folder_protected" => "Lico keeps its own files there",
        "file_missing" => "that file is not there any more",
        "file_not_regular" => "that is not an ordinary file",
        "file_unreadable" => "that file cannot be read",
        "worktree_needs_folder" => "choose a folder first",
        "not_git_repo" => "that folder is not a git repository",
        "invalid_branch" => "git does not accept that branch name",
        "branch_exists" => "there is a branch of that name already",
        "worktree_failed" => "git could not make the separate working folder",
        "worktree_dirty" => "the separate working folder has changes that are not committed",
        // other computers
        "ssh_unreachable" => "that computer cannot be reached now",
        "remote_unsupported" => "that computer cannot run the small program Lico needs there (Linux on Intel, AMD or ARM)",
        "remote_timeout" => "that computer did not answer in time",
        "remote_output_too_large" => "that computer sent more than Lico reads",
        "remote_failed" => "it did not work on that computer",
        "remote_full" => "that computer has no room left on its disk",
        // Bots & projects
        "unknown_bot" => "that Bot is not there any more",
        "bot_exists" => "that folder has a Bot already",
        "bot_pinned" => "that is a pinned Bot; unpin it first",
        "not_in_folder" => "that conversation was not held in the folder of this Bot",
        "project_exists" => "that folder already has another project",
        // screens, terminals and the browser
        "xvfb_unavailable" => "the program for a separate screen (Xvfb) is not installed",
        "no_display" => "there is no screen to use",
        "tab_limit" => "too many tabs are open; close one first",
        "unknown_tab" => "that tab is closed",
        "shell_missing" => "no program for a terminal was found",
        "terminal_ended" => "the program in that terminal has ended",
        "no_window" => "no window of Lico is open",
        "no_page" => "no closed tab to reopen",
        "exists" => "there is a file of that name already",
        "write_failed" => "the file could not be written",
        "address_empty" => "type an address or words to search",
        "address_too_long" => "that address is too long",
        "address_scheme" => "only http and https addresses load",
        "address_credentials" => "an address with a user name or password is not opened",
        "address_invalid" => "that is not an address",
        "search_setting" => "the address for searches in the settings of the browser is not an https address with one %s",
        "spawn_failed" | "pty_failed" => "the program could not be started",
        "engine_failed" | "engine_fence" => "the browser could not start",
        "engine_unsafe" | "engine_not_pinned" | "engine_unreadable" | "engine_setting" => "the browser's own files are not as they should be, so it is not started",
        "proc_unreadable" => "this computer does not show its running programs",
        "os_unknown" => "that computer has a system that Lico does not know",
        _ => return None,
    })
}

/// The words for a code; one that the table does not have stands in brackets, so that it can be told to somebody who helps.
pub fn clause(code: &str) -> String {
    known(code).map_or_else(|| format!("something went wrong ({code})"), str::to_string)
}

/// `clause` as a sentence of its own.
pub fn sentence(code: &str) -> String {
    let words = clause(code);
    let mut rest = words.chars();
    let first = rest.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("{first}{}.", rest.as_str())
}

/// A line that ends in `: code` with the words in place of the code; any other line as it is.
pub fn tail(line: &str) -> String {
    match line.rsplit_once(": ").and_then(|(head, code)| known(code).map(|words| (head, words))) {
        Some((head, words)) => format!("{head}: {words}"),
        None => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_said_in_words_and_one_that_is_not_known_can_still_be_told() {
        assert_eq!(clause("folder_missing"), "that folder is not there any more");
        assert_eq!(sentence("folder_missing"), "That folder is not there any more.");
        assert_eq!(sentence("some_new_code"), "Something went wrong (some_new_code).");
        assert_eq!(tail("the engine could not be started: engine_failed"), "the engine could not be started: the browser could not start");
        assert_eq!((tail("it stopped: by itself"), tail("stopped")), ("it stopped: by itself".into(), "stopped".into()));
    }
}
