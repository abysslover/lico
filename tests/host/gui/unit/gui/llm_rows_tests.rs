use super::*;
use serde_json::json;

fn ep(kind: &str, port: u64, ids: &[&str], total: u64, auth: &str, process: Option<&str>) -> Value {
    json!({"kind": kind, "address": "127.0.0.1", "port": port, "bind": "loopback", "auth": auth, "models": ids, "models_total": total, "process": process})
}

fn reply() -> Value {
    json!({"endpoints": [
        ep("openai", 1, &[], 0, "none_needed", Some("ssh")),
        ep("ollama", 2, &["a", "b"], 2, "none_needed", Some("ssh")),
        ep("openai", 3, &[], 0, "key_needed", None),
        ep("not-http", 4, &[], 0, "unknown", None),
        ep("ollama", 5, &[], 0, "none_needed", Some("ollama"))]})
}

#[test]
fn servers_that_list_models_or_need_a_key_come_first_and_the_others_are_folded_whatever_their_process_is_called() {
    let list = items(&reply());
    assert_eq!(list.iter().map(|i| (i.folded, i.via_ssh)).collect::<Vec<_>>(), [(false, true), (false, false), (true, true), (true, false)], "an ssh-owned server with models stays; one with none folds by that rule only");
    assert_eq!(list[0].head(), "127.0.0.1:2  ollama  loopback  open  via ssh");
    assert_eq!(entries(&list, false), [Entry::Item(0), Entry::Item(1), Entry::More]);
    assert_eq!(entries(&list, true), [Entry::Item(0), Entry::Item(1), Entry::More, Entry::Item(2), Entry::Item(3)]);
    assert_eq!(entries(&items(&json!({"endpoints": []})), false), []);
    assert_eq!(fold_label(2, false), "2 more servers answered but list no model - click or press F to show");
    assert_eq!(fold_label(1, false), "1 more server answered but list no model - click or press F to show");
}

#[test]
fn the_models_of_a_row_are_whole_ids_with_a_count_of_the_rest_and_a_line_that_cuts_says_so() {
    let ids: Vec<String> = ["tiny-llama", "qwen-small", "mistral-7b"].iter().map(|s| s.to_string()).collect();
    assert_eq!(model_line(&ids, 3, 80), ("tiny-llama, qwen-small, mistral-7b".to_string(), false));
    assert_eq!(model_line(&ids, 9, 80), ("tiny-llama, qwen-small, mistral-7b +6".to_string(), true));
    assert_eq!(model_line(&ids, 3, 28), ("tiny-llama, qwen-small +1".to_string(), true));
    assert_eq!(model_line(&ids, 3, 8), ("tiny-ll\u{2026}".to_string(), true), "not even one id fits: it is cut, and that is said");
    assert_eq!(model_line(&[], 0, 80), ("no model listed".to_string(), false));
}

#[test]
fn a_row_is_two_lines_and_its_detail_has_every_id_in_full() {
    let long: Vec<String> = (0..3).map(|n| format!("org/Some-Very-Long-Model-Name-{n}-instruct-q4_k_m-{}", "x".repeat(30))).collect();
    let item = make("10.0.0.5:8000", "openai", "all", "  (llama-server)", long.clone(), 3);
    let (lines, cut) = row_lines(&item, 60);
    assert!(cut && lines.iter().all(|l| width(l) <= 60), "{lines:?}");
    let text = detail(&item, 96).join("");
    assert!(long.iter().all(|id| text.replace(' ', "").contains(id)), "{text}");
    let many = make("h:1", "openai", "all", "", (0..50).map(|n| format!("model-number-{n:02}-with-a-long-name")).collect(), 120);
    let lines = detail(&many, 60);
    assert_eq!(lines.len(), DETAIL_LINES);
    assert!(lines.last().unwrap().contains("120 models in all") && lines.last().unwrap().contains("lico llm discover"), "{lines:?}");
    assert_eq!(row_text(&list_of_one()), "127.0.0.1:11434  ollama  loopback  open  llama3:8b, mistral:7b, phi3 +3  (ollama)");
}

fn list_of_one() -> Item {
    make("127.0.0.1:11434", "ollama", "loopback", "  (ollama)", ["llama3:8b", "mistral:7b", "phi3", "qwen2"].iter().map(|s| s.to_string()).collect(), 6)
}

fn make(addr: &str, kind: &str, bind: &str, owner: &str, ids: Vec<String>, total: usize) -> Item {
    Item { addr: addr.into(), kind: kind.into(), bind: bind.into(), auth: "open", owner: owner.into(), ids, total, folded: false, via_ssh: false }
}

#[test]
fn a_kept_result_has_its_age_in_words_and_the_list_scrolls_by_lines_to_keep_the_selection_in_view() {
    assert_eq!([age_words(0), age_words(4), age_words(5), age_words(59), age_words(60), age_words(125), age_words(3599), age_words(3600), age_words(7300)], ["just now", "just now", "5 s ago", "59 s ago", "1 min ago", "2 min ago", "59 min ago", "1 h ago", "2 h ago"]);
    let list: Vec<Entry> = (0..6).map(Entry::Item).chain([Entry::More]).collect();
    assert_eq!(fit(&list, 0, 8), 4, "two lines a server");
    assert_eq!(scroll_for(&list, Some(3), 0, 8), 0);
    assert_eq!(scroll_for(&list, Some(5), 0, 8), 2, "the selection is the last line shown");
    assert_eq!(scroll_for(&list, Some(1), 3, 8), 1, "back up");
    assert_eq!(scroll_for(&list, None, 99, 8), 6);
}
