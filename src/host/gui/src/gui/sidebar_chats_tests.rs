//! Unit tests for `[ Chats ]` sidebar helpers and click-vs-refresh stable card identity (`M34-P11`).

use super::*;
use crate::gui::panel::sendto::tests::fake_host;
use crate::gui::scroll_oracle::app;
use lico_host::handoff::Scratch;

fn card(provider: &str, sid: &str, cwd: &str, global: bool) -> ChatEntry {
    ChatEntry {
        provider: provider.into(),
        provider_session: sid.into(),
        account: Some("a1".into()),
        account_label: Some("Work".into()),
        ssh_host: None,
        cwd: Some(cwd.into()),
        global,
        title: format!("Title {sid}"),
        updated_at: 1_760_000_000,
        open_session: None,
        open_state: None,
        running_elsewhere: false,
        subagents: 0,
        deleted: false,
        archived: false,
    }
}

#[test]
fn the_place_of_an_ssh_hosts_list_is_the_bots_address_the_hosts_home_or_its_folder() {
    assert_eq!((ssh_place(true, "/srv/x").as_str(), ssh_place(false, "").as_str(), ssh_place(false, "/srv/x").as_str()), ("lico://bots", "~", "/srv/x"));
}

#[test]
fn a_card_is_resumed_in_its_folder_and_only_an_agy_conversation_whose_folder_is_gone_or_a_home_chat_asks_for_none() {
    let here = std::env::temp_dir().to_string_lossy().into_owned();
    assert_eq!(resume_folder(&card("agy", "c1", &here, false)), Some(here.clone()), "a folder that is there is the one");
    assert_eq!(resume_folder(&card("agy", "c1", "/no/such/folder/here", false)), None, "agy: the host gives a workspace of its own");
    assert_eq!(resume_folder(&card("claude", "c1", "/no/such/folder/here", false)), Some("/no/such/folder/here".into()), "the others ask for the folder the card knows, and the host refuses a gone one");
    assert_eq!(resume_folder(&card("codex", "c1", &here, true)), None, "a Bots chat has no folder");
}

#[test]
fn a_host_that_does_not_know_the_operation_is_explained_and_other_codes_are_said_in_words() {
    let text = chats_error_text("unknown_op");
    assert!(text.contains("another build") && text.contains("lico host stop"), "{text}");
    assert_eq!(chats_error_text("folder_missing"), "That folder is not there any more.");
}

#[test]
fn a_conversation_that_cannot_be_archived_is_said_in_words() {
    for code in ["busy", "bot_pinned", "unknown_op", "archive_unwritable"] {
        let words = put_away_error(code);
        assert!(words.ends_with('.') && !words.contains(code), "{code}: {words}");
    }
}

#[test]
fn a_local_llm_chat_kept_on_another_computer_is_asked_for_by_its_record_and_that_computer_and_its_refusals_are_said_in_words() {
    let entry = parse_chat_items(&json!({"items": [{"provider": "local", "provider_session": "s-0123456789abcdef", "ssh_host": "far", "cwd": "/srv/x", "title": "t"}]})).remove(0);
    assert_eq!(kept_there_request(&entry), json!({"op": "session.create", "kind": "local", "resume_id": "s-0123456789abcdef", "ssh_host": "far"}), "no server, no model, no mode: the note there says them");
    for code in ["record_not_found", "record_format", "record_held", "record_unreadable", "ssh_unreachable", "remote_unsupported"] {
        let words = chats_error_text(code);
        assert!(words.ends_with('.') && words.len() > 30 && !words.contains(code), "{code}: {words}");
    }
}

#[test]
fn sidebar_chat_click_preserves_clicked_identity_when_list_reorders_between_layout_and_click() {
    let dir = Scratch::new("chat-click-reorder");
    // Expect three calls: folder.list + settings.set (from chats_go_to_folder) + session.create (resume).
    let (socket, host) = fake_host(&dir, vec![json!({"ok": 1, "entries": []}), json!({"ok": 1}), json!({"ok": 1, "session": "s-new", "generation": 1})]);
    let mut a = app(1.0, false);
    a.socket = socket;
    let first = card("claude", "cl-wanted", "/work/wanted", false);
    let second = card("claude", "cl-other", "/work/other", false);
    let third = card("claude", "cl-jumped", "/work/jumped", false);

    // Frame N layout binds rect 0 -> cl-wanted, rect 1 -> cl-other.
    a.ui.sidebar.chats.items = vec![first.clone(), second.clone()];
    a.ui.controls.target([10.0, 10.0, 200.0, 50.0], Action::SidebarChatEntry(first.key()));
    a.ui.controls.target([10.0, 60.0, 200.0, 100.0], Action::SidebarChatEntry(second.key()));

    // Async refresh arrives before Frame N+1 draw and reorders items so cl-jumped now sits at index 0!
    a.ui.sidebar.chats.items = vec![third, second, first];

    // User clicks at (50, 25), where Frame N visually drew cl-wanted.
    let hit = a.ui.controls.hit_at(50.0, 25.0).expect("hit rect 0");
    assert!(a.sidebar_click(&hit));

    let asked = host.join().unwrap();
    let create = asked.iter().find(|r| r["op"] == "session.create").unwrap_or_else(|| panic!("expected session.create in {asked:?}"));
    assert_eq!(create["resume_id"], json!("cl-wanted"), "must open the clicked chat, never cl-jumped that shifted into index 0");
    assert_eq!(create["via"], json!("gui:card"), "card clicks tag telemetry as gui:card");
}

#[test]
fn sidebar_chat_click_is_safely_ignored_when_clicked_chat_disappears_from_refreshed_list() {
    let mut a = app(1.0, false);
    a.socket = "/nonexistent/must-not-connect.sock".into();
    let old = card("claude", "cl-evicted", "/work/old", false);
    let replacement = card("claude", "cl-replacement", "/work/new", false);

    // Frame N layout binds rect 0 -> cl-evicted.
    a.ui.sidebar.chats.items = vec![old.clone()];
    a.ui.controls.target([10.0, 10.0, 200.0, 50.0], Action::SidebarChatEntry(old.key()));

    // Refresh replaces items completely so cl-evicted is no longer on the page and cl-replacement is at index 0.
    a.ui.sidebar.chats.items = vec![replacement];

    let hit = a.ui.controls.hit_at(50.0, 25.0).expect("hit rect 0");
    assert!(a.sidebar_click(&hit));
    assert!(a.ui.flash.is_none(), "evicted card click must be a safe no-op and never open cl-replacement");
}

#[test]
fn busy_reply_from_put_away_opens_archive_confirmation_and_force_busy_does_not_loop() {
    let dir = Scratch::new("put-away-busy-confirm");
    let (socket, host) = fake_host(
        &dir,
        vec![
            json!({"ok": 0, "error": "busy"}),
            json!({"ok": 1, "provider": "agy", "provider_session": "conv-1", "archived": true}),
        ],
    );
    let mut a = app(1.0, false);
    a.socket = socket;

    // Initial archive without force hits busy -> opens confirmation modal instead of silently flashing.
    a.put_away("agy".into(), "conv-1".into(), "worker-1".into(), true, false);
    let panel = a.ui.panel.as_ref().expect("confirmation modal opened on busy");
    assert_eq!(panel.step, crate::gui::panel::Step::Confirm);
    let ask = panel.ask.as_ref().expect("ask populated");
    assert_eq!(ask.act, crate::gui::panel::confirm::Act::Archive);
    assert_eq!(ask.title, "worker-1");

    // Confirming Y sends session.archive with force=true.
    a.confirm_key('y');
    assert!(a.ui.panel.is_none());
    assert_eq!(a.ui.flash.as_deref(), Some("Archived: a click opens it to be read, and nothing is started."));
    let asked = host.join().unwrap();
    assert_eq!(
        asked,
        vec![
            json!({"op": "session.archive", "provider": "agy", "provider_session": "conv-1", "archived": true}),
            json!({"op": "session.archive", "provider": "agy", "provider_session": "conv-1", "archived": true, "force": true}),
        ]
    );

    // If a forced call still gets busy (e.g. archive limit), show flash instead of looping modal.
    a.on_put_away("agy".into(), "conv-1".into(), "worker-1".into(), true, true, &json!({"ok": 0, "error": "busy"}));
    assert!(a.ui.panel.is_none());
    assert_eq!(a.ui.flash.as_deref(), Some("It is at work now. Archive it when the answer is done."));
}

#[test]
fn archived_item_preserves_second_precision_from_host_json_to_hover_tooltip() {
    let ts: u64 = 1_798_240_663;
    let items = parse_chat_items(&json!({
        "items": [{
            "provider": "claude",
            "provider_session": "c-arch-1",
            "title": "Archived chat",
            "updated_at": ts,
            "archived": true
        }]
    }));
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].updated_at, ts);
    assert!(items[0].archived);
    let a = app(1.0, false);
    let exact = super::chatcard::exact_time_local(ts).unwrap();
    let lines: Vec<String> = a.talk_lines(&items[0]).into_iter().map(|(_, l)| l).collect();
    assert_eq!(lines, ["Archived chat", "Archived: a click opens it to be read", &format!("Last spoken: {exact}")]);
}
