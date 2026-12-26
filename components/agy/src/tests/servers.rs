//! The MCP servers the host gives the program when a conversation is opened (M25-P40): the stdio server of the tool `bot` for a session of the Bots place or a pinned Bot, in the open call of every way
//! a conversation is brought up, and an empty list for a session that is offered no tool. The conversation is tried here without a process; the real program was measured with a server in `session/new`
//! (`python -m lico_measure place-measure`), and in `session/load` and `session/resume` with a stand-in model on 2026-12-26 (M31-P07t).

use super::*;

fn server() -> Value {
    json!({"name": "lico", "command": "/usr/bin/lico", "args": ["mcp-stdio", "/run/lico/s1.mcp.json"], "env": []})
}

#[test]
fn the_server_of_the_host_goes_in_the_open_call_of_a_new_conversation_and_of_one_brought_back_by_resume_or_by_load() {
    let now = Instant::now();
    let mut fresh = Conn::new("/w".into(), None, true);
    fresh.set_servers(vec![server()]);
    let (open, _) = after_initialize(&mut fresh, now, true, true);
    assert_eq!((method_of(&open), open["params"]["mcpServers"].clone(), open["params"]["cwd"].clone()), ("session/new", json!([server()]), json!("/w")));
    let shown = json!({"antigravity": {"eagerMcpServers": ["lico"]}}); // its tools are among the tools of the model from the first turn, by their own names (M31-P07t)
    assert_eq!(open["params"]["_meta"], shown);
    let mut resumed = Conn::new("/w".into(), Some("old-1".into()), true);
    resumed.set_servers(vec![server()]);
    let (open, _) = after_initialize(&mut resumed, now, true, true);
    assert_eq!((method_of(&open), open["params"]["sessionId"].clone(), open["params"]["mcpServers"].clone()), ("session/resume", json!("old-1"), json!([server()])), "the program is told again at each way up: it keeps nothing of a start");
    assert_eq!(open["params"]["_meta"], shown);
    let mut loaded = Conn::new("/w".into(), Some("old-1".into()), true);
    loaded.set_servers(vec![server()]);
    let (open, _) = after_initialize(&mut loaded, now, false, true);
    assert_eq!((method_of(&open), open["params"]["mcpServers"].clone(), open["params"]["_meta"].clone()), ("session/load", json!([server()]), shown));
}

#[test]
fn a_session_that_is_offered_no_tool_opens_its_conversation_with_an_empty_list_as_before() {
    let now = Instant::now();
    for stored in [None, Some("old-1".to_string())] {
        let mut conn = Conn::new("/w".into(), stored, true);
        let (open, _) = after_initialize(&mut conn, now, true, true);
        assert_eq!((open["params"]["mcpServers"].clone(), open["params"].get("_meta")), (json!([]), None), "{}", method_of(&open));
    }
    let mut cleared = Conn::new("/w".into(), None, true);
    cleared.set_servers(vec![server()]);
    cleared.set_servers(Vec::new());
    let (open, _) = after_initialize(&mut cleared, now, true, true);
    assert_eq!(open["params"]["mcpServers"], json!([]), "the last word is the one that counts");
}
