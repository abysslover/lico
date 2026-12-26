"""M25-P32: a conversation of agy that is opened from its card starts no program until the first input (`session.create` with `start: false`, which the window sends for a card of agy).

Tried through the real host with the simulator of `agy acp` (never the real program): the session is there with the end of what was said, read from the program's own store, and disconnected, as a closed
tab is; opening the same card again shows it and still starts nothing; a resume (what the window asks for when the person sends the first line) asks the program for the same conversation and the line
reaches it; another process that drives the conversation keeps the program from being started at all; and the flag is for agy with a conversation, nothing else. Without the flag the program is asked
at once, as before (the other tests of agy).
"""

import json
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_agy_resume import CONVERSATION, EARLIER, opened
from tests.test_agy_session import agy_host, folder_in, records, say, started_as, status_of
from tests.test_agy_store_resume import put_store, turns
from tests.adapter_helpers import wait_for
from tests.test_read_only_held import hold, release


def card(directory):
    """The folder of a conversation whose store is on disk (three turns) and the host with the simulator, which has not been asked anything yet."""
    folder = folder_in(directory)
    put_store(directory, turns(3))
    Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: EARLIER}), encoding="utf-8")
    host, log, received = agy_host(directory)
    return folder, host, log, received


def test_a_card_of_agy_shows_the_end_of_the_conversation_and_starts_no_program_until_the_first_input():
    with private_dir() as directory:
        folder, host, log, received = card(directory)
        try:
            conn = Conn(host.socket)
            request = {"op": "session.create", "kind": "agy", "cwd": str(folder), "resume_id": CONVERSATION, "start": False}
            assert v1.validate_request("session.create", {"op": "session.create", "kind": "claude", "start": False}) == [] and v1.validate_request("session.create", {"op": "session.create", "kind": "claude", "start": 1}) != [], "the flag is part of the protocol, a boolean"
            made = conn.call(**request)
            assert made["ok"] == 1, made
            sid, generation = made["session"], made["generation"]
            wait_for(lambda: any(">> question 2" in line for line in records(log, sid)))
            entry = status_of(conn, sid)
            assert entry["state"] == "disconnected" and entry["generation"] == generation, entry
            assert started_as(received) == [] and opened(received) == [], "no program was started"

            again = conn.call(**request)   # the same card, clicked again
            assert again["ok"] == 1 and again["session"] == sid and again["already_open"] is True, again
            assert started_as(received) == [], "showing it again starts nothing either"
            assert status_of(conn, sid)["state"] == "disconnected"

            resumed = conn.call(op="session.resume", session=sid, generation=generation)   # what the window asks for when the person sends the first line
            assert resumed["ok"] == 1 and resumed["generation"] == generation + 1, resumed
            wait_for(lambda: opened(received) == [("session/resume", CONVERSATION)])
            say(conn, sid, resumed["generation"], "first", "back again")
            wait_for(lambda: "echo: back again" in records(log, sid))
            shown = records(log, sid)
            assert sum(1 for line in shown if "question 2" in line) == 1 and not any("earlier answer" in line for line in shown), "what the store said is shown once and the program's own replay of it is not shown"
            assert status_of(conn, sid)["state"] == "running"
        finally:
            host.stop()


def test_the_closed_card_stays_closed_over_a_restart_of_the_host_and_starts_with_the_first_input_then_too():
    with private_dir() as directory:
        folder, host, log, received = card(directory)
        try:
            conn = Conn(host.socket)
            made = conn.call(op="session.create", kind="agy", cwd=str(folder), resume_id=CONVERSATION, start=False)
            assert made["ok"] == 1, made
            sid, generation = made["session"], made["generation"]
            wait_for(lambda: any(">> question 2" in line for line in records(log, sid)))
        finally:
            host.stop()
        host, log, received = agy_host(directory)
        try:
            conn = Conn(host.socket)
            entry = status_of(conn, sid)
            assert entry["state"] == "disconnected" and entry["generation"] == generation, entry
            assert started_as(received) == [], "the restart starts nothing"
            resumed = conn.call(op="session.resume", session=sid, generation=generation)
            assert resumed["ok"] == 1, resumed
            wait_for(lambda: opened(received) == [("session/resume", CONVERSATION)])
        finally:
            host.stop()


def test_a_program_is_not_started_on_a_conversation_another_process_drives_and_is_when_it_lets_go():
    with private_dir() as directory:
        folder, host, log, received = card(directory)
        process = None
        try:
            conn = Conn(host.socket)
            made = conn.call(op="session.create", kind="agy", cwd=str(folder), resume_id=CONVERSATION, start=False)
            assert made["ok"] == 1, made
            sid, generation = made["session"], made["generation"]
            process = hold(directory, CONVERSATION)
            wait_for(lambda: status_of(conn, sid).get("held_by"), timeout=15)
            refusal = conn.call(op="session.resume", session=sid, generation=generation)
            assert refusal.get("ok") != 1 and refusal["error"] == "read_only" and v1.validate_error(refusal) == [], refusal
            assert started_as(received) == [] and status_of(conn, sid)["state"] == "disconnected" and status_of(conn, sid)["generation"] == generation, "nothing started and nothing changed"
            release(process)
            process = None
            wait_for(lambda: status_of(conn, sid).get("held_by") is None, timeout=15)
            assert conn.call(op="session.resume", session=sid, generation=generation)["ok"] == 1
            wait_for(lambda: opened(received) == [("session/resume", CONVERSATION)])
        finally:
            if process is not None:
                release(process)
            host.stop()


def test_the_flag_is_for_a_conversation_of_agy_and_for_nothing_else():
    with private_dir() as directory:
        folder, host, log, received = card(directory)
        try:
            conn = Conn(host.socket)
            for request in (
                {"kind": "agy", "cwd": str(folder)},                                        # no conversation to show
                {"kind": "claude", "cwd": str(folder), "resume_id": "cl-x"},               # not a program that has a store of its own to read
                {"kind": "codex", "cwd": str(folder), "resume_id": "cx-x"},
                {"kind": "agy", "cwd": str(folder), "resume_id": CONVERSATION, "start": 1},  # not a boolean
            ):
                reply = conn.call(op="session.create", start=request.pop("start", False), **request)
                assert reply.get("ok") != 1 and reply["error"] in ("option_unavailable", "bad_request"), (request, reply)
            assert conn.call(op="status")["sessions"] == [], "nothing was made"
            assert started_as(received) == []
        finally:
            host.stop()


def test_a_conversation_in_which_nothing_was_said_is_put_away_too():
    """M31-P07x: agy was opened and closed with no word; the archive refused it with `no_conversation_yet`."""
    with private_dir() as directory:
        folder = folder_in(directory)
        host, log, received = agy_host(directory)
        try:
            conn = Conn(host.socket)
            made = conn.call(op="session.create", kind="agy", cwd=str(folder))
            assert made["ok"] == 1, made
            sid = made["session"]
            registry = Path(directory) / "registry" / "sessions.json"
            empty = wait_for(lambda: registry.exists() and next((e.get("provider_session") for e in json.loads(registry.read_text())["sessions"] if e["session"] == sid), None))
            said = conn.call(op="session.archive", provider="agy", provider_session=empty, archived=True)
            assert said["ok"] == 1 and v1.validate_response("session.archive", said) == [], said
            entry = wait_for(lambda: (s := status_of(conn, sid)) and s["state"] == "disconnected" and s)
            assert entry["archived"] is True and entry["tab_closed"] is True, entry
            assert conn.call(op="session.archive", provider="agy", provider_session=empty, archived=False)["ok"] == 1
            assert "archived" not in status_of(conn, sid)
        finally:
            host.stop()
