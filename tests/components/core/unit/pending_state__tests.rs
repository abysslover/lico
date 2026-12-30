use super::*;

fn record(tool: &'static str, who: &str, total: &Arc<AtomicUsize>, bytes: usize) -> Record {
    total.fetch_add(bytes, Ordering::Relaxed);
    Record { id: 7, tool, target: "s0000000000000001".into(), who: who.into(), text: String::new(), expires: 0, _held: Held { total: total.clone(), bytes } }
}

#[test]
fn a_request_is_named_by_what_it_would_do_and_a_send_by_whom_it_is_sent_to() {
    let total = Arc::new(AtomicUsize::new(0));
    let send = record("send", "session 'reader' (s111111)", &total, 0);
    let create = record("create", "a new Codex session in /work", &total, 0);
    assert_eq!(send.named(), "send to session 'reader' (s111111)");
    assert_eq!(create.named(), "a new Codex session in /work", "a creation is named by what it would make, with no word before it");
    assert_eq!(send.declined_words(), "declined: the person did not allow this send to session 'reader' (s111111). Do not ask again unless the person tells you to.");
    assert_eq!(create.expired_words(), "expired: the person did not decide within 12 hours, so the a new Codex session in /work was dropped and nothing was done. Ask again only if it still matters.");
}

#[test]
fn the_bytes_a_request_held_are_given_back_when_it_is_gone_and_a_request_is_found_by_its_number() {
    let total = Arc::new(AtomicUsize::new(0));
    let mut pending = Pending::default();
    pending.records.push(record("send", "a", &total, 300));
    pending.records.push(record("send", "b", &total, 50));
    assert_eq!(total.load(Ordering::Relaxed), 350);
    assert!(pending.has(7) && !pending.has(8));
    pending.records.pop();
    assert_eq!(total.load(Ordering::Relaxed), 300, "only the share of the request that went");
    drop(pending);
    assert_eq!(total.load(Ordering::Relaxed), 0);
}

#[test]
fn starts_later_names_exactly_the_screen_and_clipboard_tools() {
    for tool in ["capture", "clipboard_read", "clipboard_write", "computer"] {
        assert!(starts_later(tool), "{tool}");
    }
    for tool in ["send", "broadcast", "fleet", "create", "history", "llm_endpoints", "bot", ""] {
        assert!(!starts_later(tool), "{tool}");
    }
    assert_eq!(known_tool("broadcast"), Some("broadcast"));
    assert_eq!(known_tool("fleet"), Some("fleet"));
}
