"""M25-P31: the lines that a resumed conversation is opened with carry the time of what was said (year, month, day, hour, minute), not the moment of opening.

The record of Claude and of Codex stamps every line; the store of agy holds the time of every step. The host seeds the session from them and notes the time of each saying beside its lines
(`stamps`); before, the whole first screen showed the time of opening and the real times began only above it. A long record is read from its end, so that what opens is the end of the
conversation. Tried with the doubles of the programs (no billable turn); the agy store is a SQLite file made here with the real library.
"""

import calendar
import json
import os
import re
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir

from tests.account_helpers import account
from tests.test_agy_store_scroll import BASE, opened_session, stamps_of
from tests.test_chats_pagination_and_resume import _records
from tests.test_chats_resume_latest import _claude_lines, _host, _text
from tests.test_codex_adapter import usual_umask, wait_for

def at(day, minute, second=0):
    return f"2026-09-{day:02d}T10:{minute:02d}:{second:02d}.250Z"


def epoch(stamp):
    return calendar.timegm(time.strptime(stamp[:19], "%Y-%m-%dT%H:%M:%S"))   # the stamps are in UTC and long ago: the time of opening cannot be mistaken for them


def secs_of(conn, sid, lines):
    """The time the host keeps for each of the first `lines` lines of the session, as a list of seconds, one per line (None where no run covers it)."""
    reply = stamps_of(conn, sid, 0, lines)
    assert reply["ok"] == 1, reply
    runs = [tuple(run) for run in reply["stamps"]]
    out = []
    for seq in range(lines):
        covering = [secs for first, secs in runs if first <= seq]
        out.append(covering[-1] if covering else None)
    return out


def test_a_resumed_claude_conversation_opens_with_the_real_time_of_every_saying():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, log, _c, _x, _rig = _host(directory, root)
        try:
            conn = Conn(host.socket)
            acc = account(conn, "C", "claude")
            record = [{**_text("user" if n % 2 == 0 else "assistant", f"saying {n}"), "timestamp": at(1 + n // 4, 5 * n)} for n in range(8)]
            _claude_lines(root / "state" / "accounts" / acc / "claude" / "projects" / "w" / "cl-times.jsonl", str(proj), record, 1_760_000_000)
            made = conn.call(op="session.create", kind="claude", account=acc, cwd=str(proj), mode="auto", resume_latest=True)
            assert made["ok"] == 1 and made["resumed"] is True, made
            sid = made["session"]
            lines = wait_for(lambda: len(_records(log, sid)) >= 9 and _records(log, sid))
            said = [i for i, line in enumerate(lines) if "saying " in line]
            assert len(said) == 8, lines
            times = secs_of(conn, sid, len(lines))
            want = [epoch(entry["timestamp"]) for entry in record]
            assert [times[i] for i in said] == want, (times, want)
            assert times[0] == want[0], "the line that says it was resumed has the time of the first saying: the times go forward from the first line"
            assert all(secs is not None and secs <= want[-1] for secs in times[: said[-1] + 1]), "no line of the seeded part has the time of opening"
        finally:
            host.stop()


def test_a_resumed_codex_conversation_opens_with_the_real_time_of_every_saying():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, log, _c, _x, _rig = _host(directory, root)
        try:
            conn = Conn(host.socket)
            acc = account(conn, "X", "codex")
            sid_x = "019a1111-2222-7000-8000-0000000000c3"
            day = root / "state" / "accounts" / acc / "codex" / "sessions" / "2026" / "09" / "01"
            day.mkdir(parents=True, mode=0o700)
            stamps = [at(1, 5 * n) for n in range(6)]
            lines = [json.dumps({"timestamp": stamps[0], "type": "session_meta", "payload": {"id": sid_x, "cwd": str(proj)}})]
            for n in range(1, 6):
                role, kind = ("user", "input_text") if n % 2 else ("assistant", "output_text")
                lines.append(json.dumps({"timestamp": stamps[n], "type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": f"saying {n}"}]}}))
            rollout = day / f"rollout-2026-09-01T10-00-00-{sid_x}.jsonl"
            rollout.write_text("\n".join(lines) + "\n", encoding="utf-8")
            os.utime(rollout, (1_760_000_000, 1_760_000_000))   # long quiet: a file written a moment ago is a conversation running elsewhere
            made = conn.call(op="session.create", kind="codex", account=acc, cwd=str(proj), mode="auto", resume_id=sid_x)
            assert made["ok"] == 1, made
            sid = made["session"]
            seeded = wait_for(lambda: len([r for r in _records(log, sid) if "saying " in r]) == 5 and _records(log, sid))
            said = [i for i, line in enumerate(seeded) if "saying " in line]
            times = secs_of(conn, sid, len(seeded))
            assert [times[i] for i in said] == [epoch(s) for s in stamps[1:]], times
        finally:
            host.stop()


def test_a_long_record_opens_with_its_end_and_not_with_its_front():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, log, _c, _x, _rig = _host(directory, root)
        try:
            conn = Conn(host.socket)
            acc = account(conn, "C", "claude")
            count = 700   # about 1,000 bytes each: far more than the 256 KiB that is read
            record = [{**_text("user" if n % 2 == 0 else "assistant", f"saying {n:04d} " + "x" * 1000), "timestamp": at(1, n // 60, n % 60)} for n in range(count)]
            _claude_lines(root / "state" / "accounts" / acc / "claude" / "projects" / "w" / "cl-long.jsonl", str(proj), record, 1_760_000_000)
            assert (root / "state" / "accounts" / acc / "claude" / "projects" / "w" / "cl-long.jsonl").stat().st_size > 600 * 1024
            made = conn.call(op="session.create", kind="claude", account=acc, cwd=str(proj), mode="auto", resume_latest=True)
            assert made["ok"] == 1, made
            sid = made["session"]
            lines = wait_for(lambda: len([r for r in _records(log, sid) if "saying " in r]) >= 24 and _records(log, sid))
            numbers = [int(r.split("saying ")[1][:4]) for r in lines if "saying " in r]
            assert numbers[-1] == count - 1 and numbers == sorted(numbers), "the last saying of the conversation is the last one shown, in order"
            assert min(numbers) > count - 400, "and what comes before it is its neighbours, not the front of the record"
            times = secs_of(conn, sid, len(lines))
            assert times[-1] == epoch(record[-1]["timestamp"]), times[-3:]
        finally:
            host.stop()


def test_a_resumed_agy_conversation_opens_with_the_times_of_its_store():
    with private_dir() as directory:
        host, log, conn, made, _ = opened_session(directory, 40)
        try:
            sid = made["session"]
            lines = wait_for(lambda: len(_records(log, sid)) >= 25 and _records(log, sid))
            times = secs_of(conn, sid, len(lines))
            said = [i for i, line in enumerate(lines) if re.search(r"(question|answer|shown) \d+", line)]
            expected = {BASE + 14 * n + offset for n in range(32, 40) for offset in (4, 5, 6)}   # the person's words, an answer and the answer as shown, of the last eight turns
            assert len(said) == 24 and set(times[i] for i in said) == expected, (len(said), sorted({times[i] for i in said} ^ expected))
            assert times[0] == BASE + 14 * 32 + 4, "the line that says it was resumed takes the time of the first saying"
            seeded = times[: said[-1] + 1]
            assert seeded == sorted(seeded), "the times go forward from the first line to the last saying"
        finally:
            host.stop()

