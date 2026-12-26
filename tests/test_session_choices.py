"""M25-P14a: `session.choices` and `session.choose`, the model and the effort of a live session, tried for Claude, Codex and agy with the doubles of their programs
(`src/host/adapters/*/simulator.py`), never the real ones. What the doubles do is what the real programs did when they were asked in a private empty home, without a sign-in
(`doc/plans/202611/20261127/20261127_06_M25-P14_model_and_effort_picker_plan.md`, Findings). Not verified here, and the owner's gate G3: that a real turn after a switch
runs on the new model and effort.
"""

import json
import sys
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_agy_session import agy_host, folder_in, new_agy, records as agy_records, say, status_of as agy_status
from tests.test_agy_session import lines_of as agy_lines
from tests.adapter_helpers import argv_of, claude_host, new_claude, records as claude_records, status_of as claude_status
from tests.adapter_helpers import lines_of as claude_lines
from tests.adapter_helpers import codex_host, sent as codex_sent, wait_for
from tests.account_helpers import hard_stop, registered


def control_requests(received):
    out = []
    for line in claude_lines(received):
        if line.startswith("{"):
            message = json.loads(line)
            if message.get("type") == "control_request" and message["request"]["subtype"] in ("set_model", "apply_flag_settings"):
                out.append(message)
    return out


def config_requests(received):
    return [m["params"] for m in agy_lines(received) if m.get("method") == "session/set_config_option"]


def test_a_claude_session_switches_its_model_and_effort_through_the_pipe_and_keeps_the_choice_for_a_restart():
    with private_dir() as directory:
        host, log, received = claude_host(directory)
        try:
            conn = Conn(host.socket)
            sid, gen = new_claude(conn, mode="default")
            wait_for(lambda: len(argv_of(received)) >= 1)
            first = conn.call(op="session.choices", session=sid)
            assert first["ok"] == 1 and v1.validate_response("session.choices", first) == [], first
            ids = [m["id"] for m in first["models"]]
            assert ids == ["default", "opus", "fable", "sonnet", "haiku"], "what the program itself says it offers, in its order (its help names three of these and not Haiku)"
            assert first["efforts"] == ["low", "medium", "high", "xhigh", "max"], "the strongest too: a running program takes it"
            assert first["models"][4]["efforts"] == ["low", "medium", "high", "xhigh", "max"]
            assert (first["provider"], first["model"], first["effort"], first["ready"], first["busy"]) == ("claude", "default", "high", True, False), "nobody chose an effort: the one the program works with is said"
            # what may be written after `/`, and the orchestration, as the program itself named them (M31-P07y)
            assert [c["insert"] for c in first["commands"]] == ["/compact", "/review"] and first["ultracode"] is False, first
            # the model
            made = conn.call(op="session.choose", session=sid, generation=gen, model="sonnet")
            assert made["ok"] == 1 and made["model"] == "sonnet" and v1.validate_response("session.choose", made) == [], made
            sent_to_program = control_requests(received)
            assert len(sent_to_program) == 1 and sent_to_program[0]["request"] == {"subtype": "set_model", "model": "sonnet"}
            assert sent_to_program[0]["request_id"].startswith("lico-opt-")
            assert "[model: sonnet]" in claude_records(log, sid)
            assert conn.call(op="session.choices", session=sid)["model"] == "sonnet"
            # the effort, and what is not live or not known is not sent at all
            assert conn.call(op="session.choose", session=sid, generation=gen, effort="high")["effort"] == "high"
            assert control_requests(received)[-1]["request"] == {"subtype": "apply_flag_settings", "settings": {"effortLevel": "high"}}
            for refused, code in (("turbo", "option_unavailable"), ("High", "bad_request")):
                assert conn.call(op="session.choose", session=sid, generation=gen, effort=refused)["error"] == code, refused
            assert len(control_requests(received)) == 2, "a refused choice sends nothing to the program"
            on = conn.call(op="session.choose", session=sid, generation=gen, ultracode=True)
            assert on["ok"] == 1 and on["ultracode"] is True and v1.validate_response("session.choose", on) == [], on
            assert control_requests(received)[-1]["request"] == {"subtype": "apply_flag_settings", "settings": {"ultracode": True}}
            assert conn.call(op="session.choose", session=sid, generation=gen, ultracode="on")["error"] == "bad_request"
            # a refusal of the program: its words are in the transcript, the choice is not kept
            refused = conn.call(op="session.choose", session=sid, generation=gen, model="broken-model")
            assert refused["ok"] == 0 and refused["error"] == "option_unavailable"
            assert any(l.startswith("[model not changed] There is no model named broken-model") for l in claude_records(log, sid))
            assert conn.call(op="session.choices", session=sid)["model"] == "sonnet"
            # the program's own choice again: no model in the request
            assert conn.call(op="session.choose", session=sid, generation=gen, model="default")["model"] == "default"
            assert control_requests(received)[-1]["request"] == {"subtype": "set_model"}
            # the choice is in the settings: a restart (a change of the permission mode) starts the program with it
            conn.call(op="session.choose", session=sid, generation=gen, model="opus", effort="low")
            switched = conn.call(op="session.mode", session=sid, generation=gen, mode="auto")
            assert switched["ok"] == 1, switched
            wait_for(lambda: len(argv_of(received)) >= 2)
            argv = argv_of(received)[-1]
            assert argv[argv.index("--model") + 1] == "opus" and argv[argv.index("--effort") + 1] == "low", argv
            assert json.loads(argv[argv.index("--settings") + 1])["ultracode"] is True, "the orchestration is a word of the running program only: the host asks for it again at each start"
        finally:
            host.stop()


def test_a_claude_session_in_a_turn_keeps_the_choice_for_its_end_and_a_session_with_no_program_of_a_provider_has_none():
    with private_dir() as directory:
        host, log, received = claude_host(directory)
        try:
            conn = Conn(host.socket)
            sid, gen = new_claude(conn, mode="default")
            wait_for(lambda: len(argv_of(received)) >= 1)
            conn.call(op="input", session=sid, generation=gen, request_id="t1", text="fixture")
            wait_for(lambda: claude_status(conn, sid).get("approvals"))
            kept = conn.call(op="session.choose", session=sid, generation=gen, model="sonnet", effort="low")
            assert kept["ok"] == 1 and v1.validate_response("session.choose", kept) == [], kept
            assert (kept["busy"], kept["model"], kept["chosen_next"]) == (True, "default", {"model": "sonnet", "effort": "low"}), "it is said what runs now and what comes after the turn"
            status = conn.call(op="status")
            assert v1.validate_response("status", status) == [] and claude_status(conn, sid)["chosen_next"] == kept["chosen_next"]
            assert conn.call(op="session.choose", session=sid, generation=gen, effort="turbo")["error"] == "option_unavailable", "checked now, and not at the end of the turn"
            assert control_requests(received) == [], "nothing is asked of the program under its turn"
            assert conn.call(op="session.choose", session=sid, generation=gen + 5, model="sonnet")["error"] == "stale_generation"
            assert conn.call(op="session.choose", session="s00000000", generation=1, model="sonnet")["error"] == "unknown_session"
            def answered_all():                                                     # the turn of the fixture asks more than once
                now = claude_status(conn, sid)
                for asked in now.get("approvals", []):
                    conn.call(op="approval.answer", session=sid, generation=gen, approval_id=asked["approval_id"], answer="deny")
                return now["activity"] == "idle"
            wait_for(answered_all)
            told = wait_for(lambda: (lambda r: r if len(r) == 2 else None)(control_requests(received)))
            assert [r["request"] for r in told] == [{"subtype": "set_model", "model": "sonnet"}, {"subtype": "apply_flag_settings", "settings": {"effortLevel": "low"}}], "as soon as the turn has ended"
            wait_for(lambda: "chosen_next" not in claude_status(conn, sid))
            now = conn.call(op="session.choices", session=sid)
            assert (now["model"], now["effort"], now["busy"]) == ("sonnet", "low", False) and "chosen_next" not in now, now
            assert claude_records(log, sid)[-2:] == ["[model: sonnet]", "[effort: low]"]
            made = conn.call(op="session.create", kind="synthetic")
            assert conn.call(op="session.choices", session=made["session"])["error"] == "option_unavailable", "a session that is no provider's has no picker"
            assert conn.call(op="session.choose", session=made["session"], generation=made["generation"], model="sonnet")["error"] == "option_unavailable"
        finally:
            host.stop()


def test_a_request_of_the_wrong_shape_is_refused_by_both_doors_before_any_session_is_asked():
    with private_dir() as directory:
        host, log, received = claude_host(directory)
        try:
            conn = Conn(host.socket)
            sid, gen = new_claude(conn, mode="default")
            for bad in ({}, {"model": "bad model!"}, {"effort": "x1"}, {"model": ""}, {"model": "a", "surprise": 1}, {"model": 5}):
                assert conn.call(op="session.choose", session=sid, generation=gen, **bad)["error"] == "bad_request", bad
            assert conn.call(op="session.choose", session=sid, model="sonnet")["error"] == "bad_request", "a generation is required"
            assert conn.call(op="session.choices", session=sid, extra=1)["error"] == "bad_request"
            assert v1.validate_request("session.choose", {"op": "session.choose", "session": sid, "generation": gen, "model": "sonnet", "effort": "low"}) == []
            assert v1.validate_request("session.choose", {"op": "session.choose", "session": sid, "generation": gen, "effort": "Low"}) != []
            assert v1.validate_request("session.choices", {"op": "session.choices", "session": sid}) == []
            assert control_requests(received) == []
        finally:
            host.stop()


def test_the_command_line_asks_and_switches_and_a_usage_error_shows_the_usage_table():
    with private_dir() as directory:
        host, log, received = claude_host(directory)
        try:
            conn = Conn(host.socket)
            sid, gen = new_claude(conn, mode="default")
            wait_for(lambda: len(argv_of(received)) >= 1)
            shown = cli(host, "session", "choices", sid)
            assert shown.returncode == 0, shown.stderr
            body = json.loads(shown.stdout)
            assert body["provider"] == "claude" and v1.validate_response("session.choices", body) == []
            done = cli(host, "session", "choose", sid, "--model", "fable", "--effort", "medium")
            assert done.returncode == 0, done.stderr
            assert (json.loads(done.stdout)["model"], json.loads(done.stdout)["effort"]) == ("fable", "medium")
            for args in (("choose", sid), ("choose", sid, "--bogus", "1"), ("choose", sid, "--model"), ("choices", sid, "extra")):
                bad = cli(host, "session", *args)
                assert bad.returncode == 1 and "session choices ID | choose ID" in bad.stderr, (args, bad.stderr)
            assert cli(host, "session", "choose", "s00000000", "--model", "x").returncode == 2
        finally:
            host.stop()


def test_a_codex_session_lists_what_its_program_offers_and_every_turn_after_a_choice_carries_it():
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn = Conn(host.socket)
            created = conn.call(op="session.create", kind="codex", mode="auto")
            sid, gen = created["session"], created["generation"]
            first = wait_for(lambda: (lambda r: r if r.get("ready") else None)(conn.call(op="session.choices", session=sid)))
            assert v1.validate_response("session.choices", first) == [], first
            assert [m["id"] for m in first["models"]] == ["sim-large", "sim-mini"], "the hidden one is not offered"
            assert first["models"][1]["efforts"] == ["low", "medium"] and first["efforts"] == ["low", "medium", "high", "xhigh", "max", "ultra"]
            assert (first["provider"], first["effort"]) == ("codex", "medium"), "nobody chose one: what the program says it runs with (M31-P07y)"
            assert codex_status(conn, sid)["effort"] == "medium" and "chosen_effort" not in codex_status(conn, sid)
            commands = wait_for(lambda: conn.call(op="session.choices", session=sid).get("commands"))
            assert [c["insert"] for c in commands] == ["/goal", "/compact", "$draw"], ("the commands that the host carries out, and no skill that is switched off (M31-P13)", commands)
            conn.call(op="input", session=sid, generation=gen, request_id="c1", text="hello")
            turn = wait_for(lambda: [m["params"] for m in codex_sent(received) if m.get("method") == "turn/start"])[0]
            assert "model" not in turn and "effort" not in turn, "no choice: the program's own"
            wait_for(lambda: codex_status(conn, sid).get("activity") == "idle")
            for bad, code in ((dict(model="nowhere"), "option_unavailable"), (dict(model="sim-mini", effort="high"), "option_unavailable"), (dict(effort="turbo"), "option_unavailable")):
                assert conn.call(op="session.choose", session=sid, generation=gen, **bad)["error"] == code, bad
            made = conn.call(op="session.choose", session=sid, generation=gen, model="sim-mini", effort="medium")
            assert made["ok"] == 1 and (made["model"], made["effort"]) == ("sim-mini", "medium"), made
            conn.call(op="input", session=sid, generation=gen, request_id="c2", text="again")
            turns = wait_for(lambda: (lambda t: t if len(t) == 2 else None)([m["params"] for m in codex_sent(received) if m.get("method") == "turn/start"]))
            assert (turns[1]["model"], turns[1]["effort"]) == ("sim-mini", "medium"), turns[1]
            wait_for(lambda: codex_status(conn, sid).get("activity") == "idle")
            assert conn.call(op="session.choose", session=sid, generation=gen, effort="low")["effort"] == "low", "the effort alone is for the model it runs on"
            # chosen while a turn runs: the turn after it carries it (M33-P05)
            conn.call(op="input", session=sid, generation=gen, request_id="c3", text="stall")
            wait_for(lambda: conn.call(op="session.choices", session=sid)["busy"])
            assert conn.call(op="session.choose", session=sid, generation=gen, model="sim-large", effort="high")["chosen_next"] == {"model": "sim-large", "effort": "high"}
            assert codex_status(conn, sid)["chosen_model"] == "sim-mini", "what runs now is said as it is"
            Path(f"{received}.end").touch()
            wait_for(lambda: codex_status(conn, sid).get("activity") == "idle" and "chosen_next" not in codex_status(conn, sid))
            conn.call(op="input", session=sid, generation=gen, request_id="c4", text="after")
            last = wait_for(lambda: (lambda t: t[3] if len(t) == 4 else None)([m["params"] for m in codex_sent(received) if m.get("method") == "turn/start"]))
            assert (last["model"], last["effort"]) == ("sim-large", "high"), last
        finally:
            host.stop()


def test_a_claude_session_that_is_not_connected_lists_what_the_program_says_it_offers_with_haiku_and_takes_a_choice():
    """M25-P14e: a session of a host that was restarted is disconnected, and has no program to ask; the host asks the program for itself, once, in a private empty home, and keeps the answer."""
    with private_dir() as directory:
        host, log, received = claude_host(directory)
        try:
            first = Conn(host.socket)
            sid, gen = new_claude(first, mode="default")
            first.call(op="input", session=sid, generation=gen, request_id="first", text="hello")        # the double names its session at the first input
            wait_for(lambda: registered(directory).get(sid, {}).get("provider_session"))
        finally:
            hard_stop(host)
        host, log, received = claude_host(directory)
        try:
            conn = Conn(host.socket)
            assert claude_status(conn, sid)["state"] == "disconnected"
            starts = len(argv_of(received))
            listed = conn.call(op="session.choices", session=sid)
            assert v1.validate_response("session.choices", listed) == [], listed
            assert [m["id"] for m in listed["models"]] == ["default", "opus", "fable", "sonnet", "haiku"] and listed["ready"] is True, listed
            assert len(argv_of(received)) == starts + 1, "the program was started once, to be asked"
            asked = argv_of(received)[-1]
            assert "--input-format" in asked and "--resume" not in asked and "--model" not in asked and "--permission-prompt-tool" not in asked, asked
            assert conn.call(op="session.choices", session=sid)["models"] == listed["models"]
            assert len(argv_of(received)) == starts + 1, "the answer is kept: a window opened again does not start the program again"
            made = conn.call(op="session.choose", session=sid, generation=gen, model="haiku", effort="low")
            assert made["ok"] == 1 and (made["model"], made["effort"]) == ("haiku", "low"), made
            assert not control_requests(received), "nothing is sent to a program that is not running: the next start applies the choice"
        finally:
            host.stop()


def test_a_codex_session_that_is_not_connected_lists_what_the_program_says_it_offers_and_takes_a_choice():
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn = Conn(host.socket)
            created = conn.call(op="session.create", kind="codex", mode="auto")
            sid, gen = created["session"], created["generation"]
            wait_for(lambda: registered(directory).get(sid, {}).get("provider_session"))
        finally:
            hard_stop(host)
        host, log, received = codex_host(directory)
        try:
            conn = Conn(host.socket)
            assert codex_status(conn, sid)["state"] == "disconnected"
            asked_before = len([m for m in codex_sent(received) if m.get("method") == "model/list"])
            listed = conn.call(op="session.choices", session=sid)
            assert v1.validate_response("session.choices", listed) == [], listed
            assert listed["ready"] is True and [m["id"] for m in listed["models"]] == ["sim-large", "sim-mini"], listed
            assert len([m for m in codex_sent(received) if m.get("method") == "model/list"]) == asked_before + 1, "asked once, by the host for itself"
            conn.call(op="session.choices", session=sid)
            assert len([m for m in codex_sent(received) if m.get("method") == "model/list"]) == asked_before + 1, "kept"
            made = conn.call(op="session.choose", session=sid, generation=gen, model="sim-mini", effort="medium")
            assert made["ok"] == 1 and (made["model"], made["effort"]) == ("sim-mini", "medium"), made
            assert conn.call(op="session.choose", session=sid, generation=gen, model="sim-mini", effort="high")["error"] == "option_unavailable", "the efforts of the model it is for"
            made = conn.call(op="session.choose", session=sid, generation=gen, model="sim-large", effort="ultra")
            assert made["ok"] == 1 and made["effort"] == "ultra", made
        finally:
            hard_stop(host)
        host, log, received = codex_host(directory)                                  # the choice is a setting of the session: it is there after one more start of the host (M31-P07y)
        try:
            conn = Conn(host.socket)
            assert (codex_status(conn, sid)["chosen_model"], codex_status(conn, sid)["chosen_effort"]) == ("sim-large", "ultra")
            back = conn.call(op="session.resume", session=sid, generation=gen)
            assert back["ok"] == 1, back
            assert conn.call(op="input", session=sid, generation=back["generation"], request_id="after", text="hello")["ok"] == 1
            turn = wait_for(lambda: [m["params"] for m in codex_sent(received) if m.get("method") == "turn/start"])[-1]
            assert (turn["model"], turn["effort"]) == ("sim-large", "ultra"), turn
        finally:
            host.stop()


def test_what_a_live_claude_session_said_is_given_to_the_session_that_is_not_connected_without_asking_the_program_again():
    with private_dir() as directory:
        host, log, received = claude_host(directory)
        try:
            first = Conn(host.socket)
            sid, gen = new_claude(first, mode="default")
            first.call(op="input", session=sid, generation=gen, request_id="first", text="hello")
            wait_for(lambda: registered(directory).get(sid, {}).get("provider_session"))
        finally:
            hard_stop(host)
        host, log, received = claude_host(directory)
        try:
            conn = Conn(host.socket)
            assert claude_status(conn, sid)["state"] == "disconnected"
            live, _ = new_claude(conn, mode="default")
            said = wait_for(lambda: (lambda r: r if r.get("source") == "program" else None)(conn.call(op="session.choices", session=live)))
            assert "haiku" in [m["id"] for m in said["models"]], "the program names Haiku itself"
            started = len(argv_of(received))
            listed = conn.call(op="session.choices", session=sid)
            assert [m["id"] for m in listed["models"]] == [m["id"] for m in said["models"]] and listed["source"] == "asked", listed
            assert len(argv_of(received)) == started, "the live session had said it: the program is not started again to be asked"
        finally:
            host.stop()


def test_what_a_live_codex_session_said_is_given_to_the_session_that_is_not_connected_without_asking_the_program_again():
    with private_dir() as directory:
        host, log, received = codex_host(directory)
        try:
            conn = Conn(host.socket)
            sid = conn.call(op="session.create", kind="codex", mode="auto")["session"]
            wait_for(lambda: registered(directory).get(sid, {}).get("provider_session"))
        finally:
            hard_stop(host)
        host, log, received = codex_host(directory)
        try:
            conn = Conn(host.socket)
            assert codex_status(conn, sid)["state"] == "disconnected"
            live = conn.call(op="session.create", kind="codex", mode="auto")["session"]
            said = wait_for(lambda: (lambda r: r if r.get("ready") else None)(conn.call(op="session.choices", session=live)))
            assert said["source"] == "program"
            asked = len([m for m in codex_sent(received) if m.get("method") == "model/list"])
            listed = conn.call(op="session.choices", session=sid)
            assert [m["id"] for m in listed["models"]] == [m["id"] for m in said["models"]] and listed["source"] == "asked", listed
            assert len([m for m in codex_sent(received) if m.get("method") == "model/list"]) == asked, "the live session had said it: the program is not started again to be asked"
        finally:
            host.stop()


def codex_status(conn, sid):
    return [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]


def test_an_agy_session_switches_its_model_then_its_level_with_the_program_s_own_option_and_a_prompt_runs_on_them():
    with private_dir() as directory:
        folder = folder_in(directory)
        host, log, received = agy_host(directory)
        try:
            conn = Conn(host.socket)
            sid, gen = new_agy(conn, folder, mode="auto")
            first = wait_for(lambda: (lambda r: r if r.get("ready") else None)(conn.call(op="session.choices", session=sid)))
            assert v1.validate_response("session.choices", first) == [], first
            by_id = {m["id"]: m["efforts"] for m in first["models"]}
            assert by_id == {"gemini-4-neon": ["low", "medium", "high", "xhigh"], "gemini-4-carbon": ["low", "medium", "high"], "gpt-sim-fixed": []}, by_id
            assert (first["provider"], first["model"], first["effort"]) == ("agy", "gemini-4-neon", "high")
            # a level the model does not take is refused by the host, and nothing is sent
            assert conn.call(op="session.choose", session=sid, generation=gen, model="gemini-4-carbon", effort="xhigh")["error"] == "option_unavailable"
            assert conn.call(op="session.choose", session=sid, generation=gen, model="nowhere")["error"] == "option_unavailable"
            assert config_requests(received) == []
            made = conn.call(op="session.choose", session=sid, generation=gen, model="gemini-4-carbon", effort="low")
            assert made["ok"] == 1 and (made["model"], made["effort"]) == ("gemini-4-carbon", "low"), made
            assert agy_status(conn, sid)["model"] == "gemini-4-carbon-low", "the header of the session says what the program runs on now, as the program says it"
            sent_to_program = config_requests(received)
            assert [(p["configId"], p["value"]) for p in sent_to_program] == [("model", "gemini-4-carbon"), ("thought_level", "low")], "the model first, then the level"
            assert all(p["sessionId"] for p in sent_to_program)
            assert agy_records(log, sid).count("[model: gemini-4-carbon]") == 1 and agy_records(log, sid).count("[effort: low]") == 1
            say(conn, sid, gen, "p1", "model?")
            wait_for(lambda: "on: gemini-4-carbon/low" in "".join(agy_records(log, sid)))
            wait_for(lambda: agy_status(conn, sid).get("activity") == "idle")
            # the level alone; and a model with one fixed level: the program drops the level, and the answer says so
            assert conn.call(op="session.choose", session=sid, generation=gen, effort="medium")["effort"] == "medium"
            assert agy_status(conn, sid)["model"] == "gemini-4-carbon-medium"
            fixed = conn.call(op="session.choose", session=sid, generation=gen, model="gpt-sim-fixed")
            assert (fixed["model"], fixed["effort"]) == ("gpt-sim-fixed", None), fixed
            assert agy_status(conn, sid)["model"] == "gpt-sim-fixed"
            assert conn.call(op="session.choose", session=sid, generation=gen, effort="low")["error"] == "option_unavailable", "the fixed model takes none"
        finally:
            host.stop()


def test_an_agy_session_in_a_turn_keeps_the_switch_and_the_program_is_asked_for_it_when_the_turn_is_over():
    with private_dir() as directory:
        folder = folder_in(directory)
        host, log, received = agy_host(directory)
        try:
            conn = Conn(host.socket)
            sid, gen = new_agy(conn, folder, mode="auto")
            wait_for(lambda: conn.call(op="session.choices", session=sid).get("ready"))
            say(conn, sid, gen, "s1", "stall")
            wait_for(lambda: "stalling" in "".join(agy_records(log, sid)))
            assert conn.call(op="session.choose", session=sid, generation=gen, effort="low")["chosen_next"] == {"effort": "low"}
            assert config_requests(received) == []
            Path(str(received) + ".end").write_text("")
            wait_for(lambda: agy_status(conn, sid).get("activity") == "idle" and "chosen_next" not in agy_status(conn, sid))
            assert [p["value"] for p in config_requests(received)] == ["low"]
            assert conn.call(op="session.choices", session=sid)["effort"] == "low"
        finally:
            host.stop()
