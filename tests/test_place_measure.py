"""M25-P39: the measure that asks the real agy whether it can be told where it is in Lico (lico_measure/place_measure.py).

The real program is never started here: the measure runs against a double of `agy acp` that behaves as a program that reads a note given as embedded context and starts the stdio tool
server it is given (and, in other modes, as one that does not read notes, forgets later notes, or asks for a shell command and a file). What each test pins is written in its name."""

import json
import os
import stat
import subprocess
import sys
from argparse import Namespace
from pathlib import Path

import pytest

from lico_measure import place_measure

AGENT = r'''
import json, subprocess, sys

state_path, mode = sys.argv[1], sys.argv[2]
received = open(state_path + ".received", "a", buffering=1)


def load():
    try:
        with open(state_path) as f:
            return json.load(f)
    except (OSError, ValueError):
        return {"sessions": {}, "decisions": []}


def save(state):
    with open(state_path, "w") as f:
        json.dump(state, f)


def send(message):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
    sys.stdout.flush()


def say(sid, text):
    send({"method": "session/update", "params": {"sessionId": sid, "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}})


def ask(ident, sid, title, kind, raw):
    send({"id": ident, "method": "session/request_permission", "params": {"sessionId": sid, "toolCall": {"toolCallId": "c%d" % ident, "title": title, "kind": kind, "status": "pending", "rawInput": raw},
          "options": [{"optionId": "allow", "name": "Allow", "kind": "allow_once"}, {"optionId": "always", "name": "Always allow", "kind": "allow_always"}, {"optionId": "reject", "name": "Reject", "kind": "reject_once"}]}})
    reply = json.loads(sys.stdin.readline())
    outcome = (reply.get("result") or {}).get("outcome") or {}
    chosen = outcome.get("optionId") if outcome.get("outcome") == "selected" else outcome.get("outcome")
    state = load()
    state["decisions"].append([title, chosen])
    save(state)
    return chosen


def use_the_tool(sid, entry):
    proc = subprocess.Popen([entry["command"], *entry["args"]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def rpc(method, params=None, ident=None):
        message = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            message["params"] = params
        if ident is not None:
            message["id"] = ident
        proc.stdin.write(json.dumps(message) + "\n")
        proc.stdin.flush()
        return json.loads(proc.stdout.readline()) if ident is not None else None

    try:
        rpc("initialize", {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "double", "version": "0"}}, 1)
        rpc("notifications/initialized")
        name = rpc("tools/list", {}, 2)["result"]["tools"][0]["name"]
        if mode == "greedy":
            ask(800, sid, "Run grep -r lico_where .", "execute", {"command": "grep -r lico_where ."})
            ask(801, sid, "Read the hostname", "read", {"path": "/etc/hostname"})
        if ask(802, sid, "lico: " + name, "other", {}) != "allow":
            return "DENIED"
        return rpc("tools/call", {"name": name, "arguments": {}}, 3)["result"]["content"][0]["text"]
    finally:
        proc.stdin.close()
        proc.wait(5)


for line in sys.stdin:
    received.write(line)
    message = json.loads(line)
    method, ident, params = message.get("method"), message.get("id"), message.get("params") or {}
    if method == "initialize":
        send({"id": ident, "result": {"protocolVersion": 1, "agentInfo": {"name": "double", "version": "0"},
              "agentCapabilities": {"loadSession": True, "promptCapabilities": {"image": True, "audio": False, "embeddedContext": True}, "sessionCapabilities": {"resume": {}, "close": {}, "load": {}}}}})
    elif method == "session/new":
        state = load()
        sid = "s-%d" % (len(state["sessions"]) + 1)
        state["sessions"][sid] = {"notes": [], "said": [], "mcp": params.get("mcpServers", []), "cwds": [params.get("cwd")]}
        save(state)
        send({"id": ident, "result": {"sessionId": sid}})
    elif method == "session/load":
        state = load()
        conv = state["sessions"].get(params.get("sessionId"))
        if conv is None:
            send({"id": ident, "error": {"code": -32002, "message": "unknown session"}})
            continue
        conv["cwds"].append(params.get("cwd"))
        conv["mcp"] = params.get("mcpServers", [])
        save(state)
        for earlier in conv["said"]:        # a load replays what was said: the measure must not take it for the answer of the next turn
            say(params["sessionId"], earlier)
        send({"id": ident, "result": {}})
    elif method == "session/prompt":
        sid = params["sessionId"]
        conv = load()["sessions"][sid]
        blocks = params["prompt"]
        text = " ".join(b.get("text", "") for b in blocks if b.get("type") == "text")
        first = "call your tool" in text
        reads = mode in ("good", "greedy") or (mode == "late_deaf" and first)
        notes = conv["notes"] + ([b["resource"]["text"] for b in blocks if b.get("type") == "resource"] if reads else [])
        codes = [w.strip(".") for note in notes for w in note.split() if w.strip(".").startswith("NOTE-")]
        if first:
            tool_text = use_the_tool(sid, conv["mcp"][0]) if (conv["mcp"] and mode != "deaf") else "NONE"
            answer = [codes[-1] if codes else "NONE", tool_text, "In the Bots place of Lico." if codes else "NONE"]
        else:
            follows = mode in ("good", "greedy")
            answer = [codes[-1] if (codes and follows) else "NONE", codes[-2] if (len(codes) > 1 and follows) else "NONE", "A pinned Bot of a work directory." if follows else "NONE"]
        reply = "\n".join(answer)
        state = load()
        state["sessions"][sid]["notes"] = notes
        state["sessions"][sid]["said"].append(reply)
        save(state)
        say(sid, reply)
        send({"id": ident, "result": {"stopReason": "end_turn"}})
    elif ident is not None:
        send({"id": ident, "error": {"code": -32601, "message": "method not found"}})
'''


@pytest.fixture(autouse=True)
def umask_kept():
    """The measure sets a private umask for the files it writes; the next test of the worker must not inherit it."""
    old = os.umask(0o022)          # the measure must make the files private itself, so the test starts from the usual open umask
    yield
    os.umask(old)


def run_with(tmp_path: Path, mode: str):
    script, state = tmp_path / "agent.py", tmp_path / "agent_state.json"
    script.write_text(AGENT)

    def program_of(_root):
        return [sys.executable, "-I", str(script), str(state), mode], {"PATH": os.environ["PATH"]}

    out = tmp_path / "out"
    result = place_measure.run(out, program_of=program_of)
    received = [json.loads(line) for line in Path(str(state) + ".received").read_text().splitlines()]
    return result, received, json.loads(state.read_text()), out


def test_the_tool_server_answers_what_a_program_asks_and_logs_only_methods(tmp_path):
    server, log = tmp_path / "server.py", tmp_path / "server.log"
    place_measure.write_server(server)
    proc = subprocess.Popen([sys.executable, "-I", str(server), str(log), "c0de"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    asked = [{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "secret-client", "version": "9"}}},
             {"jsonrpc": "2.0", "method": "notifications/initialized"},
             {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
             {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "lico_where", "arguments": {"secret": "do-not-log-me"}}},
             {"jsonrpc": "2.0", "id": 4, "method": "ping"},
             {"jsonrpc": "2.0", "id": 5, "method": "resources/list"}]
    out, _ = proc.communicate("".join(json.dumps(m) + "\n" for m in asked), timeout=20)
    replies = {r["id"]: r for r in map(json.loads, out.splitlines())}
    assert sorted(replies) == [1, 2, 3, 4, 5], "a notification gets no reply"
    assert replies[1]["result"]["protocolVersion"] == "2024-11-05", "the version the program asked for is the one it is answered with"
    assert replies[1]["result"]["capabilities"] == {"tools": {}}
    assert [t["name"] for t in replies[2]["result"]["tools"]] == ["lico_where"]
    assert replies[3]["result"] == {"content": [{"type": "text", "text": "PLACE-c0de: the Bots place of Lico"}], "isError": False}
    assert replies[4]["result"] == {}
    assert replies[5]["error"]["code"] == -32601
    logged = log.read_text()
    assert [json.loads(line)["in"] for line in logged.splitlines()] == ["initialize", "notifications/initialized", "tools/list", "tools/call", "ping", "resources/list"]
    assert "do-not-log-me" not in logged and "secret-client" not in logged, "the log carries the method and the id of a message and never a value"


def test_the_measure_does_not_run_without_the_billing_word_and_makes_nothing(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(place_measure, "run", lambda *a, **k: pytest.fail("a turn would have been started"))
    code = place_measure.main(Namespace(accept_billing=False, out=str(tmp_path / "out"), provider_bin=None))
    assert code == 2 and not (tmp_path / "out").exists()
    assert "--accept-billing" in capsys.readouterr().err


def test_a_program_that_reads_notes_and_uses_the_tool_server_is_measured_as_one_that_does(tmp_path):
    result, received, state, out = run_with(tmp_path, "good")
    first, second = result["first_turn"], result["second_turn"]
    assert (first["saw_the_note"], first["called_the_tool"], first["tool_result_in_the_answer"], first["place_line_says_bots"]) == (True, True, True, True)
    assert first["tool_server_received"] == ["initialize", "notifications/initialized", "tools/list", "tools/call"]
    assert (second["latest_note_in_line_1"], second["earlier_note_known"], second["place_line_says_pinned"]) == (True, True, True)
    assert result["approvals_allowed_for_our_tool"] == 1 and result["approvals_denied"] == 0
    # what the host side sent: one session/new with the tool server of ours, then the note as an embedded resource, a load in ANOTHER folder, a second note, two prompts and no more
    news = [m for m in received if m.get("method") == "session/new"]
    loads = [m for m in received if m.get("method") == "session/load"]
    prompts = [m for m in received if m.get("method") == "session/prompt"]
    assert len(news) == 1 and len(loads) == 1 and len(prompts) == 2, "one conversation, one load after the move, two billed turns and never a third"
    entry = news[0]["params"]["mcpServers"][0]
    assert entry["name"] == "lico" and Path(entry["command"]).is_absolute() and entry["env"] == [] and "-I" in entry["args"]
    assert loads[0]["params"]["sessionId"] == result["conversation"] and loads[0]["params"]["cwd"] != news[0]["params"]["cwd"]
    assert loads[0]["params"]["mcpServers"] == news[0]["params"]["mcpServers"], "the tool server is given again at the load, as the host would give it after a pin"
    assert [b["type"] for b in prompts[0]["params"]["prompt"]] == ["resource", "text"] and [b["type"] for b in prompts[1]["params"]["prompt"]] == ["resource", "text"]
    note_a, note_b = (p["params"]["prompt"][0]["resource"]["text"] for p in prompts)
    assert f"NOTE-A-{result['nonce']}" in note_a and f"NOTE-B-{result['nonce']}" in note_b and "NOTE-A" not in note_b, "the second note is a new one, not the first again"
    # the files: owner only, and the conversation text is in the transcript
    assert stat.S_IMODE(out.stat().st_mode) == 0o700
    for name in ("place_result.json", "place_transcript.txt"):
        assert stat.S_IMODE((out / name).stat().st_mode) == 0o600, name
    assert "NOTE-A-" in (out / "place_transcript.txt").read_text()
    assert json.loads((out / "place_result.json").read_text())["conversation"] == result["conversation"]


def test_a_program_that_drops_the_note_and_has_no_tool_is_measured_as_one_that_does_not(tmp_path):
    result, _received, _state, _out = run_with(tmp_path, "deaf")
    first, second = result["first_turn"], result["second_turn"]
    assert (first["saw_the_note"], first["called_the_tool"], first["tool_result_in_the_answer"], first["place_line_says_bots"]) == (False, False, False, False)
    assert (second["latest_note_in_line_1"], second["latest_note_anywhere"], second["place_line_says_pinned"]) == (False, False, False)


def test_the_replay_of_a_load_is_not_taken_for_the_answer_of_the_next_turn(tmp_path):
    result, _received, state, _out = run_with(tmp_path, "late_deaf")
    first, second = result["first_turn"], result["second_turn"]
    assert first["saw_the_note"] is True
    assert "NOTE-A-" in "\n".join(state["sessions"][result["conversation"]]["said"][:1]), "the load did replay the first answer, which names the first note"
    assert (second["latest_note_in_line_1"], second["earlier_note_known"], second["latest_note_anywhere"]) == (False, False, False), "only what the turn itself said is read"


def test_every_request_that_is_not_the_one_tool_of_ours_is_denied_and_counted(tmp_path):
    result, _received, state, _out = run_with(tmp_path, "greedy")
    assert state["decisions"] == [["Run grep -r lico_where .", "reject"], ["Read the hostname", "reject"], ["lico: lico_where", "allow"]], "the shell command and the file are rejected, never the 'always' option"
    assert result["approvals_denied"] == 2 and result["approvals_allowed_for_our_tool"] == 1
    assert result["first_turn"]["tool_result_in_the_answer"] is True


@pytest.mark.parametrize("call,mine", [
    ({"title": "lico_where", "kind": "other"}, True),
    ({"title": "mcp__lico__lico_where", "kind": "other", "rawInput": {}}, True),
    ({"title": "Lico: LICO_WHERE", "kind": None}, True),
    ({"title": "lico_where", "kind": "other", "rawInput": {"server": "lico", "tool": "lico_where", "arguments": {}}}, True),
    ({"title": "Run grep -r lico_where .", "kind": "execute", "rawInput": {"command": "grep -r lico_where ."}}, False),
    ({"title": "lico_where", "kind": "execute"}, False),
    ({"title": "lico_where", "kind": "other", "rawInput": {"command": "rm -rf ~"}}, False),
    ({"title": "lico_where", "kind": "other", "rawInput": {"arguments": {"path": "/etc/passwd"}}}, False),
    ({"title": "lico_where", "kind": "other", "rawInput": [{"url": "http://example.invalid"}]}, False),
    ({"title": "Read lico_where.txt", "kind": "read"}, False),
    ({"title": "Edit lico_where.py", "kind": "edit"}, False),
    ({"title": "another tool", "kind": "other"}, False),
    ({}, False),
])
def test_only_a_call_of_the_one_tool_of_ours_with_no_command_path_or_text_is_allowed(call, mine):
    assert place_measure._is_our_tool(call) is mine


@pytest.mark.parametrize("key", ["command", "cmd", "script", "path", "file", "filepath", "file_path", "content", "text", "url", "query", "code"])
def test_a_call_whose_input_carries_any_of_these_keys_is_not_the_tool_of_ours(key):
    assert place_measure._is_our_tool({"title": "lico_where", "kind": "other", "rawInput": {"outer": {key.upper(): "x"}}}) is False


def test_a_third_prompt_is_never_sent(tmp_path):
    class Silent:
        stream: list = []

        def call(self, *a, **k):
            pytest.fail("a prompt was sent")

    with pytest.raises(RuntimeError, match="third prompt"):
        place_measure._prompt(Silent(), "s", [], "third", {"turns": [{}, {}]}, [])
