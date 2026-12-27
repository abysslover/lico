"""M25-P40: an agy session of the Bots place (or a pinned Bot) has the tool `bot`, so that it can pin itself after a yes as a Claude session does.
M31-P06b, M31-P07t: every agy session has the six tools of talk (`sessions`, `send`, `create` since M33-P20, `history`, `read_handoff`, `rename`), and one in a folder the tool `decision`.

Measured with the real program on 2026-12-01 (M25-P39, the plan's table): agy starts a stdio MCP server that the host gives it in the open call (`mcpServers`), asks `server/discover`,
`initialize`, `notifications/initialized`, `tools/list`, `notifications/roots/list_changed`, then calls the tool with `tools/call`, and asks NO permission for it. So the host gives it one server,
`lico mcp-stdio FILE` (the hidden role of the one executable, `mcp_stdio.rs`), which relays each line to the host's loopback tool server with the credential in the file, and the credential carries a scope: the
tools of talk, `bot` and `decision` as the session is offered them, and nothing else. Tried here with the double of the program through the real host (the double starts the server as the real program does and calls the tool when the prompt says `tool:{...}`):
who is given the server, what the program sees through it, that a pin by the tool moves the session after the turn, that the scope cannot be widened by name, and that the key, the file and the relay end with
the program. The real program with this relay is the owner's own try (G3), as the plan says.
"""

import itertools
import json
import os
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import files_under, private_dir

from tests.test_agy_place_note import prompts
from tests.adapter_helpers import wait_for
from tests.domain_helpers import lines, three_programs
from tests.test_pin_codex_agy import agy_starts, idle
from tests.test_pin_session import new
from tests.test_pinned_bot import entry, folders, pin
from tests.domain_helpers import config_of, rpc

TOOL = "mcp_lico_bot"
TALK = ["sessions", "send", "create", "history", "read_handoff", "rename"]
REQUESTS = itertools.count(1)  # a request id is plain letters, digits and dashes: the words of a prompt that asks for a tool are not one


def servers_of(directory, start):
    """The tool servers the host gave the program at its open call (new, load or resume) in start number `start` of the agy double."""
    def open_calls():
        try:
            return [r for r in agy_starts(directory)[start]["requests"] if r.get("method") in ("session/new", "session/load", "session/resume")]
        except (OSError, IndexError):
            return []  # the program is started by the host after the call that made the session: it has not written its first line yet
    opened = wait_for(open_calls, timeout=20)
    assert len(opened) == 1, opened
    return opened[0]["params"]["mcpServers"]


def answers(log, sid):
    """What the double said of its tool calls: `mcp_<server>_<tool> -> <text>`, or that it was given no server."""
    return [line for line in lines(log, sid) if line.startswith(("mcp_", "no tool server"))]


def asks(conn, log, sid, arguments, tool="bot", **more):
    """The person's words make the double call a tool of the server the host gave it; what the double said of the answer, once it has."""
    before = len(answers(log, sid))
    said = conn.call(op="input", session=sid, generation=entry(conn, sid)["generation"], request_id=f"tool-{next(REQUESTS)}", text="tool:" + json.dumps({"tool": tool, "arguments": arguments, **more}))
    assert said["ok"] == 1, said
    wait_for(lambda: len(answers(log, sid)) > before, timeout=30)
    return answers(log, sid)[-1]


def result_of(said):
    """The answer of the tool `bot` as the program said it: a JSON object."""
    assert said.startswith(TOOL + " -> "), said
    return json.loads(said.split(" -> ", 1)[1])


def mcp_log(directory):
    """Every line the double sent to its server and got back, in order."""
    path = Path(directory) / "agy_received.txt.mcp"
    return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []


def relay_pids(path):
    """The processes that run the relay of the file `path`: `lico mcp-stdio <path>`."""
    found = []
    for item in Path("/proc").iterdir():
        if item.name.isdigit():
            try:
                words = (item / "cmdline").read_bytes().split(b"\0")
            except OSError:
                continue
            if b"mcp-stdio" in words and str(path).encode() in words:
                found.append(int(item.name))
    return found


def config_when_made(directory, sid):
    """The file of the connection of a session, once the host has written it (the program is started by the host, not by the call that made the session)."""
    def read():
        try:
            return config_of(directory, sid)
        except (OSError, ValueError, KeyError, IndexError):
            return None
    return wait_for(read, timeout=20)


def pid_of(conn, sid):
    return {a["session"]: a["pid"] for a in conn.call(op="resources")["agents"]}[sid]


def test_an_agy_session_of_the_bots_place_is_given_the_tool_server_and_the_tool_bot_answers_where_it_is():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            said = asks(conn, log, sid, {"action": "status"})
            status = result_of(said)
            assert (status["place"], status["pinned"], status["address"]) == ("bots", False, None), status
            servers = servers_of(directory, 0)
            assert len(servers) == 1 and servers[0]["name"] == "lico" and servers[0]["env"] == [], servers
            command, args = servers[0]["command"], servers[0]["args"]
            assert Path(command).is_absolute() and Path(command).is_file() and os.access(command, os.X_OK), "the executable itself, where it is"
            assert len(args) == 2 and args[0] == "mcp-stdio" and Path(args[1]).resolve() == (Path(directory) / "tools" / f"{sid}.mcp.json").resolve(), args
            # what the program asked of the server and what the host answered, in the order that was measured
            asked = [(e.get("sent") or {}).get("method") for e in mcp_log(directory)]
            assert asked == ["server/discover", "initialize", "notifications/initialized", "tools/list", "notifications/roots/list_changed", "tools/call"], asked
            got = {e["sent"]["method"]: e["got"] for e in mcp_log(directory) if "got" in e}
            assert got["server/discover"]["error"]["code"] == -32601, "the host does not know that method, and says so with the id of the request"
            assert got["initialize"]["result"]["serverInfo"]["name"] == "lico" and "`sessions` lists" in got["initialize"]["result"]["instructions"], got["initialize"]
            assert [t["name"] for t in got["tools/list"]["result"]["tools"]] == [*TALK, "bot"], got["tools/list"]
            assert got["tools/call"]["result"]["isError"] is not True, got["tools/call"]
            # the note of the place names the tool as the program shows it, since this start was given it
            first = prompts(directory, 0)[0]
            note = first[0]["resource"]["text"]
            assert TOOL + '(action="status")' in note and TOOL + '(action="pin")' in note and "no way to pin yourself" not in note, note
            assert "\n" not in note, "one line"
        finally:
            host.stop()


def test_a_pin_by_the_tool_moves_the_session_when_the_turn_is_over_with_a_new_key_for_the_next_start_and_an_unpin_by_the_tool_moves_it_back():
    with private_dir() as directory:
        a, = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            first = config_when_made(directory, sid)
            said = asks(conn, log, sid, {"action": "pin", "dir": str(a)})
            assert result_of(said)["after_this_turn"] is True, said  # the program is in its turn: a session is moved only when it is idle
            moved = wait_for(lambda: (e := entry(conn, sid)) and e.get("cwd") == str(a.resolve()) and e.get("bot") and e, timeout=40)
            assert moved["cwd"] == str(a.resolve()), moved
            idle(conn, sid)
            wait_for(lambda: len(agy_starts(directory)) == 2, timeout=30)
            second = servers_of(directory, 1)
            assert [s["name"] for s in second] == ["lico"], "a pinned Bot is given the tool too"
            after = config_of(directory, sid)
            assert after["authorization"] != first["authorization"], "every start has a key of its own"
            assert rpc(first, "ping")[0] == 401 and rpc(after, "ping")[0] == 200, "the key of the program that ended is refused"
            status = result_of(asks(conn, log, sid, {"action": "status"}))
            assert (status["place"], status["pinned"], status["dir"]) == ("bot", True, str(a.resolve())), status
            assert status["address"] and status["address"].startswith("lico://bot/"), status
            note = prompts(directory, 1)[0][0]["resource"]["text"]
            assert "this session is the pinned Bot of the folder" in note and TOOL + '(action="unpin")' in note, note
            said = asks(conn, log, sid, {"action": "unpin"})
            assert result_of(said)["after_this_turn"] is True, said
            wait_for(lambda: (e := entry(conn, sid)) and e.get("scratch") is True and not e.get("bot") and e, timeout=40)
            idle(conn, sid)
            wait_for(lambda: len(agy_starts(directory)) == 3, timeout=30)
            assert [s["name"] for s in servers_of(directory, 2)] == ["lico"], "back in the Bots place it is given the tool again"
            assert result_of(asks(conn, log, sid, {"action": "status"}))["place"] == "bots"
            assert any(line == "[moved to the Bots place]" for line in lines(log, sid)), lines(log, sid)
        finally:
            host.stop()


def test_an_agy_session_in_a_folder_that_is_no_bots_has_the_tools_of_talk_and_not_the_tool_bot_and_is_told_nothing():
    with private_dir() as directory:
        b, = folders(directory, "beta")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy", cwd=str(b))
            other = new(conn, "claude", cwd=str(b))
            said = asks(conn, log, sid, {}, tool="sessions")
            assert said.startswith("mcp_lico_sessions -> {"), said
            assert [s["id"] for s in json.loads(said.split(" -> ", 1)[1])["sessions"]] == [other], "the other session, and not itself"
            assert asks(conn, log, sid, {"action": "status"}) == TOOL + " -> error: unknown tool", "it is no Bot's"
            said = asks(conn, log, sid, {"name": "CVE-Critique", "session": other}, tool="rename")  # it names itself and no other session, whatever else the call says
            assert json.loads(said.split("mcp_lico_rename -> ", 1)[1]) == {"renamed": True, "session": sid, "name": "CVE-Critique"}, said
            assert (entry(conn, sid).get("name"), entry(conn, other).get("name")) == ("CVE-Critique", None)
            assert [s["name"] for s in servers_of(directory, 0)] == ["lico"]
            listed = rpc(config_of(directory, sid), "tools/list", {})[1]["result"]["tools"]
            assert [t["name"] for t in listed] == [*TALK, "decision"], listed
            told = prompts(directory, 0)[0][0]["resource"]["text"]
            assert "mcp_lico_decision" in told and "Bots place" not in told, ("where the person decides, and of no place (M31-P15)", told)
        finally:
            host.stop()


def test_a_bot_made_by_pinning_a_folder_has_the_tool_from_its_very_first_start():
    """The session of such a pin is made first (its program starts) and the Bot is written just after: the pin in the middle of it counts for its folder (`bots::Pinning`)."""
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            made = pin(conn, a, kind="agy")
            assert made["ok"] == 1, made
            sid = made["session"]
            assert [s["name"] for s in servers_of(directory, 0)] == ["lico"], "the very first start was given the tool"
            status = result_of(asks(conn, log, sid, {"action": "status"}))
            assert (status["place"], status["pinned"], status["address"]) == ("bot", True, made["address"]), status
            note = prompts(directory, 0)[0][0]["resource"]["text"]
            assert "this session is the pinned Bot of the folder" in note and made["address"] in note and TOOL + '(action="unpin")' in note, note
            plain = new(conn, "agy", cwd=str(b))  # another folder, started after the pin ended: not a Bot's, so not this tool
            assert asks(conn, log, plain, {"action": "status"}) == TOOL + " -> error: unknown tool"
        finally:
            host.stop()


def test_the_key_of_an_agy_session_lists_the_tools_of_talk_and_bot_and_every_other_tool_is_an_unknown_one_whatever_its_name():
    with private_dir() as directory:
        a, = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            asks(conn, log, sid, {"action": "status"})
            limited = config_of(directory, sid)
            plain = new(conn, "claude", cwd=str(a))  # a session of Claude in a folder: its list is the whole one
            whole = config_of(directory, plain)
            names = [t["name"] for t in rpc(whole, "tools/list", {})[1]["result"]["tools"]]
            assert len(names) >= 8 and "bot" not in names, names
            status, listed = rpc(limited, "tools/list", {})
            assert status == 200 and [t["name"] for t in listed["result"]["tools"]] == [*TALK, "bot"], listed
            before = len(conn.call(op="session.list")["sessions"])
            for name in set(names) - set(TALK):
                status, body = rpc(limited, "tools/call", {"name": name, "arguments": {"kind": "claude", "name": "made-by-name", "text": "hi", "session": plain}})
                assert status == 200 and body["error"] == {"code": -32602, "message": "unknown tool"}, (name, body)
            assert len(conn.call(op="session.list")["sessions"]) == before, "nothing ran"
            status, body = rpc(limited, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}})
            said = body["result"]["instructions"]
            assert "`sessions` lists" in said and "`rename` names this session" in said and "`create` opens a new session" in said and "mcp__lico__" not in said, ("no word of a tool it has not", said)
            shared = rpc(whole, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}})[1]["result"]["instructions"]
            assert "mcp__lico__send" in shared and "`sessions` lists" not in shared, "the others keep their text"
            assert rpc(limited, "tools/list", {})[1]["result"]["tools"][-1]["name"] == "bot", "the key still serves what it should after those requests"
            # M33-P20: a session of agy opens one of agy in the folder of a project, which names it; asked again it is told of that one
            (a / "agent_project.json").write_text(json.dumps({"version": 1, "code": "RTM", "role": "RTM-Critique", "title": "RTM-Critique"}))
            made = [rpc(limited, "tools/call", {"name": "create", "arguments": {"kind": "agy", "folder": str(a)}})[1]["result"]["content"][0]["text"] for _ in range(2)]
            seats = [s for s in conn.call(op="status")["sessions"] if s.get("name") == "RTM-Critique"]
            assert len(seats) == 1 and (seats[0]["provider"], seats[0]["cwd"]) == ("agy", str(a)), (made, seats)
            assert seats[0]["session"] in made[0] and "no new session" in made[1] and seats[0]["session"] in made[1], made
        finally:
            host.stop()


def test_the_credential_is_in_the_file_alone_and_the_key_the_file_and_the_relay_end_with_the_program_and_the_session():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            asks(conn, log, sid, {"action": "status"})
            config = config_of(directory, sid)
            path = config["path"]
            assert oct(path.stat().st_mode & 0o777) == "0o600" and oct(path.parent.stat().st_mode & 0o777) == "0o700"
            assert json.loads(path.read_text()) == {"mcpServers": {"lico": {"type": "http", "url": f"http://127.0.0.1:{config['port']}/mcp", "headers": {"Authorization": config["authorization"]}}}}
            token = config["authorization"].removeprefix("Bearer ")
            relays = wait_for(lambda: relay_pids(path), timeout=10)
            assert len(relays) == 1, "one relay for one start of the program"
            for pid in (host.pid, relays[0], pid_of(conn, sid)):
                for name in ("cmdline", "environ"):
                    assert token.encode() not in Path(f"/proc/{pid}/{name}").read_bytes(), (pid, name)
            assert token not in Path(directory, "agy_received.txt").read_text(), "the double was given the path of the file and never the credential"
            assert not any(token.encode() in data for found, data in files_under(directory) if found != path), "written nowhere but the file"
            assert token not in json.dumps(conn.call(op="snapshot", session=sid, generation=entry(conn, sid)["generation"]))
            assert conn.call(op="session.close", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert rpc(config, "ping")[0] == 401 and not path.exists(), "the close ended the key and took the file"
            wait_for(lambda: not relay_pids(path), timeout=20)  # the relay ends when the program that started it has ended: its input is closed
        finally:
            host.stop()


def test_a_program_that_ends_by_itself_takes_its_key_its_file_and_its_relay_with_it():
    """Nobody closed the session: the program just ended (the double's `crash`). The key is the start's, so it ends with the start wherever the start ends (`ToolKey`)."""
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            assert result_of(asks(conn, log, sid, {"action": "status"}))["place"] == "bots"
            config = config_when_made(directory, sid)
            assert rpc(config, "ping")[0] == 200 and wait_for(lambda: relay_pids(config["path"]), timeout=10)
            assert conn.call(op="input", session=sid, generation=entry(conn, sid)["generation"], request_id="crash-1", text="crash")["ok"] == 1
            wait_for(lambda: (e := entry(conn, sid)) and e["state"] == "disconnected" and e, timeout=30)
            assert wait_for(lambda: not config["path"].exists(), timeout=20), "the file went with the program"
            assert rpc(config, "ping")[0] == 401, "and so did the key"
            wait_for(lambda: not relay_pids(config["path"]), timeout=20)  # the relay saw its input end
        finally:
            host.stop()


def test_the_program_may_start_the_server_again_from_the_same_file_and_the_same_key_serves_it_while_the_key_lives():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            assert result_of(asks(conn, log, sid, {"action": "status"}))["place"] == "bots"
            before = config_of(directory, sid)
            first = wait_for(lambda: relay_pids(before["path"]), timeout=10)
            again = result_of(asks(conn, log, sid, {"action": "status"}, fresh=True))  # the program starts the server a second time
            assert again["place"] == "bots", again
            assert config_of(directory, sid)["authorization"] == before["authorization"], "the file stayed, and it is the same key"
            asked = [(e.get("sent") or {}).get("method") for e in mcp_log(directory)]
            assert asked.count("server/discover") == 2 and asked.count("tools/call") == 2, asked
            wait_for(lambda: first[0] not in relay_pids(before["path"]), timeout=10)  # the first relay ended when its input was closed
            assert len(relay_pids(before["path"])) == 1
        finally:
            host.stop()


def test_a_host_that_cannot_name_its_own_executable_gives_no_server_and_the_note_names_no_tool_the_program_has_not():
    with private_dir() as directory:
        host, log = three_programs(directory, extra=["--job-bin", str(Path(directory) / "no-such-executable")])
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            said = asks(conn, log, sid, {"action": "status"})
            assert said == "no tool server `lico` was given", said
            assert servers_of(directory, 0) == []
            note = prompts(directory, 0)[0][0]["resource"]["text"]
            assert "Bots place" in note and "no way to pin yourself" in note and "mcp" not in note, ("the note of P39: it says what is true of this start", note)
            assert not (Path(directory) / "tools" / f"{sid}.mcp.json").exists(), "a key that no program could use was not kept"
        finally:
            host.stop()
