"""M25-P26: a conversation of agy that is opened as a session shows what was said in it, read from the program's own store (a SQLite file made here with the real library), with the simulator of
`agy acp` standing for the program. The program's replay of the conversation is dropped as before (M25-P04), so what the person reads is the store's tail and nothing twice; a store that cannot
be read (a write in progress, another shape, no file) shows nothing and breaks nothing. The real program and a real conversation are not used."""

from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir

from tests import agy_store_db as db
from tests.test_agy_session import agy_host, folder_in, lines_of, records
from tests.test_agy_resume import CONVERSATION, EARLIER, opened
from tests.test_codex_adapter import wait_for

import json


def put_store(directory, rows, conversation=CONVERSATION, page_size=4096):
    """The store where the program keeps it under the run's own home (`<run folder>/home`, as the tests of the chats list have it)."""
    folder = Path(directory) / "home" / ".gemini" / "antigravity-cli" / "conversations"
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / f"{conversation}.db"
    db.make_store(str(path), rows, page_size=page_size)
    path.chmod(0o600)  # as the program makes it
    return path


def turns(count):
    """`count` questions, each with tool steps, an answer with thinking, and a second answer."""
    rows, idx, now = [], 0, 1_764_000_000
    for n in range(count):
        for _ in range(2):
            rows.append((idx, db.TOOL, db.payload(db.TOOL, now, tool_text=f"TOOL-OUTPUT-{idx}")))
            idx += 1
            now += 2
        rows.append((idx, db.USER, db.payload(db.USER, now, text=f"question {n}")))
        idx += 1
        rows.append((idx, db.AGENT, db.payload(db.AGENT, now + 1, text=f"answer {n}", thinking="THINKING-NEVER-SAID")))
        idx += 1
        rows.append((idx, db.AGENT, db.payload(db.AGENT, now + 2, text=f"plain {n}", rendered=f"shown {n}")))
        idx += 1
        now += 10
    return rows


def open_it(conn, folder):
    made = conn.call(op="session.create", kind="agy", cwd=str(folder), resume_id=CONVERSATION)
    assert made["ok"] == 1, made
    return made["session"]


def test_a_conversation_opened_from_chats_shows_the_end_of_what_was_said_read_from_the_store_and_the_program_is_still_asked_to_resume_it():
    with private_dir() as directory:
        folder = folder_in(directory)
        put_store(directory, turns(3))
        Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: EARLIER}), encoding="utf-8")
        host, log, received = agy_host(directory)
        try:
            conn = Conn(host.socket)
            sid = open_it(conn, folder)
            wait_for(lambda: opened(received) == [("session/resume", CONVERSATION)])
            shown = records(log, sid)
            for line in (">> question 0", "answer 0", "shown 0", ">> question 2", "answer 2", "shown 2"):
                assert any(line in r for r in shown), (line, shown)   # the answer as the program renders it ("shown") is what was read
            assert not any("plain 0" in r for r in shown), "the plain text of an answer that has a rendering is not shown"
            assert not any("TOOL-OUTPUT" in r or "THINKING-NEVER-SAID" in r for r in shown), "the output of a tool and the thinking are never shown"
            order = [i for i, r in enumerate(shown) if "question 0" in r or "question 1" in r or "question 2" in r]
            assert order == sorted(order) and len(order) == 3, "in the order they were said"
            assert not any("earlier answer" in r for r in shown), "the program's own replay is still dropped: nothing twice"
        finally:
            host.stop()


def test_only_the_end_of_a_long_conversation_is_shown_and_it_is_the_end():
    with private_dir() as directory:
        folder = folder_in(directory)
        put_store(directory, turns(40))
        Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: EARLIER}), encoding="utf-8")
        host, log, received = agy_host(directory)
        try:
            conn = Conn(host.socket)
            sid = open_it(conn, folder)
            wait_for(lambda: opened(received) == [("session/resume", CONVERSATION)])
            text = "\n".join(records(log, sid))
            assert ">> question 39" in text and "shown 39" in text
            assert ">> question 0\n" not in text + "\n" and "question 10" not in text, "the beginning is not copied into the session (a page above is asked for when the person scrolls up)"
            assert sum(1 for r in records(log, sid) if r.startswith(">> question")) <= 24
        finally:
            host.stop()


def test_a_store_that_is_being_written_or_of_another_shape_or_missing_shows_nothing_and_the_session_opens_as_before():
    for case in ("wal", "shape", "missing", "group_readable"):
        with private_dir() as directory:
            folder = folder_in(directory)
            if case == "wal":
                path = put_store(directory, turns(2))
                Path(str(path) + "-wal").write_bytes(b"not a log of this file, said the program " * 2); Path(str(path) + "-wal").chmod(0o600)  # a log that is not one (its magic is not the one of a log), private as the program makes it
            elif case == "shape":
                import sqlite3
                folder_db = Path(directory) / "home" / ".gemini" / "antigravity-cli" / "conversations"
                folder_db.mkdir(parents=True)
                path = folder_db / f"{CONVERSATION}.db"
                other = sqlite3.connect(str(path))
                other.execute("CREATE TABLE steps (idx integer PRIMARY KEY, body blob)")
                other.commit()
                other.close()
                path.chmod(0o600)
            elif case == "group_readable":
                put_store(directory, turns(2)).chmod(0o644)
            Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: EARLIER}), encoding="utf-8")
            host, log, received = agy_host(directory)
            try:
                conn = Conn(host.socket)
                sid = open_it(conn, folder)
                wait_for(lambda: opened(received) == [("session/resume", CONVERSATION)])
                shown = records(log, sid)
                assert not any(r.startswith(">> question") or "answer 0" in r for r in shown), (case, shown)
                assert lines_of(received), case   # the program was started all the same
            finally:
                host.stop()
