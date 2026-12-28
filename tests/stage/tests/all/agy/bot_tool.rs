//! The tools a session of agy is given (M25-P40, M31-P06b): one server, `lico mcp-stdio FILE`, with the tools of talk and the one of its place, a key of its own for each start, and nothing that outlives the program.

use lico_stage::accounts::{files_under, that_hold};
use lico_stage::agy::{ask, beside, by_start, disconnected, idle, servers};
use lico_stage::flows::{host_of_three, project, three_programs};
use lico_stage::http::ToolDoor;
use lico_stage::{host, lines, new_session, wait_for, wait_until, wait_upto, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use super::note::{note, pin};

const TOOL: &str = "mcp_lico_bot";
const TALK: [&str; 6] = ["sessions", "send", "create", "history", "read_handoff", "rename"];
/// A move restarts the program once its turn is over.
const MOVE: Duration = Duration::from_secs(40);

/// What the program said of its calls.
fn answers(host: &Host, session: &str) -> Vec<String> {
    lines(&host.log, session).into_iter().filter(|l| l.starts_with("mcp_") || l.starts_with("no tool server")).collect()
}

/// The words of the person make the program call a tool (`call` is what the stand-in reads); what it said of the answer.
#[track_caller]
fn calls(conn: &mut Conn, host: &Host, session: &str, call: Value) -> String {
    let before = answers(host, session).len();
    ask(conn, session, &format!("tool:{call}"));
    wait_upto(Duration::from_secs(30), || answers(host, session).get(before..).and_then(|new| new.last().cloned()))
}

/// The answer of a tool that gives an object.
#[track_caller]
fn result(said: &str, tool: &str) -> Value {
    let text = said.strip_prefix(&format!("mcp_lico_{tool} -> ")).unwrap_or_else(|| panic!("{said}"));
    serde_json::from_str(text).unwrap_or_else(|_| panic!("{said}"))
}

#[track_caller]
fn bot(conn: &mut Conn, host: &Host, session: &str, arguments: Value) -> Value {
    result(&calls(conn, host, session, json!({"tool": "bot", "arguments": arguments})), "bot")
}

#[track_caller]
fn status(conn: &mut Conn, host: &Host, session: &str) -> Value {
    bot(conn, host, session, json!({"action": "status"}))
}

/// Every line the program sent to its server, with the answer.
fn spoken(folder: &Folder) -> Vec<Value> {
    std::fs::read_to_string(beside(folder, "mcp")).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn asked(folder: &Folder) -> Vec<String> {
    spoken(folder).iter().map(|e| e["sent"]["method"].as_str().unwrap().to_string()).collect()
}

/// The door of the session, once the host has written it.
#[track_caller]
fn door(folder: &Folder, session: &str) -> ToolDoor {
    wait_until(|| folder.join("tools").join(format!("{session}.mcp.json")).exists());
    ToolDoor::of(folder.path(), session)
}

fn ping(door: &ToolDoor) -> u16 {
    door.rpc("ping", None, Some(1), &[]).0
}

fn named(door: &ToolDoor) -> Vec<String> {
    let (status, said) = door.rpc("tools/list", Some(json!({})), Some(1), &[]);
    assert_eq!(status, 200, "{said}");
    said["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
}

fn with(last: &str) -> Vec<String> {
    TALK.iter().chain([&last]).map(|name| name.to_string()).collect()
}

/// The processes that relay to the host through `file`.
fn relays(file: &Path) -> Vec<i32> {
    let runs = |pid: &i32| {
        let line = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let words: Vec<&[u8]> = line.split(|b| *b == 0).collect();
        words.contains(&b"mcp-stdio".as_slice()) && words.contains(&file.as_os_str().as_encoded_bytes())
    };
    std::fs::read_dir("/proc").unwrap().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).filter(runs).collect()
}

fn server_names(folder: &Folder, start: usize) -> Vec<String> {
    servers(folder, start).iter().map(|s| s["name"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_session_of_the_bots_place_is_given_one_server_and_its_tool_says_where_it_is() {
    let folder = Folder::new();
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({}));
    let said = status(&mut conn, &host, &sid);
    assert!(said["place"] == "bots" && said["pinned"] == false && said["address"].is_null(), "{said}");
    let given = servers(&folder, 0);
    let [server] = &given[..] else { panic!("{given:?}") };
    assert!(server["name"] == "lico" && server["env"] == json!([]), "{server}");
    let command = Path::new(server["command"].as_str().unwrap());
    assert!(command.is_absolute() && command.metadata().unwrap().permissions().mode() & 0o111 != 0, "the executable itself: {server}");
    let words = server["args"].as_array().unwrap();
    assert!(words.len() == 2 && words[0] == "mcp-stdio", "{server}");
    assert_eq!(Path::new(words[1].as_str().unwrap()).canonicalize().unwrap(), door(&folder, &sid).file.canonicalize().unwrap());

    assert_eq!(asked(&folder), ["server/discover", "initialize", "notifications/initialized", "tools/list", "notifications/roots/list_changed", "tools/call"]);
    let all = spoken(&folder);
    let got = |method: &str| all.iter().find(|e| e["sent"]["method"] == method).unwrap()["got"].clone();
    assert_eq!(got("server/discover")["error"]["code"], -32601);
    let hello = got("initialize")["result"].clone();
    assert!(hello["serverInfo"]["name"] == "lico" && hello["instructions"].as_str().unwrap().contains("`sessions` lists"), "{hello}");
    let listed: Vec<_> = got("tools/list")["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(listed, with("bot"));
    assert_ne!(got("tools/call")["result"]["isError"], true);
    let told = note(&folder, 0);
    assert!(told.contains(&format!("{TOOL}(action=\"status\")")) && told.contains(&format!("{TOOL}(action=\"pin\")")) && !told.contains("no way to pin yourself"), "{told}");
}

#[test]
fn a_pin_by_the_tool_moves_the_session_when_its_turn_is_over_and_an_unpin_moves_it_back_with_a_new_key_each_time() {
    let folder = Folder::new();
    let alpha = project(folder.path(), "alpha").canonicalize().unwrap();
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({}));
    let first = door(&folder, &sid);
    assert_eq!(bot(&mut conn, &host, &sid, json!({"action": "pin", "dir": alpha}))["after_this_turn"], true);
    wait_upto(MOVE, || Some(conn.session(&sid)).filter(|s| s["cwd"] == alpha.to_str().unwrap() && s["bot"].is_string()));
    idle(&mut conn, &sid);
    wait_upto(MOVE, || (by_start(&folder).len() == 2).then_some(()));
    assert_eq!(server_names(&folder, 1), ["lico"], "a Bot is given the tool too");
    let second = door(&folder, &sid);
    assert!(first.authorization != second.authorization && ping(&first) == 401 && ping(&second) == 200, "the key of the program that ended is refused");
    let said = status(&mut conn, &host, &sid);
    assert!(said["place"] == "bot" && said["pinned"] == true && said["dir"] == alpha.to_str().unwrap(), "{said}");
    assert!(said["address"].as_str().unwrap().starts_with("lico://bot/"), "{said}");
    let told = note(&folder, 1);
    assert!(told.contains("this session is the pinned Bot of the folder") && told.contains(&format!("{TOOL}(action=\"unpin\")")), "{told}");

    assert_eq!(bot(&mut conn, &host, &sid, json!({"action": "unpin"}))["after_this_turn"], true);
    wait_upto(MOVE, || Some(conn.session(&sid)).filter(|s| s["scratch"] == true && !s["bot"].is_string()));
    idle(&mut conn, &sid);
    wait_upto(MOVE, || (by_start(&folder).len() == 3).then_some(()));
    assert_eq!(server_names(&folder, 2), ["lico"]);
    assert_eq!(status(&mut conn, &host, &sid)["place"], "bots");
    assert!(lines(&host.log, &sid).iter().any(|l| l == "[moved to the Bots place]"));
}

#[test]
fn a_session_in_a_folder_has_the_tools_of_talk_and_the_dashboard_and_no_tool_of_a_bot() {
    let folder = Folder::new();
    let beta = project(folder.path(), "beta");
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": beta}));
    let (other, _) = new_session(&mut conn, "claude", json!({"cwd": beta}));
    let listed = result(&calls(&mut conn, &host, &sid, json!({"tool": "sessions", "arguments": {}})), "sessions");
    let ids: Vec<_> = listed["sessions"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [other.as_str()], "the other session, and not itself");
    assert_eq!(calls(&mut conn, &host, &sid, json!({"tool": "bot", "arguments": {"action": "status"}})), format!("{TOOL} -> error: unknown tool"));
    let renamed = calls(&mut conn, &host, &sid, json!({"tool": "rename", "arguments": {"name": "CVE-Critique", "session": other}}));
    assert_eq!(result(&renamed, "rename"), json!({"renamed": true, "session": sid, "name": "CVE-Critique"}), "it names itself, whatever else the call says");
    assert!(conn.session(&sid)["name"] == "CVE-Critique" && conn.session(&other)["name"].is_null());
    assert_eq!(server_names(&folder, 0), ["lico"]);
    assert_eq!(named(&door(&folder, &sid)), with("decision"));
    let told = note(&folder, 0);
    assert!(told.contains("mcp_lico_decision") && !told.contains("Bots place"), "{told}");
}

/// The session of such a pin is made first and the Bot is written after it: the pin in the middle counts for its folder.
#[test]
fn a_bot_made_of_a_folder_has_its_tool_from_the_very_first_start() {
    let folder = Folder::new();
    let (alpha, beta) = (project(folder.path(), "alpha"), project(folder.path(), "beta"));
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let made = pin(&mut conn, json!({"op": "bot.pin", "dir": alpha, "kind": "agy"}));
    let sid = made["session"].as_str().unwrap();
    assert_eq!(server_names(&folder, 0), ["lico"]);
    let said = status(&mut conn, &host, sid);
    assert!(said["place"] == "bot" && said["pinned"] == true && said["address"] == made["address"], "{said}");
    let told = note(&folder, 0);
    assert!(["this session is the pinned Bot of the folder", made["address"].as_str().unwrap(), &format!("{TOOL}(action=\"unpin\")")].iter().all(|w| told.contains(w)), "{told}");
    let (plain, _) = new_session(&mut conn, "agy", json!({"cwd": beta}));
    assert_eq!(calls(&mut conn, &host, &plain, json!({"tool": "bot", "arguments": {"action": "status"}})), format!("{TOOL} -> error: unknown tool"));
}

fn hello(door: &ToolDoor) -> String {
    let asks = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}});
    door.rpc("initialize", Some(asks), Some(1), &[]).1["result"]["instructions"].as_str().unwrap().to_string()
}

#[test]
fn every_other_tool_is_an_unknown_one_to_its_key_and_it_opens_a_project_only_once() {
    let folder = Folder::new();
    let alpha = project(folder.path(), "alpha");
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({}));
    status(&mut conn, &host, &sid);
    let own = door(&folder, &sid);
    let (plain, _) = new_session(&mut conn, "claude", json!({"cwd": alpha}));
    let whole = door(&folder, &plain); // a session of Claude in a folder has all of them
    let names = named(&whole);
    assert!(names.len() >= 8 && !names.contains(&"bot".to_string()), "{names:?}");
    assert_eq!(named(&own), with("bot"));
    let before = conn.ok(json!({"op": "session.list"}))["sessions"].as_array().unwrap().len();
    for name in names.iter().filter(|name| !TALK.contains(&name.as_str())) {
        let call = json!({"name": name, "arguments": {"kind": "claude", "name": "made-by-name", "text": "hi", "session": plain}});
        let (code, said) = own.rpc("tools/call", Some(call), Some(1), &[]);
        assert!(code == 200 && said["error"] == json!({"code": -32602, "message": "unknown tool"}), "{name}: {said}");
    }
    assert_eq!(conn.ok(json!({"op": "session.list"}))["sessions"].as_array().unwrap().len(), before, "nothing ran");
    let (its, theirs) = (hello(&own), hello(&whole));
    assert!(["`sessions` lists", "`rename` names this session", "`create` opens a new session"].iter().all(|w| its.contains(w)) && !its.contains("mcp__lico__"), "{its}");
    assert!(theirs.contains("mcp__lico__send") && !theirs.contains("`sessions` lists"), "{theirs}");
    assert_eq!(named(&own).last().unwrap(), "bot", "it still serves what it should");

    // M33-P20: the folder of a project names the session, and asked again it is told of that one
    std::fs::write(alpha.join("agent_project.json"), json!({"version": 1, "code": "RTM", "role": "RTM-Critique", "title": "RTM-Critique"}).to_string()).unwrap();
    let made = || own.tool("create", json!({"kind": "agy", "folder": alpha}))["content"][0]["text"].as_str().unwrap().to_string();
    let (first, second) = (made(), made());
    let all = conn.ok(json!({"op": "status"}))["sessions"].take();
    let seats: Vec<_> = all.as_array().unwrap().iter().filter(|s| s["name"] == "RTM-Critique").collect();
    assert!(seats.len() == 1 && seats[0]["provider"] == "agy" && seats[0]["cwd"] == alpha.to_str().unwrap(), "{seats:?}");
    let seat = seats[0]["session"].as_str().unwrap();
    assert!(first.contains(seat) && second.contains("no new session") && second.contains(seat), "{first}\n{second}");
}

#[test]
fn the_key_is_in_its_file_alone_and_the_key_the_file_and_the_relay_go_when_the_session_is_closed() {
    let folder = Folder::new();
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({}));
    status(&mut conn, &host, &sid);
    let door = door(&folder, &sid);
    let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&door.file), mode(door.file.parent().unwrap())), (0o600, 0o700));
    let whole: Value = serde_json::from_slice(&std::fs::read(&door.file).unwrap()).unwrap();
    let url = format!("http://127.0.0.1:{}/mcp", door.port);
    assert_eq!(whole, json!({"mcpServers": {"lico": {"type": "http", "url": url, "headers": {"Authorization": door.authorization}}}}));
    let key = door.authorization.strip_prefix("Bearer ").unwrap();
    let relay = wait_for(|| Some(relays(&door.file)).filter(|all| !all.is_empty()));
    assert_eq!(relay.len(), 1, "one for a start of the program");
    for pid in [host.pid, relay[0], conn.agent_pid(&sid)] {
        for name in ["cmdline", "environ"] {
            let data = std::fs::read(format!("/proc/{pid}/{name}")).unwrap();
            assert!(!data.is_empty() && !data.windows(key.len()).any(|part| part == key.as_bytes()), "{pid} {name}");
        }
    }
    assert!(files_under(folder.path()).len() > 3);
    assert_eq!(that_hold(key, &[folder.path()]), [door.file.clone()], "written nowhere else, and never given to the program");
    assert!(!conn.ok(json!({"op": "snapshot", "session": sid, "generation": generation})).to_string().contains(key));
    conn.ok(json!({"op": "session.close", "session": sid, "generation": generation}));
    assert!(ping(&door) == 401 && !door.file.exists());
    wait_until(|| relays(&door.file).is_empty());
}

#[test]
fn a_program_that_ends_by_itself_takes_its_key_its_file_and_its_relay_with_it() {
    let folder = Folder::new();
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({}));
    assert_eq!(status(&mut conn, &host, &sid)["place"], "bots");
    let door = door(&folder, &sid);
    assert_eq!(ping(&door), 200);
    wait_until(|| !relays(&door.file).is_empty());
    ask(&mut conn, &sid, "crash");
    disconnected(&mut conn, &sid);
    wait_until(|| !door.file.exists());
    assert_eq!(ping(&door), 401);
    wait_until(|| relays(&door.file).is_empty());
}

#[test]
fn the_program_may_start_its_server_again_and_the_same_key_serves_it() {
    let folder = Folder::new();
    let host = host_of_three(&folder, "yes");
    let mut conn = host.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({}));
    assert_eq!(status(&mut conn, &host, &sid)["place"], "bots");
    let before = door(&folder, &sid);
    let first = wait_for(|| relays(&before.file).first().copied());
    let again = calls(&mut conn, &host, &sid, json!({"tool": "bot", "arguments": {"action": "status"}, "fresh": true}));
    assert_eq!(result(&again, "bot")["place"], "bots");
    assert_eq!(door(&folder, &sid).authorization, before.authorization);
    let all = asked(&folder);
    let times = |method: &str| all.iter().filter(|m| *m == method).count();
    assert!(times("server/discover") == 2 && times("tools/call") == 2, "{all:?}");
    wait_until(|| !relays(&before.file).contains(&first));
    assert_eq!(relays(&before.file).len(), 1);
}

#[test]
fn a_host_that_cannot_name_its_own_executable_gives_no_server_and_the_note_names_no_tool() {
    let folder = Folder::new();
    let host = host(&folder, Start::default().args(three_programs(&folder, "yes")).arg("--job-bin").arg(folder.join("no-such-executable")));
    let mut conn = host.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({}));
    assert_eq!(calls(&mut conn, &host, &sid, json!({"tool": "bot", "arguments": {"action": "status"}})), "no tool server `lico` was given");
    assert!(servers(&folder, 0).is_empty());
    let told = note(&folder, 0);
    assert!(told.contains("Bots place") && told.contains("no way to pin yourself") && !told.contains("mcp"), "{told}");
    assert!(!folder.join("tools").join(format!("{sid}.mcp.json")).exists(), "a key that no program could use is not kept");
}
