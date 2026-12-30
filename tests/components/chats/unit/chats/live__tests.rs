use super::*;

fn item(session: &str, folder: &str, written: i64) -> ChatItem {
    ChatItem {
        provider: "claude".into(),
        provider_session: session.into(),
        account: Some("a1".into()),
        account_label: None,
        ssh_host: None,
        cwd: Some(folder.into()),
        global: false,
        title: session.into(),
        updated_at: written as u64,
        open_session: None,
        open_state: None,
        file: None,
        turns: None,
        recorded: true,
        live: None,
        subagents: 0,
        deleted: false,
    }
}

fn proc(cwd: Option<&str>, args: &[&str], start: Option<i64>) -> Proc {
    Proc { provider: "claude".into(), pid: 0, cwd: cwd.map(str::to_string), args: args.iter().map(|a| a.to_string()).collect(), start, ticks: 0 }
}

fn record(session: &str, pid: u32, at: At) -> Record {
    Record { session: session.into(), pid, at }
}

/// Everything was read whole and the transcript is kept here.
fn seen<'a>(procs: &'a [Proc], records: &'a [Record]) -> View<'a> {
    View { procs, records, sure: true }
}

const NOW: i64 = 1_000_000;

#[test]
fn a_chat_is_live_by_a_process_that_names_it_or_by_a_process_in_its_folder_since_before_its_last_write() {
    assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&[], &[])), None);
    let by_id = [proc(Some("/elsewhere"), &["claude", "--resume", "c1"], Some(NOW - 100))];
    assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&by_id, &[])), Some(PROCESS_HAS_SESSION));
    assert_eq!(judge(&item("c2", "/w", NOW - 3600), NOW, &seen(&by_id, &[])), None, "it names another chat");
    let joined = [proc(Some("/elsewhere"), &["claude", "--resume=c1"], None)];
    assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&joined, &[])), Some(PROCESS_HAS_SESSION));
    let in_folder = [proc(Some("/w/"), &["claude"], Some(NOW - 600))];
    assert_eq!(judge(&item("c1", "/w", NOW - 300), NOW, &seen(&in_folder, &[])), Some(PROCESS_IN_FOLDER), "written after the process started");
    assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&in_folder, &[])), None, "a closed chat older than the process is free");
    assert_eq!(judge(&item("c1", "/other", NOW - 300), NOW, &seen(&in_folder, &[])), None, "another folder");
}

#[test]
fn a_chat_written_a_moment_ago_is_free_at_once_when_no_program_can_be_its_writer_and_refused_while_one_can() {
    let fresh = item("c1", "/w", NOW - 5);
    assert_eq!(judge(&fresh, NOW, &seen(&[], &[])), None, "its writer has ended: no wait");
    let elsewhere = [proc(Some("/elsewhere"), &["claude"], Some(NOW - 600))];
    assert_eq!(judge(&fresh, NOW, &seen(&elsewhere, &[])), None, "a process of another folder is not its writer");
    let started_after = [proc(Some("/w"), &["claude", "-c"], Some(NOW - 2))];
    assert_eq!(judge(&fresh, NOW, &seen(&started_after, &[])), Some(PROCESS_IN_FOLDER), "a process of its folder, whenever it started");
    assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&started_after, &[])), None, "and an old chat is free of a process that started later");
    assert_eq!(judge(&fresh, NOW, &View { sure: false, ..seen(&[], &[]) }), Some(RECENT_WRITE), "something could not be read");
    let unreadable = [proc(None, &["claude"], Some(NOW - 600))];
    assert_eq!(judge(&fresh, NOW, &seen(&unreadable, &[])), Some(RECENT_WRITE), "a process whose folder cannot be read");
    assert_eq!(judge(&fresh, NOW, &seen(&[proc(Some("/elsewhere"), &[], None)], &[])), Some(RECENT_WRITE), "a process whose command line cannot be read");
    assert_eq!(judge(&item("c1", "/w", NOW - 300), NOW, &seen(&unreadable, &[])), None, "what cannot be read never makes an older chat live");
    let mut nowhere = item("c1", "/w", NOW - 5);
    nowhere.cwd = None;
    assert_eq!(judge(&nowhere, NOW, &seen(&[], &[])), Some(RECENT_WRITE), "its folder is not known");
    let other = ChatItem { provider: "another".into(), ..item("c1", "/w", NOW - 5) };
    assert_eq!(judge(&other, NOW, &seen(&[], &[])), Some(RECENT_WRITE), "a program whose processes are not looked at");
}

#[test]
fn an_agy_process_holds_the_conversation_it_was_started_on_or_any_of_its_folder_when_it_names_none() {
    let agy = |args: &[&str], start| [Proc { provider: "agy".into(), ..proc(Some("/w"), args, Some(start)) }];
    let chat = |session: &str, written| ChatItem { provider: "agy".into(), ..item(session, "/w", written) };
    let quiet = chat("c1", NOW - 3600);
    assert_eq!(judge(&quiet, NOW, &seen(&agy(&["agy"], NOW - 7200), &[])), Some(PROCESS_IN_FOLDER), "a terminal of its folder that names no conversation and was there at its last write: it may be the writer, however long it is quiet");
    assert_eq!(judge(&quiet, NOW, &seen(&agy(&["agy"], NOW - 60), &[])), None, "a terminal started after its last write holds a newer one");
    for named in [&["agy", "--conversation", "c1"][..], &["agy", "--conversation=c1"], &["agy", "-r", "c1"]] {
        assert_eq!(judge(&quiet, NOW, &seen(&agy(named, NOW - 60), &[])), Some(PROCESS_HAS_SESSION), "{named:?}");
    }
    assert_eq!(judge(&quiet, NOW, &seen(&agy(&["agy", "--resume", "c2"], NOW - 7200), &[])), None, "a terminal that was started on another conversation holds that one");
    assert_eq!(judge(&chat("c1", NOW - 5), NOW, &seen(&[], &[])), None, "the program is looked at, so a chat it ended a moment ago is free at once");
    let words = |args: &[&str]| args.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    assert!(a_writer("agy", &words(&["agy", "acp"])) && a_writer("claude", &words(&["claude", "serve"])) && !a_writer("agy", &words(&["agy", "x", "serve"])), "the shared server of agy is no terminal");
}

#[test]
fn the_programs_own_record_names_the_chat_a_process_holds_and_frees_the_others_of_its_folder() {
    let mut in_folder = [proc(Some("/w"), &["claude"], Some(NOW - 600))];
    in_folder[0].pid = 41;
    let holds = [record("c1", 41, At::Runs)];
    assert_eq!(judge(&item("c1", "/elsewhere", NOW - 3600), NOW, &seen(&[], &holds)), Some(PROCESS_HAS_SESSION), "named by the record of a running process");
    assert_eq!(judge(&item("c2", "/w", NOW - 5), NOW, &seen(&in_folder, &holds)), None, "the process of its folder holds another conversation");
    assert_eq!(judge(&item("c2", "/w", NOW - 300), NOW, &seen(&in_folder, &holds)), None);
    let of_another = [record("c1", 42, At::Runs)];
    assert_eq!(judge(&item("c2", "/w", NOW - 5), NOW, &seen(&in_folder, &of_another)), Some(PROCESS_IN_FOLDER), "a record of another process says nothing of this one");
    let left_behind = [record("c1", 41, At::Ended)];
    assert_eq!(judge(&item("c1", "/w", NOW - 5), NOW, &seen(&[], &left_behind)), None, "the record of a process that has ended holds nothing");
    assert_eq!(judge(&item("c2", "/w", NOW - 5), NOW, &seen(&in_folder, &left_behind)), Some(PROCESS_IN_FOLDER), "and frees nothing");
    let far = [record("c1", 0, At::Elsewhere)];
    assert_eq!(judge(&item("c1", "/w", NOW - 5), NOW, &seen(&[], &far)), Some(RECENT_WRITE), "held where it cannot be seen: the write still refuses");
    assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&[], &far)), None, "and an old record of elsewhere does not hold it for ever");
    assert_eq!(judge(&item("c2", "/w", NOW - 5), NOW, &seen(&[], &far)), None, "it names another chat");
}

#[test]
fn a_chat_of_ours_or_a_remote_one_is_never_judged_and_the_other_provider_says_nothing() {
    let mut ours = item("c1", "/w", NOW - 5);
    ours.open_session = Some("s1".into());
    assert_eq!(judge(&ours, NOW, &View { sure: false, ..seen(&[], &[]) }), None);
    let mut remote = item("c1", "/w", NOW - 5);
    remote.ssh_host = Some("gpu".into());
    assert_eq!(judge(&remote, NOW, &View { sure: false, ..seen(&[], &[]) }), None);
    let codex = [Proc { provider: "codex".into(), ..proc(Some("/w"), &[], None) }];
    assert_eq!(judge(&item("c1", "/w", NOW - 300), NOW, &seen(&codex, &[])), None, "a process of the other provider says nothing");
    assert_eq!(judge(&item("c1", "/w", NOW - 5), NOW, &seen(&codex, &[])), None, "not even one that cannot be read");
    let unknown_start = [proc(Some("/w"), &["claude"], None)];
    assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&unknown_start, &[])), Some(PROCESS_IN_FOLDER), "start unknown: the cautious side");
}

#[test]
fn the_stat_line_is_read_from_the_last_parenthesis() {
    let (parent, _) = stat_of(std::process::id()).expect("own stat");
    assert!(parent >= 1);
}

#[test]
fn a_program_that_is_ending_is_not_one_whose_folder_cannot_be_read() {
    let line = |state: &str, flags: u64| format!("77 (my (odd) claude) {state} 12 77 77 0 -1 {flags} 0 0 0 0 0 0 0 0 20 0 1 0 5150 0 0");
    assert_eq!(stat_line(&line("S", 0x40_0000)), Some((12, 5150, false)));
    assert_eq!(stat_line(&line("R", 0x40_0004)), Some((12, 5150, true)), "it gives back its memory");
    assert_eq!(stat_line(&line("Z", 0x40_0004)), None, "it only waits to be collected");
    assert_eq!(stat_line("77 (claude) S 12"), None, "a line that is cut");
    assert!(stat_of(std::process::id()).is_some(), "this test runs");
}
