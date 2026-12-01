"""M25-P28c step 0: the measure that asks the real agy to call the tool `bot` through the relay of a private test host (lico_measure/bot_tool_measure.py).

The real program is never started here: the measure runs against a second double of `agy acp` (the same one the host runs as its own program) that starts the stdio server it is given and calls
the tool when the prompt says `tool:{...}`. So what is proved is the shape of the measure: a private host, the entry it gives its program passed to the "real" one, a turn in the Bots place, a pin by the
host, the same conversation loaded again in the folder of the pin with the new entry, a second turn, no third, nothing allowed but our one tool, and the words that only the host can say coming back.
Whether the real model does the same is the measure's own result, run on the owner's word."""

import json
import os
import stat
import sys
from argparse import Namespace
from pathlib import Path

import pytest

from lico_measure import bot_tool_measure as m
from lico_measure.rig import REPO

ADAPTERS = REPO / "src" / "host" / "adapters"
FIXTURE = REPO / "tests" / "fixtures" / "agy_acp" / "turn_with_permission.json"


@pytest.fixture(autouse=True)
def umask_kept():
    """The measure sets a private umask for the files it writes; the next test of the worker must not inherit it."""
    old = os.umask(0o022)
    yield
    os.umask(old)


def the_double(received: Path):
    def program_of(_root):
        return [sys.executable, "-I", str(ADAPTERS / "agy" / "simulator.py"), "--received", str(received), "--fixture", str(FIXTURE), "--reads", "yes", "acp"], {"PATH": os.environ["PATH"]}
    return program_of


def call(title="mcp_lico_bot", kind="other", raw=None):
    return {"title": title, "kind": kind, "rawInput": {"action": "status"} if raw is None else raw}


def permission(tool_call, options=("allow_once", "reject_once")):
    return {"id": 7, "method": "session/request_permission", "params": {"toolCall": tool_call, "options": [{"optionId": kind + "-id", "kind": kind} for kind in options]}}


def test_a_call_is_ours_only_when_it_names_the_tool_bot_of_lico_and_has_no_argument_but_action():
    assert m.is_our_tool(call())
    assert m.is_our_tool(call(title="bot", raw={"action": "status"}) | {"server": "lico"}), "the server may be named elsewhere in the call"
    assert not m.is_our_tool(call(raw={"action": "status", "command": "ls"})), "an argument that can carry a command"
    assert not m.is_our_tool(call(raw={"action": "pin", "dir": "/tmp/x"})), "a folder is not asked in this measure"
    assert not m.is_our_tool(call(kind="execute")) and not m.is_our_tool(call(kind="read")) and not m.is_our_tool(call(kind="edit"))
    assert not m.is_our_tool(call(title="mcp_other_tool")), "another server's tool"
    assert not m.is_our_tool(call(title="run_command")), "a shell command"


def test_only_our_tool_is_allowed_and_everything_else_the_program_asks_is_denied_and_counted():
    approvals: list = []
    handle = m.decide(approvals)
    allowed = handle(permission(call()))
    assert allowed == {"id": 7, "result": {"outcome": {"outcome": "selected", "optionId": "allow_once-id"}}}
    denied = handle(permission(call(title="run_command", kind="execute", raw={"command": "ls"})))
    assert denied == {"id": 7, "result": {"outcome": {"outcome": "selected", "optionId": "reject_once-id"}}}
    nothing = handle(permission(call(title="run_command", kind="execute"), options=("allow_once",)))
    assert nothing["result"]["outcome"] == {"outcome": "cancelled"}, "no way to say no is a cancel, never a yes"
    assert [(a["allowed"]) for a in approvals] == [True, False, False]
    assert handle({"id": 9, "method": "fs/read_text_file", "params": {}})["error"]["code"] == -32601, "a file or a terminal is not offered"


def test_the_object_the_program_copied_is_found_in_its_words_and_nothing_else_is():
    text = 'Here it is: {"place": "bots", "pinned": false, "pin_into": "/p/x", "nested": {"a": 1}}\nIt says the Bots place.'
    assert m.first_status(text) == {"place": "bots", "pinned": False, "pin_into": "/p/x", "nested": {"a": 1}}
    assert m.first_status('{"other": 1} then {"place": "bot"}') == {"place": "bot"}, "the first object that has a place"
    assert m.first_status("NONE") is None and m.first_status("{broken") is None and m.first_status('{"a": 1}') is None


def test_a_third_prompt_is_never_sent():
    result = {"turns": [{}, {}], "approvals": []}
    with pytest.raises(RuntimeError, match="third prompt"):
        m._prompt(object(), "c", "text", "third", result)


def test_the_measure_does_not_run_without_the_billing_word_and_makes_nothing(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(m, "run", lambda *a, **k: pytest.fail("a turn would have been started"))
    code = m.main(Namespace(accept_billing=False, out=str(tmp_path / "out"), provider_bin=None))
    assert code == 2 and not (tmp_path / "out").exists()
    assert "--accept-billing" in capsys.readouterr().err


def test_the_command_line_registers_the_measure_and_hands_it_the_folder_the_program_and_the_billing_word_as_typed(tmp_path, monkeypatch, capsys):
    from lico_measure import __main__ as cli

    seen = []
    monkeypatch.setattr(m, "run", lambda out, agy_bin=None, program_of=None: seen.append((str(out), agy_bin)) or {"second_turn": {"stop": "end_turn"}, "conversation": "c"})
    out = tmp_path / "out"
    monkeypatch.setattr(sys, "argv", ["lico_measure", "bot-tool-measure", "--out", str(out)])
    assert cli.main() == 2 and seen == [], "without the billing word nothing is run, whatever else is typed"
    monkeypatch.setattr(sys, "argv", ["lico_measure", "bot-tool-measure", "--out", str(out), "--provider-bin", "/x/agy", "--accept-billing"])
    assert cli.main() == 0 and seen == [(str(out), "/x/agy")], "the folder and the program are handed on as typed"
    assert json.loads(capsys.readouterr().out)["conversation"] == "c"


def test_a_dry_run_reaches_the_host_in_the_bots_place_and_again_after_the_pin_with_two_prompts_and_nothing_allowed_but_the_tool(tmp_path):
    received = tmp_path / "real_received.txt"
    out = tmp_path / "out"
    result = m.run(out, program_of=the_double(received))
    assert result["steps"]["first_entry"] == {"names": ["lico"], "relay_role": "mcp-stdio"}, result["steps"]
    assert result["steps"]["pin"]["ok"] == 1 and result["steps"]["pin"]["moved"] is True, result["steps"]
    first, second = result["first_turn"], result["second_turn"]
    assert (first["place_is_bots"], first["path_only_the_host_knows_came_back"], first["stop"]) == (True, True, "end_turn"), first
    assert (second["place_is_a_pinned_bot"], second["address_made_by_the_pin_came_back"], second["folder_of_the_pin_came_back"], second["stop"]) == (True, True, True, "end_turn"), second
    assert second["status"]["address"].startswith("lico://bot/"), second
    assert len(result["turns"]) == 2 and (result["approvals_denied"], result["approvals_allowed_for_our_tool"]) == (0, 0), result
    # what the "real" program was sent: a new conversation and a prompt, then a load of the SAME conversation in another folder with the entry the host gave after the pin and a prompt; no third prompt
    messages = [json.loads(line) for line in received.read_text().splitlines()]
    starts = [x for x in messages if "argv" in x]
    methods = [x["method"] for x in messages if x.get("method") in ("session/new", "session/load", "session/prompt")]
    assert methods == ["session/new", "session/prompt", "session/load", "session/prompt"], methods
    assert len(starts) == 2 and starts[0]["cwd"] != starts[1]["cwd"], "the program was started twice, the second time in the folder of the pin"
    new = next(x for x in messages if x.get("method") == "session/new")["params"]
    load = next(x for x in messages if x.get("method") == "session/load")["params"]
    assert load["sessionId"] == result["conversation"] and load["cwd"] != new["cwd"], "the same conversation, loaded in another folder"
    assert [s["name"] for s in new["mcpServers"]] == ["lico"] and [s["name"] for s in load["mcpServers"]] == ["lico"]
    for name in ("bot_tool_result.json", "bot_tool_transcript.txt"):
        assert stat.S_IMODE((out / name).stat().st_mode) == 0o600, f"{name} is for the owner only"
