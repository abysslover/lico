"""M25-P32: a conversation that another process drives is followed: what that process says afterwards appears in the tab, with the time it was said, while a window shows the session.

Tried through the real host with the doubles of the programs (no billable turn, never the real ones). The "other process" is the test itself: for agy a SQLite connection of the library in WAL
mode that writes the store and keeps it open (its log is not folded into the file: the reader has to read the log), for Claude a process that is started with `--resume <id>` while the test
appends lines to the record, for Codex a process that keeps the rollout file open. The host looks about every two seconds, and only at a session some window has subscribed to.
"""

import json
import os
import sqlite3
import subprocess
import sys
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir

from tests import agy_store_db as db
from tests.account_helpers import account
from tests.test_agy_resume import EARLIER, opened
from tests.test_agy_session import agy_host, folder_in, status_of
from tests.test_agy_store_resume import put_store, turns
from tests.domain_helpers import _records
from tests.test_chats_resume_latest import _claude_lines, _host, _text
from tests.adapter_helpers import usual_umask, wait_for
from tests.test_seeded_times import at, epoch, secs_of

CONVERSATION = "7c1d5e90-2a6b-4f38-8b17-5e0f9a3c6d24"  # its own: a process of this file holds it, and the host sees every process of the user, so another file that uses the same one at that time would be refused
FAST = {"LICO_FOLLOW_EVERY_MS": "250", "LICO_HELD_KEEP_MS": "250"}   # the host looks every quarter of a second, not every two or three (the knobs only ever shorten)
LOOKS = 1.5   # what a test that expects nothing to appear waits: six looks of the host, where it was two and a quarter looks of 4.5 seconds at the person's own two
LATE = 1_764_100_000   # long after the seconds of the first turns of the store, so that the time of opening cannot be mistaken for it


def lines_of(log, sid):
    return _records(log, sid)


def seen(log, sid, text):
    return any(text in line for line in _records(log, sid))


def holder_of(conn, sid):
    return status_of(conn, sid).get("held_by")


def subscribe(host, sid):
    watcher = Conn(host.socket)
    watcher.call(op="subscribe", session=sid, after=-1, snapshot=True)
    return watcher


def add(writer, idx, step_type, body, status=3):
    writer.execute("INSERT INTO steps (idx, step_type, status, step_payload) VALUES (?, ?, ?, ?)", (idx, step_type, status, body))
    writer.commit()


def agy_session(directory):
    """A resumed agy conversation whose store is on disk (the first three turns), the session opened, its first lines in the log."""
    folder = folder_in(directory)
    path = put_store(directory, turns(3), conversation=CONVERSATION)
    Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: EARLIER}), encoding="utf-8")
    host, log, received = agy_host(directory, FAST)
    conn = Conn(host.socket)
    made = conn.call(op="session.create", kind="agy", cwd=str(folder), resume_id=CONVERSATION)
    assert made["ok"] == 1, made
    wait_for(lambda: opened(received) == [("session/resume", CONVERSATION)])
    sid = made["session"]
    wait_for(lambda: seen(log, sid, ">> question 2"))
    return host, log, conn, sid, path


def writer_of(path):
    """The program that has the conversation open: a connection that appends and never folds its log back into the file."""
    writer = sqlite3.connect(str(path))
    writer.execute("PRAGMA wal_autocheckpoint=0")
    return writer


def held_agy(directory):
    """The session of a resumed agy conversation that another process has open: the window's subscription, the other process's connection (marks the store as held), and the lines the log has so far."""
    host, log, conn, sid, path = agy_session(directory)
    watcher = subscribe(host, sid)
    writer = writer_of(path)
    writer.execute("SELECT count(*) FROM steps").fetchone()   # the connection is open on the store: this is what marks the conversation as held
    wait_for(lambda: holder_of(conn, sid), timeout=15)
    return host, log, conn, sid, watcher, writer


def close_all(host, *things):
    for thing in things:
        if thing is not None:
            thing.close()
    host.stop()


def test_what_another_process_writes_into_an_agy_conversation_appears_in_the_tab_with_its_real_time_and_a_saying_still_being_written_waits():
    with private_dir() as directory:
        host, log, conn, sid, watcher, writer = held_agy(directory)
        try:
            before = len(lines_of(log, sid))
            add(writer, 15, db.USER, db.payload(db.USER, LATE, text="late question"))
            add(writer, 16, db.AGENT, db.payload(db.AGENT, LATE + 3, text="late plain", rendered="late shown"))
            wait_for(lambda: seen(log, sid, "late shown"), timeout=15)
            lines = lines_of(log, sid)
            assert seen(log, sid, ">> late question") and not seen(log, sid, "late plain"), "the person's words and the answer as the program shows it, as when it is opened"
            assert len(lines) > before and sum(1 for line in lines if "late shown" in line) == 1, "said once"
            times = secs_of(conn, sid, len(lines))
            said = {text: times[i] for i, line in enumerate(lines) for text in ("late question", "late shown") if text in line}
            assert said == {"late question": LATE, "late shown": LATE + 3}, said

            add(writer, 17, db.AGENT, db.payload(db.AGENT, LATE + 10, text="p", rendered="half an answer"), status=1)   # the program is still writing it
            add(writer, 18, db.TOOL, db.payload(db.TOOL, LATE + 11, tool_text="TOOL-OUTPUT-NEVER-SHOWN"))
            time.sleep(LOOKS)   # six looks at least
            assert not seen(log, sid, "half an answer"), "an answer that is still being written is waited for"
            writer.execute("UPDATE steps SET status = 3, step_payload = ? WHERE idx = 17", (db.payload(db.AGENT, LATE + 10, text="p", rendered="a whole answer"),))
            writer.commit()
            wait_for(lambda: seen(log, sid, "a whole answer"), timeout=15)
            assert not seen(log, sid, "half an answer") and not seen(log, sid, "TOOL-OUTPUT"), "what is written is the finished saying, and a tool's output is never said"
        finally:
            close_all(host, writer, watcher)


def test_what_is_said_while_no_window_shows_the_session_is_not_read_and_comes_with_its_time_when_one_does():
    with private_dir() as directory:
        host, log, conn, sid, watcher, writer = held_agy(directory)
        try:
            add(writer, 15, db.USER, db.payload(db.USER, LATE, text="said while a window looked"))
            wait_for(lambda: seen(log, sid, "said while a window looked"), timeout=15)
            watcher.close()
            watcher = None
            time.sleep(0.5)   # two looks: the host has seen that no window shows the session and has let go of it, so that a look cannot fall between the close and the write
            add(writer, 16, db.USER, db.payload(db.USER, LATE + 20, text="said while nobody looked"))
            time.sleep(LOOKS)
            assert not seen(log, sid, "said while nobody looked"), "a session no window shows is not read"
            watcher = subscribe(host, sid)
            wait_for(lambda: seen(log, sid, "said while nobody looked"), timeout=15)
            lines = lines_of(log, sid)
            times = secs_of(conn, sid, len(lines))
            assert [times[i] for i, line in enumerate(lines) if "said while nobody looked" in line] == [LATE + 20]
            assert sum(1 for line in lines if "said while a window looked" in line) == 1, "nothing twice"
        finally:
            close_all(host, writer, watcher)


def test_more_than_one_look_takes_is_followed_in_order_each_saying_once():
    with private_dir() as directory:
        host, log, conn, sid, watcher, writer = held_agy(directory)
        try:
            # 40 sayings each look: the rest follows at the next looks
            for n in range(45):
                writer.execute("INSERT INTO steps (idx, step_type, status, step_payload) VALUES (?, ?, 3, ?)", (20 + n, db.USER, db.payload(db.USER, LATE + 100 + n, text=f"burst {n:02d}")))
            writer.commit()
            wait_for(lambda: seen(log, sid, "burst 44"), timeout=30)
            lines = lines_of(log, sid)
            burst = [line for line in lines if "burst " in line]
            assert len(burst) == 45 and burst == sorted(burst), "all of them, once, in the order they were said"
            times = secs_of(conn, sid, len(lines))
            assert [times[i] for i, line in enumerate(lines) if "burst " in line] == [LATE + 100 + n for n in range(45)]
        finally:
            close_all(host, writer, watcher)


def test_a_conversation_that_no_other_process_holds_is_not_followed():
    with private_dir() as directory:
        host, log, conn, sid, path = agy_session(directory)
        watcher = None
        try:
            watcher = subscribe(host, sid)
            assert holder_of(conn, sid) is None
            writer = writer_of(path)
            add(writer, 15, db.USER, db.payload(db.USER, LATE, text="said by no one we know"))
            writer.close()   # the program that wrote it is gone: nothing holds the store
            time.sleep(LOOKS)
            assert holder_of(conn, sid) is None and not seen(log, sid, "said by no one we know"), "Lico's own program writes the log of its own session: the store is not read for it"
        finally:
            if watcher is not None:
                watcher.close()
            host.stop()


def claude_line(proj, role, text, stamp):
    return json.dumps({"cwd": str(proj), **_text(role, text), **({"timestamp": stamp} if stamp else {})}) + "\n"


def held_claude(root, directory, name):
    """A resumed Claude conversation (four old sayings in its record) that a process started with `--resume` holds, one window subscribed to it."""
    proj = (root / "proj").resolve()
    proj.mkdir(mode=0o700)
    host, log, _c, _x, _rig = _host(directory, root, env_overrides=FAST)
    conn = Conn(host.socket)
    acc = account(conn, "C", "claude")
    record = root / "state" / "accounts" / acc / "claude" / "projects" / "w" / f"{name}.jsonl"
    _claude_lines(record, str(proj), [{**_text("user" if n % 2 == 0 else "assistant", f"first saying {n}"), "timestamp": at(1, n)} for n in range(4)], 1_760_000_000)
    made = conn.call(op="session.create", kind="claude", account=acc, cwd=str(proj), mode="auto", resume_id=name)
    assert made["ok"] == 1, made
    sid = made["session"]
    wait_for(lambda: seen(log, sid, "first saying 3"))
    watcher = subscribe(host, sid)
    holder = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)", "--resume", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    wait_for(lambda: holder_of(conn, sid), timeout=15)
    return host, log, conn, sid, record, proj, watcher, holder


def test_what_another_process_appends_to_a_claude_record_appears_with_its_time_and_a_line_not_finished_is_waited_for():
    with usual_umask(), private_dir() as directory:
        host, log, conn, sid, record, proj, watcher, holder = held_claude(Path(directory), directory, "cl-follow")
        try:
            with open(record, "ab") as out:
                out.write(claude_line(proj, "user", "second saying 0", at(2, 0)).encode())
                out.write(claude_line(proj, "assistant", "second saying 1", None).encode())   # a line that has no time of its own
                half = claude_line(proj, "user", "second saying 2", at(2, 2)).encode()
                out.write(half[:40])   # the program is in the middle of a line
            wait_for(lambda: seen(log, sid, "second saying 1"), timeout=15)
            time.sleep(LOOKS)
            assert not seen(log, sid, "second saying 2"), "a line that is not finished is waited for"
            with open(record, "ab") as out:
                out.write(half[40:])
            wait_for(lambda: seen(log, sid, "second saying 2"), timeout=15)
            lines = lines_of(log, sid)
            assert sum(1 for line in lines if "second saying" in line) == 3 and sum(1 for line in lines if "first saying" in line) == 4, "each once"
            times = secs_of(conn, sid, len(lines))
            assert [times[i] for i, line in enumerate(lines) if "second saying" in line] == [epoch(at(2, m)) for m in (0, 0, 2)], "a saying with no time of its own takes the time of the one before it"
        finally:
            holder.kill()
            holder.wait()
            close_all(host, watcher)


def test_a_claude_record_is_not_read_for_the_session_once_the_other_program_is_closed():
    with usual_umask(), private_dir() as directory:
        host, log, conn, sid, record, proj, watcher, holder = held_claude(Path(directory), directory, "cl-follow-left")
        try:
            holder.kill()   # the other program is closed: Lico's own program may write now, and the record is not read for it
            holder.wait()
            wait_for(lambda: holder_of(conn, sid) is None, timeout=15)
            with open(record, "ab") as out:
                out.write(claude_line(proj, "user", "after the holder left", at(3, 0)).encode())
            time.sleep(LOOKS)
            assert not seen(log, sid, "after the holder left")
        finally:
            holder.kill()
            holder.wait()
            close_all(host, watcher)


def test_what_another_process_appends_to_a_codex_rollout_appears_with_its_time():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, log, _c, _x, _rig = _host(directory, root, env_overrides=FAST)
        holder = watcher = None
        try:
            conn = Conn(host.socket)
            acc = account(conn, "X", "codex")
            thread = "019a1111-2222-7000-8000-0000000000d4"
            day = root / "state" / "accounts" / acc / "codex" / "sessions" / "2026" / "09" / "01"
            day.mkdir(parents=True, mode=0o700)
            first = [json.dumps({"timestamp": at(1, 0), "type": "session_meta", "payload": {"id": thread, "cwd": str(proj)}})]

            def said(n, stamp, text):
                role, kind = ("user", "input_text") if n % 2 else ("assistant", "output_text")
                return json.dumps({"timestamp": stamp, "type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}}) + "\n"

            rollout = day / f"rollout-2026-09-01T10-00-00-{thread}.jsonl"
            rollout.write_text("\n".join(first) + "\n" + said(1, at(1, 1), "first saying 1") + said(2, at(1, 2), "first saying 2"), encoding="utf-8")
            os.chmod(rollout, 0o600)
            os.utime(rollout, (1_760_000_000, 1_760_000_000))
            made = conn.call(op="session.create", kind="codex", account=acc, cwd=str(proj), mode="auto", resume_id=thread)
            assert made["ok"] == 1, made
            sid = made["session"]
            wait_for(lambda: seen(log, sid, "first saying 2"))
            watcher = subscribe(host, sid)
            with open(rollout, "rb") as opened_file:   # the other program has its rollout open
                holder = subprocess.Popen(["sleep", "120"], stdin=opened_file, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            wait_for(lambda: holder_of(conn, sid), timeout=15)
            with open(rollout, "ab") as out:
                out.write((json.dumps({"timestamp": at(1, 59), "type": "event_msg", "payload": {"type": "agent_message", "message": "event only"}}) + "\n").encode())
            time.sleep(LOOKS)
            assert not seen(log, sid, "event only"), "an event is the twin of a message that comes in its own time: only the message is said"
            with open(rollout, "ab") as out:
                out.write(said(1, at(2, 0), "second saying 1").encode())
                out.write(said(2, at(2, 1), "second saying 2").encode())
            wait_for(lambda: seen(log, sid, "second saying 2"), timeout=15)
            lines = lines_of(log, sid)
            assert sum(1 for line in lines if "second saying" in line) == 2, "each once"
            times = secs_of(conn, sid, len(lines))
            assert [times[i] for i, line in enumerate(lines) if "second saying" in line] == [epoch(at(2, 0)), epoch(at(2, 1))], times
        finally:
            if holder is not None:
                holder.kill()
                holder.wait()
            if watcher is not None:
                watcher.close()
            host.stop()
