"""M27-P02: decision cards that reach the agents, through the real executables. A session asks a card with the tool `decision` (the real tool connection of a session in a folder), the person answers
(the socket operation of the host, or `lico decision answer` at a terminal), and the host tells the asker in its own words within seconds; the asker acknowledges with the tool. What the Rust tests prove
(the rules of the telling, the store, the tool) is not repeated: here the doors are, the clock of the host's tick, and what survives the end of the host. The program is the double of Claude."""

from __future__ import annotations

import json
import os
import pty
import subprocess
import time
from pathlib import Path

import pytest

from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir

from tests.test_board_cli import ENV, lico, ok, repo_named
from tests.adapter_helpers import argv_of, claude_host, lines_of, new_claude, records, status_of
from tests.adapter_helpers import wait_for
from tests.domain_helpers import config_of, rpc


def tool(directory, sid, **arguments):
    """One call of the tool `decision` through the connection of the session: the text of its answer and whether it was an error."""
    status, body = rpc(config_of(directory, sid), "tools/call", {"name": "decision", "arguments": arguments})
    assert status == 200, (status, body)
    result = body["result"]
    return result["content"][0]["text"], bool(result["isError"])


def asked(directory, sid, **arguments):
    text, error = tool(directory, sid, action="ask", **arguments)
    assert not error, text
    return json.loads(text)["card"]


def notice(log, sid, card):
    """The telling of `card` as the program received it, in one text, or ''."""
    found = "\n".join(records(log, sid))
    return found if f"| decision {card}]" in found else ""


def said(line):
    """All the text of one line the program received (its JSON), joined: what the program was sent."""
    def strings(value):
        if isinstance(value, str):
            yield value
        elif isinstance(value, dict):
            for item in value.values():
                yield from strings(item)
        elif isinstance(value, list):
            for item in value:
                yield from strings(item)
    return "\n".join(strings(json.loads(line)))


def get(host, work, card):
    return ok(host, "decision", "get", str(card), cwd=work)


@pytest.fixture()
def world():
    with private_dir() as directory:
        host, log, received = claude_host(directory)
        try:
            yield directory, host, log, Conn(host.socket), received
        finally:
            host.stop()


OPTIONS = json.dumps([{"id": "A", "text": "ship it", "pro": "fast", "con": "unreviewed"}, {"id": "B", "text": "wait", "pro": "safe", "con": "slow"}])


def test_an_answer_reaches_the_asker_in_seconds_and_its_acknowledgements_are_on_the_board(world):
    directory, host, log, conn, received = world
    work = repo_named(directory, "repo")
    sid, _ = new_claude(conn, cwd=str(work))
    number = asked(directory, sid, title="Ship the build?", body="tests are green", options=OPTIONS, recommend="A, it is small", request_id="r1")
    assert asked(directory, sid, title="Ship the build?", options=OPTIONS, recommend="A, it is small", request_id="r1") == number, "a retried ask is the same card"
    assert get(host, work, number)["state"] == "open" and get(host, work, number)["asker"] == sid
    text, error = tool(directory, sid, action="answer", card=str(number), option="A")
    assert error, "no action of the tool answers a card"
    assert get(host, work, number)["state"] == "open"

    began = time.time()
    answered = conn.call(op="decision.answer", dir=str(work), card=number, option="A", note="after the 3rd")
    assert answered["ok"] == 1 and answered["state"] == "answered", answered
    told = wait_for(lambda: notice(log, sid, number), timeout=8)
    assert time.time() - began < 8
    assert "chose A (ship it)" in told and 'Their note: "after the 3rd"' in told and f"card {number}, seen" in told, told
    delivery = get(host, work, number)["delivery"]
    assert delivery["state"] == "told" and delivery["told"] == 1 and delivery["ack_ms"] is None, delivery

    assert json.loads(tool(directory, sid, action="ack", card=str(number))[0])["delivery"] == "seen"
    delivery = get(host, work, number)["delivery"]
    assert delivery["state"] == "seen" and delivery["ack_ms"] >= 0, delivery
    time.sleep(1.2)
    heads = [r for r in records(log, sid) if r.startswith(">> [from lico") and f"| decision {number}]" in r]
    assert len(heads) == 1 and get(host, work, number)["delivery"]["told"] == 1, ("an acknowledged answer is not told again", heads)
    assert json.loads(tool(directory, sid, action="ack", card=str(number), kind="done")[0])["delivery"] == "done"
    assert get(host, work, number)["state"] == "done"


def test_another_session_cannot_withdraw_or_acknowledge_a_card_it_did_not_ask(world):
    directory, host, log, conn, received = world
    work = repo_named(directory, "repo")
    first, _ = new_claude(conn, cwd=str(work))
    second, _ = new_claude(conn, cwd=str(work))
    number = asked(directory, first, title="Which?", options=OPTIONS, recommend="B")
    for action in ("withdraw", "ack"):
        text, error = tool(directory, second, action=action, card=str(number))
        assert error, (action, text)
    assert get(host, work, number)["state"] == "open"
    conn.call(op="decision.answer", dir=str(work), card=number, option="B")
    wait_for(lambda: notice(log, first, number), timeout=8)
    assert not notice(log, second, number), "only the asker is told"
    assert tool(directory, second, action="ack", card=str(number))[1], "and only the asker acknowledges"


def test_a_card_with_no_live_asker_waits_and_the_answer_and_the_wait_survive_the_end_of_the_host(world):
    directory, host, log, conn, received = world
    work = repo_named(directory, "repo")
    ok(host, "board", "card", "put", "Nobody home?", "--options", '["yes","no"]', "--asker", "gone", cwd=work)
    answered = conn.call(op="decision.answer", dir=str(work), card=1, option="yes")
    assert answered["ok"] == 1, answered
    wait_for(lambda: get(host, work, 1)["delivery"]["state"] == "waiting", timeout=8)
    host.stop()                                    # killed: no goodbye
    host2, _, _ = claude_host(directory)
    try:
        after = get(host2, work, 1)
        assert after["state"] == "answered" and after["answer"]["option"] == "yes", after
        assert after["delivery"]["state"] == "waiting" and after["delivery"]["told"] == 0, after
        time.sleep(1.2)
        assert get(host2, work, 1)["delivery"]["told"] == 0, "nobody was told: nobody was there"
    finally:
        host2.stop()


def terminal_run(host, work, args, typed):
    """`lico decision ...` with a terminal for its standard input, the person typing `typed`: (code, standard output)."""
    master, slave = pty.openpty()
    proc = subprocess.Popen([str(LICO), "--socket", host.socket, *args], env=ENV, stdin=slave, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, cwd=work)
    os.close(slave)
    os.write(master, typed.encode())
    out, _ = proc.communicate(timeout=30)
    os.close(master)
    return proc.returncode, out


def test_the_command_answers_only_at_a_terminal_and_only_when_the_card_number_is_typed_again(world):
    directory, host, log, conn, received = world
    work = repo_named(directory, "repo")
    ok(host, "board", "card", "put", "Which?", "--options", '["yes","no"]', "--asker", "gone", cwd=work)
    code, out, err = lico(host, "decision", "answer", "1", "yes", cwd=work)
    assert code == 1 and out == "" and "terminal" in err, (code, out, err)
    assert get(host, work, 1)["state"] == "open", "a command with no terminal answered nothing"
    code, out = terminal_run(host, work, ["decision", "answer", "1", "yes"], "2\n")
    assert code == 1 and out == "" and get(host, work, 1)["state"] == "open", "a wrong number answered nothing"
    code, out = terminal_run(host, work, ["decision", "answer", "1", "other"], "1\n")
    assert code == 2 and json.loads(out)["error"] == "note_needed", (code, out)
    code, out = terminal_run(host, work, ["decision", "answer", "1", "yes", "--note", "go"], "1\n")
    assert code == 0 and json.loads(out)["state"] == "answered", (code, out)
    assert get(host, work, 1)["answer"]["by"] == "terminal"
    code, out, _ = lico(host, "decision", "list", "--state", "answered", cwd=work)
    assert code == 0 and [c["card"] for c in json.loads(out)["cards"]] == [1]


def test_a_new_sessions_first_input_carries_one_line_for_each_answer_that_waits_and_only_once(world):
    directory, host, log, conn, received = world
    work = repo_named(directory, "repo")
    for title in ("First?", "Second?"):
        ok(host, "board", "card", "put", title, "--options", '["yes","no"]', "--asker", "gone", cwd=work)
    for card in (1, 2):
        assert conn.call(op="decision.answer", dir=str(work), card=card, option="no")["ok"] == 1
    wait_for(lambda: all(get(host, work, c)["delivery"]["state"] == "waiting" for c in (1, 2)), timeout=8)
    sid, generation = new_claude(conn, cwd=str(work))
    assert not [r for r in records(log, sid) if "| decisions]" in r], "a new session is sent nothing of its own"
    for number, text in enumerate(("hello there", "and again"), 1):
        reply = conn.call(op="input", session=sid, generation=generation, request_id=f"first-{number}", text=text)
        assert reply["ok"] == 1, reply
        wait_for(lambda: any(text in line for line in lines_of(received)), timeout=8)
    got = [said(line) for line in lines_of(received) if "hello there" in line or "and again" in line]
    assert len(got) == 2, got
    assert got[0].count("| decisions]") == 1 and 'card 1, "First?": no' in got[0] and 'card 2, "Second?": no' in got[0] and got[0].index("| decisions]") < got[0].index("hello there"), got[0]
    assert "| decisions]" not in got[1], "the second input is as typed"


def heads_of(log, sid, card):
    """The notices of the host about `card` that the program received, one text each (the lines the log shows after the header, up to the first line that is not part of what was sent)."""
    found, current = [], None
    for record in records(log, sid):
        if record.startswith(">> [from lico") and f"| decision {card}]" in record:
            current = [record]
            found.append(current)
        elif current is not None and record.startswith(">> "):
            current.append(record)
        else:
            current = None
    return ["\n".join(lines) for lines in found]


def test_an_answer_is_told_once_a_change_as_one_line_without_the_card_an_untold_change_not_at_all_and_an_amend_reopens_without_telling_the_asker(world):
    """M27-P04 S7 (D12, D13): a delivery counts as read, so the answer is told once; a change is told as one short line into a turn that runs and never wakes an idle session; a change the person
    did not want told is only recorded; the asker's amend reopens the card, it is not told of it, and the person's new answer reaches it as one line (was <the option it was told>, now <new>)."""
    directory, host, log, conn, received = world
    work = repo_named(directory, "repo")
    end = Path(f"{received}.end")
    sid, generation = new_claude(conn, cwd=str(work))
    number = asked(directory, sid, title="Ship the build?", options=json.dumps([{"id": "A", "text": "ship it", "pro": "fast", "con": "unreviewed"}, {"id": "B", "text": "wait", "pro": "safe", "con": "late"}, {"id": "C", "text": "later", "pro": "calm", "con": "slow"}]), recommend="A")

    answered = conn.call(op="decision.answer", dir=str(work), card=number, option="A", via="window")
    assert answered["ok"] == 1 and answered["revision"] == 1, answered
    assert get(host, work, number)["answer"]["by"] == "window"
    told = wait_for(lambda: notice(log, sid, number), timeout=8)
    assert "chose A (ship it)" in told, told
    delivery = get(host, work, number)["delivery"]
    assert (delivery["state"], delivery["told"], delivery["delivered"], delivery["told_option"]) == ("told", 1, True, "A"), delivery

    # the session works on: a change is a line for a turn that runs
    assert conn.call(op="input", session=sid, generation=generation, request_id="busy-1", text="stall")["ok"] == 1
    wait_for(lambda: "stalling" in records(log, sid))
    changed = conn.call(op="decision.change", dir=str(work), card=number, option="B", note="the tests were old", via="window")
    assert changed["ok"] == 1 and changed["revision"] == 2 and changed["answer"]["option"] == "B", changed
    line = f"Decision {number} changed by the owner: was A, now B. Note: the tests were old."
    wait_for(lambda: any(line in r for r in heads_of(log, sid, number)), timeout=8)
    heads = heads_of(log, sid, number)
    assert len(heads) == 2 and sum("Your card" in r for r in heads) == 1, ("the card was told once; the change is a line, not the card", heads)
    change = [r for r in heads if line in r][0]
    assert "Your card" not in change and "Act on it" not in change and "Ship the build?" not in change, change
    delivery = get(host, work, number)["delivery"]
    assert (delivery["told"], delivery["change_due"], delivery["told_option"]) == (2, False, "B"), delivery
    earlier = get(host, work, number)["earlier"]
    assert [e["option"] for e in earlier] == ["A"] and get(host, work, number)["revision"] == 2, "the first answer stays readable"

    # a change the person did not want told: recorded, never told
    quiet = conn.call(op="decision.change", dir=str(work), card=number, option="C", tell=False, via="window")
    assert quiet["ok"] == 1 and quiet["changed_untold"] is True and quiet["delivery"]["change_due"] is False, quiet
    time.sleep(1.2)
    assert len(heads_of(log, sid, number)) == 2 and get(host, work, number)["delivery"]["told"] == 2, "an unticked change tells nothing"

    # the asker takes the card back: it is open, nobody is told, and an idle session is not woken by the new answer
    end.touch()
    wait_for(lambda: status_of(conn, sid)["activity"] == "idle")
    text, error = tool(directory, sid, action="amend", card=str(number), note="I read the old tests")
    assert not error and json.loads(text)["state"] == "open", (text, error)
    after = get(host, work, number)
    assert after["state"] == "open" and after["answer"] is None and after["amend_note"] == "I read the old tests" and len(after["earlier"]) == 3, after
    conn.call(op="decision.answer", dir=str(work), card=number, option="A", note="now with the right tests", via="window")
    assert get(host, work, number)["delivery"]["change_due"] is True
    time.sleep(1.2)
    assert len(heads_of(log, sid, number)) == 2 and not any("amend" in r.lower() for r in heads_of(log, sid, number)), "neither the amend nor the new answer woke the idle session"

    # the next turn that runs carries the one line: was B (what it was told), now A
    end.unlink()
    assert conn.call(op="input", session=sid, generation=generation, request_id="busy-2", text="stall")["ok"] == 1
    line = f"Decision {number} changed by the owner: was B, now A. Note: now with the right tests."
    wait_for(lambda: any(line in r for r in heads_of(log, sid, number)), timeout=8)
    assert len(heads_of(log, sid, number)) == 3 and sum("Your card" in r for r in heads_of(log, sid, number)) == 1
    end.touch()
    wait_for(lambda: status_of(conn, sid)["activity"] == "idle")


def test_a_question_left_in_the_text_is_told_once_to_go_on_the_dashboard_and_the_agent_knows_the_dashboard_from_the_start(world):
    """M31-P15: the person had to write each time that a question belongs on the Dashboard."""
    directory, _, log, conn, received = world
    work = repo_named(directory, "repo")
    sid, generation = new_claude(conn, cwd=str(work))
    argv = wait_for(lambda: [a for a in argv_of(received) if "stream-json" in a])[-1]
    note = argv[argv.index("--append-system-prompt") + 1]
    assert "Dashboard" in note and "대시보드" in note and "mcp__lico__decision" in note, note
    turns = 0

    def say(words):
        nonlocal turns
        turns += 1
        before = ended()
        assert conn.call(op="input", session=sid, generation=generation, request_id=f"say-{turns}", text="say:" + json.dumps([words]))["ok"] == 1
        wait_for(lambda: ended() > before and status_of(conn, sid)["activity"] == "idle")

    def ended():
        return sum(r == "[turn completed]" for r in records(log, sid))

    def reminders():
        return sum(r.startswith(">> [from lico") and "| dashboard]" in r for r in records(log, sid))

    say("고쳤습니다. 검사가 모두 통과했습니다.")
    assert reminders() == 0, "a report asks for nothing"
    say("두 가지 방법이 있습니다.\nA. 지금\nB. 나중에\n어느 쪽으로 진행할까요?")
    wait_for(lambda: reminders() == 1 and status_of(conn, sid)["activity"] == "idle")
    say("Should I push it now?")
    wait_for(lambda: reminders() == 2 and status_of(conn, sid)["activity"] == "idle")
    number = asked(directory, sid, title="Push it?", options=OPTIONS, recommend="A, it is ready")
    say("The card is up. Should I push it now?")
    assert reminders() == 2, ("a session whose card is open is told nothing", number)
    status, body = rpc(config_of(directory, sid), "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}})
    assert status == 200 and body["result"]["instructions"].startswith("`decision` is the Dashboard (대시보드)"), "where the person decides comes first"
