"""M25-P26 (stage 2): scrolling up in a conversation of agy that was opened from Chats. The session was opened with the tail of what was said (`test_agy_store_resume.py`); the page above it is
asked of the host with `history` (the window asks by the number of its first line) and is read from the program's own store, a page at a time, without the program. The lines of the store have
numbers below zero, in the order of the conversation, and the times beside them come from the store through `stamps`. The store is a SQLite file made here with the real library."""

from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, read_log
from lico_measure.rig import private_dir

from tests.test_agy_session import agy_host, folder_in, new_agy, records
from tests.test_agy_resume import CONVERSATION, EARLIER, opened
from tests.test_agy_store_resume import put_store, turns
from tests.test_codex_adapter import wait_for
from tests.test_recovery import hard_stop, registered

import json
import re

BASE = 1_764_000_000   # `turns` starts here; a turn is 14 seconds long, its person's words 4 seconds in, the answer 5 and the shown answer 6
LINES = 16   # the numbers of one step (`agy_store::LINES`)


def seq_of(idx, cursor, line=0):
    """The number of a line of the store: counted from the step the tail began at, the newest step below it ends at -1."""
    return (idx - cursor) * LINES + line


def cursor_of(log, sid):
    return int((Path(str(log) + ".agy") / f"{sid}.agybefore").read_text())


def stamps_of(conn, sid, start, end):
    return conn.call(op="stamps", session=sid, **{"from": start, "until": end})


def opened_session(directory, count, wal=False):
    folder = folder_in(directory)
    path = put_store(directory, turns(count))
    Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: EARLIER}), encoding="utf-8")
    host, log, received = agy_host(directory)
    conn = Conn(host.socket)
    made = conn.call(op="session.create", kind="agy", cwd=str(folder), resume_id=CONVERSATION)
    assert made["ok"] == 1, made
    wait_for(lambda: opened(received) == [("session/resume", CONVERSATION)])
    return host, log, conn, made, path


def scroll_to_the_top(conn, sid, first):
    """What the window does: ask for the lines before its first one while its first line is above the `oldest` the host told, until it is not."""
    pages, front = [], first
    for _ in range(40):
        reply = conn.call(op="history", session=sid, before=front, limit=100)
        assert reply["ok"] == 1, reply
        pages.append(reply)
        lines = reply["lines"]
        if not lines or lines[0][0] <= reply["oldest"]:
            break
        assert all(seq < front for seq, _ in lines)
        front = lines[0][0]
    else:
        raise AssertionError("the host never said that nothing is above")
    return pages


def test_the_page_above_the_tail_is_read_from_the_store_page_by_page_down_to_the_first_saying_and_then_the_host_says_nothing_is_above():
    with private_dir() as directory:
        host, log, conn, made, _ = opened_session(directory, 40)
        try:
            sid = made["session"]
            first = read_log(log, sid)[0][0]
            tail = records(log, sid)
            assert ">> question 39" in "\n".join(tail) and ">> question 31" not in "\n".join(tail)
            near = conn.call(op="history", session=sid, before=first + 3, limit=2)
            assert near["ok"] == 1 and [s for s, _ in near["lines"]] == [first + 1, first + 2] and near["oldest"] == first - 1, near   # the log answers, and says that the store holds more
            pages = scroll_to_the_top(conn, sid, first)
            assert 2 <= len(pages) <= 9, len(pages)
            above = [line for page in pages[::-1] for line in page["lines"]]   # the last page asked is the oldest
            seqs = [s for s, _ in above]
            assert seqs == sorted(seqs) and len(set(seqs)) == len(seqs) and seqs[-1] < 0, "in the order of the conversation, below every line of a log"
            for newer, older in zip(pages, pages[1:]):
                if older["lines"]:
                    assert older["lines"][-1][0] < newer["lines"][0][0], "a page above ends where the page under it begins"
            text = "\n".join(t for _, t in above)
            asked = [int(m) for m in re.findall(r">> question (\d+)", text)]
            assert asked == list(range(0, 32)), asked   # what the tail did not hold, once each and in order
            assert all(f"shown {n}" in text and f"answer {n}" in text for n in range(32)) and "plain " not in text
            assert "TOOL-OUTPUT" not in text and "THINKING-NEVER-SAID" not in text
            top = above[0][0]
            nothing = conn.call(op="history", session=sid, before=top, limit=100)
            assert nothing["ok"] == 1 and nothing["lines"] == [] and nothing["oldest"] == top, nothing   # nothing is above the first saying, and the window stops asking
        finally:
            host.stop()


def test_the_times_of_the_lines_of_the_store_are_the_times_the_store_holds_and_a_range_across_zero_has_both():
    with private_dir() as directory:
        host, log, conn, made, _ = opened_session(directory, 40)
        try:
            sid = made["session"]
            first = read_log(log, sid)[0][0]
            page = conn.call(op="history", session=sid, before=first, limit=100)
            top = page["lines"][0][0]
            reply = stamps_of(conn, sid, top, first)
            assert reply["ok"] == 1 and (reply["from"], reply["until"]) == (top, first), reply
            cursor = cursor_of(log, sid)
            assert cursor == 5 * 32 + 2, cursor   # the tail began at the person's words of turn 32; the steps below it are the tools of that turn and turn 31
            assert page["lines"][-1][0] == seq_of(5 * 31 + 4, cursor) and -48 <= page["lines"][-1][0] < 0, (page["lines"][-1], cursor)   # the newest saying above the tail is close to the first line of the log
            want = []
            for n in range(32 - len(page["lines"]) // 3, 32):   # the turns of that page: a person's words, an answer and the answer as it is shown, at steps 5n+2, 5n+3 and 5n+4
                want += [[seq_of(5 * n + 2, cursor), BASE + 14 * n + 4], [seq_of(5 * n + 3, cursor), BASE + 14 * n + 5], [seq_of(5 * n + 4, cursor), BASE + 14 * n + 6]]
            assert reply["stamps"][: len(want)] == want and all(run[0] < 0 for run in reply["stamps"][: len(want)]), (reply["stamps"][:6], want[:6])
            inside = stamps_of(conn, sid, seq_of(5 * 31 + 3, cursor) + 1, seq_of(5 * 31 + 4, cursor))   # a range that begins inside a saying holds the run of the saying
            assert inside["stamps"] == [[seq_of(5 * 31 + 3, cursor), BASE + 14 * 31 + 5]], inside
            across = stamps_of(conn, sid, seq_of(5 * 31 + 4, cursor), first + 2)
            assert across["ok"] == 1 and across["stamps"][0] == [seq_of(5 * 31 + 4, cursor), BASE + 14 * 31 + 6] and any(run[0] >= first for run in across["stamps"]), across   # both the store's and the log's
        finally:
            host.stop()


def test_a_session_that_was_not_opened_from_a_store_a_store_in_the_middle_of_a_write_and_a_wild_number_have_nothing_below_zero_and_break_nothing_and_a_negative_number_is_refused_where_no_store_was_read():
    with private_dir() as directory:
        host, log, conn, made, path = opened_session(directory, 40)
        try:
            sid = made["session"]
            first = read_log(log, sid)[0][0]
            Path(str(path) + "-wal").write_bytes(b"not a log of this file, said the program " * 2); Path(str(path) + "-wal").chmod(0o600)  # a log that is not one (its magic is not the one of a log), private as the program makes it
            written = conn.call(op="history", session=sid, before=first, limit=100)
            assert written["ok"] == 1 and written["lines"] == [] and written["oldest"] == first, written   # not read while the program writes it; the window stops asking
            Path(str(path) + "-wal").unlink()
            for wild in (-1, -(2 ** 62), -(2 ** 63), 2 ** 62):
                reply = conn.call(op="history", session=sid, before=wild, limit=5)
                assert reply["ok"] == 1 and all(isinstance(s, int) for s, _ in reply["lines"]), (wild, reply)
            plain, _ = new_agy(conn, folder_in_new(directory))
            fresh = conn.call(op="history", session=plain, before=0, limit=100)
            assert fresh["ok"] == 1 and fresh["lines"] == [] and fresh["oldest"] >= 0, fresh   # no cursor: the log is all there is
            # a number below zero is a line of a store only where a store was read: for every other session it is refused, as it always was
            for refused in (conn.call(op="history", session=plain, before=-1, limit=5), stamps_of(conn, plain, -50, 5), stamps_of(conn, plain, 0, -1)):
                assert refused.get("error") == "bad_request", refused
            assert stamps_of(conn, plain, 0, 5)["ok"] == 1 and conn.call(op="history", session=plain, before=0, limit=5)["ok"] == 1
        finally:
            host.stop()


def folder_in_new(directory):
    folder = Path(directory) / "work2"
    folder.mkdir()
    return folder


def test_where_the_tail_began_is_kept_beside_the_log_and_goes_with_the_session():
    with private_dir() as directory:
        host, log, conn, made, _ = opened_session(directory, 40)
        try:
            sid = made["session"]
            keeper = Path(str(log) + ".agy") / f"{sid}.agybefore"
            assert keeper.is_file() and int(keeper.read_text()) > 0 and oct(keeper.stat().st_mode & 0o777) == "0o600"
            assert conn.call(op="session.purge", session=sid, generation=made["generation"])["ok"] == 1
            assert not keeper.exists()
        finally:
            host.stop()


def test_the_start_of_the_host_removes_the_cursor_files_of_sessions_it_does_not_know_and_touches_nothing_else():
    with private_dir() as directory:
        host, log, conn, made, _ = opened_session(directory, 40)
        sid = made["session"]
        keeper = Path(str(log) + ".agy") / f"{sid}.agybefore"
        try:
            wait_for(lambda: sid in registered(directory))
            assert keeper.is_file()
        finally:
            hard_stop(host)
        stray = keeper.with_name("zzzzzzzz.agybefore")
        stray.write_text("7")
        half = keeper.with_name("yyyyyyyy.agybefore.tmp")
        half.write_text("7")
        foreign = keeper.with_name("notes.txt")
        foreign.write_text("mine")
        host, log, _ = agy_host(directory)
        try:
            wait_for(lambda: not stray.exists() and not half.exists())
            assert foreign.read_text() == "mine", "what is not a cursor file is not touched"
            assert keeper.is_file() and int(keeper.read_text()) > 0, "the file of a session the host knows stays"
        finally:
            hard_stop(host)
