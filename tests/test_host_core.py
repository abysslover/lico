import os
import socket
import stat
import struct
import time
from pathlib import Path

import pytest

from lico_measure.rig import private_dir

from lico_measure.p02 import AGENT, HOSTD, ProtoConn as Conn, read_log, start  # noqa: F401


def test_output_persists_and_stays_sequenced_without_gui():
    with private_dir() as directory:
        host, log = start(directory, sessions=1, producing=1, rate=200, history=0, retain=100000)
        try:
            sid = host.sessions[0]
            gui = Conn(host.socket)                       # a GUI attaches, then vanishes
            gui.call(op="subscribe", session=sid, after=-1, snapshot=True)
            time.sleep(0.5)
            gui.close()
            time.sleep(2.5)                               # nobody is attached while output continues
            records = read_log(log, sid)
            seqs = [s for s, _ in records]
            assert len(seqs) >= 400, len(seqs)            # about 200 records/s for 3 s
            assert seqs == list(range(len(seqs))), "the durable log has a gap or a duplicate"
            assert all(len(p) == 1024 for _, p in records)
            assert stat.S_IMODE(os.stat(log).st_mode) == 0o700
            assert all(stat.S_IMODE(os.stat(f).st_mode) == 0o600 for f in log.iterdir())
            # an agent created through a connection that then closes keeps running (it is owned by
            # the host, not by the thread that served the request) and dies with the host
            asker = Conn(host.socket)
            made = asker.call(op="session.create", kind="synthetic", rate=100, history=0)
            asker.close()
            time.sleep(1.0)
            probe = Conn(host.socket)
            entry = [x for x in probe.call(op="status")["sessions"] if x["session"] == made["session"]][0]
            assert entry["state"] == "running" and entry["seq"] > 20, entry
            agent_pids = [a["pid"] for a in probe.call(op="resources")["agents"]]
            assert len(agent_pids) == 2
            # a second subscription on one connection must not deliver every record twice
            twice = Conn(host.socket)
            twice.call(op="subscribe", session=made["session"], after=-1, snapshot=True)
            twice.call(op="subscribe", session=made["session"], after=-1, snapshot=True)
            assert [x for x in probe.call(op="status")["sessions"] if x["session"] == made["session"]][0]["subscribers"] == 1
            got = []
            while len(got) < 30:
                message = twice.read()
                if message.get("ev") == "rec":
                    got.append(message["seq"])
            assert got == list(range(got[0], got[0] + len(got))), "a record was delivered twice"
            # a peer that never reads its replies is cut off instead of growing the host
            baseline_rss = probe.call(op="resources")["rss_kb"]
            flood = Conn(host.socket)
            flood.sock.settimeout(1)
            for _ in range(60000):
                try:
                    flood.sock.sendall(b'{"op":"snapshot","session":"' + made["session"].encode() + b'"}\n')
                except OSError:
                    break
            time.sleep(1.0)
            assert probe.call(op="hello")["ok"] == 1           # the host is still serving others
            assert probe.call(op="resources")["rss_kb"] < baseline_rss + 48 * 1024, "unread replies grew the host"
            flood.sock.settimeout(3)
            closed = False
            try:
                while flood.sock.recv(1 << 20):
                    pass
                closed = True
            except ConnectionResetError:
                closed = True              # cut off with replies still unread
            except OSError:
                pass
            assert closed, "the host kept a peer that never reads"
            # a later view reattaches from its old cursor and sees exactly what followed
            back = Conn(host.socket)
            cursor = 100
            reply = back.call(op="subscribe", session=sid, after=cursor)
            assert reply["gap"] is False and reply["from"] == cursor + 1
            got = []
            while len(got) < 150:
                message = back.read()
                if message.get("ev") == "rec":
                    got.append(message["seq"])
            assert got == list(range(cursor + 1, cursor + 1 + len(got)))
            host_pid_check = agent_pids
        finally:
            host.stop()
        time.sleep(0.5)
        for pid in host_pid_check:
            assert not os.path.exists(f"/proc/{pid}") or open(f"/proc/{pid}/stat").read().split()[2] in ("Z", "X"), "an agent outlived its host"


def test_slow_subscriber_cannot_stall_host():
    # The queue is the margin of both views: the stalled one is dropped when it is full, and so is the attentive one when this process is held up for as
    # long as it takes to fill. 65,536 bytes were under 0.1 s of records, and 5 runs of 632 ended there in a silent timeout (measured, M30-P14); 3 MiB are
    # about 1.5 s (1,525 records), so the stalled view is still dropped well inside the 4 s and the attentive one has that long.
    with private_dir() as directory:
        host, log = start(directory, sessions=1, producing=1, rate=1000, history=0, retain=100000,
                          extra=["--queue-bytes", "3145728"])
        try:
            sid = host.sessions[0]
            slow = Conn(host.socket)                      # subscribes and never reads again
            slow.call(op="subscribe", session=sid, after=-1, snapshot=True)
            fast = Conn(host.socket)
            fast.call(op="subscribe", session=sid, after=-1, snapshot=True)
            probe = Conn(host.socket)
            first = probe.call(op="status")["sessions"][0]["seq"]
            started = time.monotonic()
            seqs = []
            while time.monotonic() - started < 4.0:
                message = fast.read()
                assert message.get("ev") != "overflow", f"the attentive view itself was dropped as slow, after {len(seqs)} records: it did not read for as long as the queue holds"
                if message.get("ev") == "rec":
                    seqs.append(message["seq"])
            elapsed = time.monotonic() - started
            last = probe.call(op="status")["sessions"][0]
            # the host kept producing at its own pace, and the attentive view got every record
            assert (last["seq"] - first) / elapsed > 800, (last["seq"] - first, elapsed)
            assert seqs == list(range(seqs[0], seqs[0] + len(seqs)))
            assert last["subscribers"] == 1               # only the stalled view was dropped
            # the stalled view is told to resynchronise instead of being left stuck
            slow.sock.settimeout(5)
            events = []
            try:
                while True:
                    events.append(slow.read())
                    if events[-1].get("ev") == "overflow":
                        break
            except (EOFError, socket.timeout):
                pass
            assert events and events[-1].get("ev") == "overflow"
            assert host.proc.poll() is None
        finally:
            host.stop()


def test_retention_boundary_reports_gap_and_snapshot():
    with private_dir() as directory:
        host, log = start(directory, sessions=1, producing=0, history=1000, retain=100)
        try:
            sid = host.sessions[0]
            conn = Conn(host.socket)
            status = conn.call(op="status")["sessions"][0]
            oldest, last = status["oldest"], status["seq"]
            # at least `retain` records are kept, trimmed in whole segments of retain/4
            assert last == 999 and 100 <= last - oldest + 1 <= 125, status
            files = list(log.glob(f"{sid}.*.seg"))
            assert len(read_log(log, sid)) <= 125                     # disk retention is bounded too
            assert files, "nothing was persisted"

            def subscribe(cursor):
                c = Conn(host.socket)
                reply = c.call(op="subscribe", session=sid, after=cursor)
                c.close()
                return reply

            inside = subscribe(oldest - 1)                  # the first retained record is still replayable
            assert inside["gap"] is False and inside["from"] == oldest
            outside = subscribe(oldest - 2)                 # one record older: the host cannot replay it
            assert outside["gap"] is True and outside["from"] == outside["snapshot"]["seq"] + 1
            assert subscribe(last)["gap"] is False          # nothing missed
            assert subscribe(last + 5)["gap"] is True       # a cursor from the future is not trusted
        finally:
            host.stop()


def test_retain_zero_keeps_every_record_and_the_oldest_is_the_first():
    """M25-P19 step 0 (the owner's rule of 2026-11-27: the record is whole): `--retain 0` drops nothing, so the oldest sequence stays 0 and a cursor before the first record is no gap."""
    with private_dir() as directory:
        host, log = start(directory, sessions=1, producing=0, history=5000, retain=0)
        try:
            sid = host.sessions[0]
            conn = Conn(host.socket)
            assert conn.call(op="hello")["retain"] == 0
            status = conn.call(op="status")["sessions"][0]
            assert status["oldest"] == 0 and status["seq"] == 4999, status
            assert [seq for seq, _ in read_log(log, sid)] == list(range(5000))      # every record is on disk, none dropped
            replay = Conn(host.socket)
            reply = replay.call(op="subscribe", session=sid, after=-1)
            assert reply["gap"] is False and reply["from"] == 0, reply
            replay.close()
        finally:
            host.stop()


def test_a_host_started_without_retain_keeps_every_record():
    """The default of `lico-host` is the whole record: more than the old default of 2048 records stay, and the host says so (`retain` 0 in its hello)."""
    import json
    import subprocess

    from lico_measure.rig import _host_command

    with private_dir() as directory:
        sock, log = os.path.join(directory, "host.sock"), os.path.join(directory, "log")
        os.makedirs(os.path.join(directory, "home"), exist_ok=True)
        launch_env = {**os.environ, "HOME": os.path.join(directory, "home"), "LICO_NOTIFY_BIN": ""}
        proc = subprocess.Popen([*_host_command("hostd"), "--socket", sock, "--sessions", "1", "--producing", "0", "--history", "3000",
                                 "--log-dir", log, "--agent", str(AGENT)], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, env=launch_env)
        try:
            sid = json.loads(proc.stdout.readline())["sessions"][0]
            conn = Conn(sock)
            assert conn.call(op="hello")["retain"] == 0
            status = conn.call(op="status")["sessions"][0]
            assert status["oldest"] == 0 and status["seq"] == 2999, status
            assert len(read_log(Path(log), sid)) == 3000
        finally:
            proc.kill()
            proc.wait()


def test_read_log_leaves_out_a_segment_the_host_dropped_between_the_listing_and_the_read():
    """R5m: the host removes its oldest segment at its retention while a test reads; the listing and the read are two steps, so a file of the listing can be
    gone. The read is then what it would have been a moment later: without that segment."""

    class Pruned(type(Path())):
        def glob(self, pattern):
            found = sorted(super().glob(pattern))
            found[0].unlink()                                         # the host prunes right after the listing
            return iter(found)

    def segment(path, first, count):
        path.write_bytes(b"".join(struct.pack("<IQ", 2, seq) + b"%02d" % seq for seq in range(first, first + count)))

    with private_dir() as directory:
        for first in (0, 3):
            segment(Path(directory) / f"s1.{first:020}.seg", first, 3)
        assert read_log(Path(directory), "s1") == [(0, b"00"), (1, b"01"), (2, b"02"), (3, b"03"), (4, b"04"), (5, b"05")]
        segment(Path(directory) / f"s1.{0:020}.seg", 0, 3)
        assert read_log(Pruned(directory), "s1") == [(3, b"03"), (4, b"04"), (5, b"05")]
        assert read_log(Path(directory), "s2") == []                       # a session with no segment reads as empty
        (Path(directory) / f"s3.{0:020}.seg").mkdir()
        with pytest.raises(IsADirectoryError):                            # only a segment that is gone is left out; any other trouble is said
            read_log(Path(directory), "s3")
