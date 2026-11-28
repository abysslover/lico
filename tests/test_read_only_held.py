"""M25-P30: a conversation that another process holds is read-only, tried through the real host with the simulator of `agy acp` (never the real program).

The holder is a plain process of the test, which is not below the host: it keeps a file named like the conversation's own store (`conversations/<id>.db`) open. While it does, the status of the
session carries `held_by` (its name and number) and every word that would reach the program of the conversation is refused with `read_only`: an input, the answer to a permission, a change of
mode, a change of model or effort. A holder of another conversation changes nothing, and once the holder is gone the mark and the refusals go with it.
"""

import subprocess
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_agy_session import agy_host, answer, approvals_of, folder_in, new_agy, refused, say, status_of
from tests.test_codex_adapter import wait_for
from tests.test_recovery import registered

OTHER = "8c1d0e47-2a9b-4f63-b5d8-0e7f6a5b4c33"


def hold(directory, conversation):
    """A process that is not the host's own and keeps the store of `conversation` open (the owner's terminal with the same conversation)."""
    folder = Path(directory) / "elsewhere" / "conversations"
    folder.mkdir(parents=True, exist_ok=True)
    store = folder / f"{conversation}.db"
    store.write_bytes(b"x")
    with open(store, "rb") as opened:
        return subprocess.Popen(["sleep", "120"], stdin=opened, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)


def release(process):
    process.kill()
    process.wait()


def held(conn, sid):
    return status_of(conn, sid).get("held_by")


def test_a_conversation_another_process_holds_is_marked_and_every_word_to_its_program_is_refused_until_the_holder_is_gone():
    with private_dir() as directory:
        folder = folder_in(directory)
        host, log, received = agy_host(directory)
        process = None
        try:
            conn = Conn(host.socket)
            sid, generation = new_agy(conn, folder, mode="default")
            say(conn, sid, generation, "fx", "fixture")    # the text that makes the simulator ask for a permission
            number = wait_for(lambda: approvals_of(conn, sid))[0]["approval_id"]
            conversation = wait_for(lambda: registered(directory).get(sid, {}).get("provider_session"))
            assert held(conn, sid) is None, "nobody else holds it: the session is open"

            process = hold(directory, conversation)
            mark = wait_for(lambda: held(conn, sid), timeout=15)
            assert mark["pid"] == process.pid and mark["name"] == "sleep", mark
            assert v1.validate_response("status", conn.call(op="status")) == [], "the mark is part of the protocol"

            for reply in (
                conn.call(op="input", session=sid, generation=generation, request_id="b", text="blocked"),
                answer(conn, sid, generation, number, "allow"),
                conn.call(op="session.mode", session=sid, generation=generation, mode="auto"),
                conn.call(op="session.choose", session=sid, generation=generation, model="default"),
            ):
                assert refused(reply) and reply["error"] == "read_only" and v1.validate_error(reply) == [], reply
            assert status_of(conn, sid).get("mode") == "default", "a refused change changed nothing"
            assert [a["approval_id"] for a in approvals_of(conn, sid)] == [number], "the permission still waits for the one who holds the conversation or for the owner later"

            release(process)
            process = None
            wait_for(lambda: held(conn, sid) is None, timeout=15)
            assert answer(conn, sid, generation, number, "allow")["ok"] == 1, "open again"
        finally:
            if process is not None:
                release(process)
            host.stop()


def test_a_holder_of_another_conversation_changes_nothing():
    with private_dir() as directory:
        folder = folder_in(directory)
        host, log, received = agy_host(directory)
        process = hold(directory, OTHER)
        try:
            conn = Conn(host.socket)
            sid, generation = new_agy(conn, folder)
            say(conn, sid, generation, "a", "hello")
            conversation = wait_for(lambda: registered(directory).get(sid, {}).get("provider_session"))
            assert conversation != OTHER
            for round_ in range(3):
                assert held(conn, sid) is None
                say(conn, sid, generation, f"r{round_}", "still open")
        finally:
            release(process)
            host.stop()
