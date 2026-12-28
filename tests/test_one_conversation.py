"""The owner's rule (2026-12-28, M33-P34): **a conversation that goes on in an empty context stays one conversation.** Whichever way it goes on, by `Reset session`, by itself near its limit, by itself
with background work, or in another program:

1. no window and no session is added: what was open is open, once;
2. what was said before stands above one line `[new context]`, and nothing of it is lost;
3. Chats has one card for it, and the card opens the session that goes on;
4. the conversation before it, opened or found by a search, leads to that same session, also after Lico was started again.

It was broken once: the program's new conversation had a new number, the session forgot the old one, and Chats showed the old one as a chat of its own that opened a second session. The tests of that
time looked at the session and not at Chats. A new way to go on belongs in `WAYS`. Do not loosen this test to make a change pass: ask the owner."""

import json
import time
from pathlib import Path

import pytest

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir

from tests.adapter_helpers import wait_for
from tests.domain_helpers import _seed_claude_jsonl, lines, person_says, provider_of, three_programs
from tests.account_helpers import account

FULL = "tokens:301000:10:0:1050000"


def reset(conn, sid):
    reply = conn.call(op="session.renew", session=sid, generation=provider_of(conn, sid)["generation"])
    assert reply["ok"] == 1, reply
    return reply["session"]


def by_itself(conn, sid):
    person_says(conn, sid, provider_of(conn, sid)["generation"], FULL)
    return sid


def by_itself_with_background_work(conn, sid):
    person_says(conn, sid, provider_of(conn, sid)["generation"], "bg:2")
    wait_for(lambda: provider_of(conn, sid).get("background") == 2, timeout=20)
    return by_itself(conn, sid)


def in_another_program(conn, sid):
    reply = conn.call(op="session.renew", session=sid, generation=provider_of(conn, sid)["generation"], kind="agy")
    assert reply["ok"] == 1, reply
    return reply["session"]


WAYS = [reset, by_itself, by_itself_with_background_work, in_another_program]


def held(directory, sid):
    """The number of the conversation the registry says the session holds now."""
    return next((s.get("provider_session") for s in json.loads(next(Path(directory).rglob("registry/sessions.json")).read_text())["sessions"] if s["session"] == sid), None)


def one_conversation(conn, folder, first, now):
    cards = conn.call(op="session.chats", cwd=str(folder), agy=True)["items"]
    assert [c["open_session"] for c in cards] == [now], ("one card, of the session that goes on", first, cards)
    asked = conn.call(op="session.create", kind="claude", cwd=str(folder), account=conn.work, resume_id=first)
    assert asked["ok"] == 1 and asked["session"] == now, ("the conversation before it opens the session that goes on", asked)


@pytest.mark.parametrize("way", WAYS, ids=lambda w: w.__name__)
def test_a_conversation_that_goes_on_in_an_empty_context_stays_one_conversation(way):
    with private_dir() as directory:
        folder = (Path(directory) / "work").resolve()
        folder.mkdir()
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            conn.work = work = account(conn, "Work", "claude")
            made = conn.call(op="session.create", kind="claude", cwd=str(folder), name="writer", account=work)
            assert made["ok"] == 1, made
            sid = made["session"]
            person_says(conn, sid, made["generation"], "fix the build")
            wait_for(lambda: any("echo: fix the build" in line for line in lines(log, sid)), timeout=20)
            first = wait_for(lambda: held(directory, sid), timeout=20)
            now = way(conn, sid)
            wait_for(lambda: any(line.startswith("[new context]") for line in lines(log, now)), timeout=20)
            if way in (by_itself, by_itself_with_background_work):
                person_says(conn, now, provider_of(conn, now)["generation"], "what is next")        # the new conversation begins with it
            new = wait_for(lambda: (n := held(directory, now)) != first and n, timeout=20)

            going = [s["session"] for s in conn.call(op="status")["sessions"] if s["state"] == "running"]
            assert going == [now], "what was open is open, once"
            record = lines(log, now)
            begins = [i for i, line in enumerate(record) if line.startswith("[new context]")]
            assert len(begins) == 1 and ">> fix the build" in record[:begins[0]] and any("echo: fix the build" in line for line in record[:begins[0]]), record

            home = next(Path(directory).rglob(f"accounts/{work}/claude"))                           # the files the real program leaves, which the double does not write
            at = int(time.time())
            _seed_claude_jsonl(home, "p-work", first, str(folder), "fix the build", "it is mended", at - 60)
            if now == sid:
                _seed_claude_jsonl(home, "p-work", new, str(folder), "what is next", "the tests", at)
            one_conversation(conn, folder, first, now)
        finally:
            host.stop()
        host, _ = three_programs(directory)                                                         # Lico is started again
        try:
            conn = Conn(host.socket)
            conn.work = work
            one_conversation(conn, folder, first, now)
        finally:
            host.stop()
