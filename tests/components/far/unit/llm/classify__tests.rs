use super::*;

fn ok(body: &str) -> Response {
    Response { status: 200, body: body.as_bytes().to_vec(), truncated: false }
}

#[test]
fn an_openai_list_gives_its_ids_and_an_empty_list_is_still_openai() {
    let m = openai_models(&ok(r#"{"object":"list","data":[{"id":"a","object":"model"},{"id":"b"},{"object":"x"}]}"#)).unwrap();
    assert_eq!((m.ids.as_slice(), m.total, m.truncated), (&["a".to_string(), "b".to_string()][..], 2, false));
    assert_eq!(openai_models(&ok(r#"{"object":"list","data":[]}"#)).unwrap().total, 0, "a server with no model loaded is still a server");
    assert!(openai_models(&ok(r#"{"models":[]}"#)).is_none() && openai_models(&ok("<html>")).is_none());
    assert!(openai_models(&Response { status: 404, ..ok(r#"{"data":[]}"#) }).is_none(), "only a 200 counts");
}

#[test]
fn an_ollama_list_gives_its_names() {
    let m = ollama_tags(&ok(r#"{"models":[{"name":"llama3:8b","size":1},{"model":"mistral:7b"}]}"#)).unwrap();
    assert_eq!(m.ids, ["llama3:8b", "mistral:7b"]);
    assert!(ollama_tags(&ok(r#"{"data":[]}"#)).is_none());
}

#[test]
fn a_key_is_needed_only_for_a_401_or_403_with_an_openai_style_error() {
    let err = |status: u16, body: &str| Response { status, body: body.as_bytes().to_vec(), truncated: false };
    assert!(key_needed(&err(401, r#"{"error":{"message":"Incorrect API key","type":"invalid_request_error"}}"#)));
    assert!(key_needed(&err(403, r#"{"error":"forbidden"}"#)));
    assert!(!key_needed(&err(401, "Unauthorized")), "a 401 without an OpenAI-style body says nothing");
    assert!(!key_needed(&err(500, r#"{"error":{"message":"x"}}"#)));
}

#[test]
fn the_ids_are_capped_at_fifty_cleaned_and_counted() {
    let list: Vec<String> = (0..80).map(|i| format!("{{\"id\":\"m{i}\"}}")).collect();
    let m = openai_models(&ok(&format!("{{\"data\":[{}]}}", list.join(",")))).unwrap();
    assert_eq!((m.ids.len(), m.total, m.truncated), (50, 80, true));
    let odd = openai_models(&ok(&format!("{{\"data\":[{{\"id\":\"a\\u0007b{}\"}}]}}", "z".repeat(300)))).unwrap();
    assert!(odd.ids[0].len() <= 120 && !odd.ids[0].contains('\u{7}'));
}

#[test]
fn a_list_cut_at_the_read_bound_is_read_by_scanning_for_its_ids() {
    let cut = Response { status: 200, body: br#"{"object":"list","data":[{"id":"first","object":"model"},{"id":"secon"#.to_vec(), truncated: true };
    let m = openai_models(&cut).unwrap();
    assert_eq!((m.ids.as_slice(), m.truncated), (&["first".to_string()][..], true), "an id that was cut is not given");
    let tags = Response { status: 200, body: br#"{"models":[{"name":"a:1"},{"name":"b:2"},{"na"#.to_vec(), truncated: true };
    assert_eq!(ollama_tags(&tags).unwrap().ids, ["a:1", "b:2"]);
    assert!(openai_models(&Response { status: 200, body: b"<html>".to_vec(), truncated: true }).is_none());
}

#[test]
fn the_string_scan_reads_escapes_and_ignores_keys_without_a_string() {
    assert_eq!(scan_strings(br#"{"id" : "a\\b", "id":3, "id":"c"}"#, "id"), ["a\\b", "c"]);
}
