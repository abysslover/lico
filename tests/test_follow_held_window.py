"""M25-P32 in the window: a conversation that another process drives grows in its tab while the window shows it, each line with the time it was said, and the box opens when that process is gone.

The record is an old one of Claude (September) and the other process is a plain process of the test started with `--resume <id>`; a private Xvfb and the simulated agent, nothing of the real machine
is looked at.
"""

from __future__ import annotations

import calendar
import json
import subprocess
import sys
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.test_chats_resume_latest import _claude_lines, _text
from tests.test_codex_adapter import usual_umask, wait_for
from tests.test_new_session_screen import claude_args

CONVERSATION = "cl-follow-window"


def stamp(day, minute, second):
    return f"2026-09-{day:02d}T10:{minute:02d}:{second:02d}.500Z"


def local(text):
    return time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(calendar.timegm(time.strptime(text[:19], "%Y-%m-%dT%H:%M:%S"))))


def test_the_tab_of_a_held_conversation_grows_with_the_real_times_and_the_box_opens_when_the_holder_is_gone():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        args, _received = claude_args(root)
        first = [{**_text("user" if n % 2 == 0 else "assistant", f"first saying {n}"), "timestamp": stamp(1, 5 * n, 7)} for n in range(4)]
        made: dict[str, object] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            acc = account(conn, "Work", "claude")
            state = Path(w.directory) / "state" / "lico"
            made["record"] = state / "accounts" / acc / "claude" / "projects" / "w" / f"{CONVERSATION}.jsonl"
            _claude_lines(made["record"], str(proj), first, 1_760_000_000)
            opened = conn.call(op="session.create", kind="claude", account=acc, cwd=str(proj), mode="auto", resume_id=CONVERSATION)
            assert opened["ok"] == 1, opened
            made["sid"] = opened["session"]

        holder = None
        try:
            with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(root / "logs")], before_window=setup) as w:
                sid, record = made["sid"], made["record"]
                w.proc.stdin.write("load\n")
                w.proc.stdin.flush()
                u0 = wait_for(lambda: (u := w.ui()) and len(u["tabs"]["items"]) == 1 and u)
                tab0 = u0["tabs"]["items"][0]
                w.click((tab0["rect"][0] + tab0["close_rect"][0]) / 2.0, (tab0["rect"][1] + tab0["rect"][3]) / 2.0)
                wait_for(lambda: (u := w.ui())["selected"] == sid and any("first saying 3" in str(line) for line in u["shown_lines"]) and u)

                holder = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)", "--resume", CONVERSATION], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
                wait_for(lambda: "읽기 전용" in w.ui()["header"] and w.ui(), timeout=20)

                late = [(2, 0, 3, "user", "second saying 0"), (2, 1, 9, "assistant", "second saying 1")]
                with open(record, "ab") as out:
                    for day, minute, second, role, text in late:
                        out.write((json.dumps({"cwd": str(proj), **_text(role, text), "timestamp": stamp(day, minute, second)}) + "\n").encode())
                wait_for(lambda: any("second saying 1" in str(line) for line in w.ui()["shown_lines"]), timeout=20)

                def drawn():
                    now = w.ui()["times"]
                    return now if now["session"] == sid and now["pending"] is False and now["gutter"] > 0 and {local(stamp(2, 0, 3)), local(stamp(2, 1, 9))} <= {row[2] for row in now["drawn"]} else None

                shown = wait_for(drawn, timeout=20)
                assert time.strftime("%Y-%m-%d") not in {row[2][:10] for row in shown["drawn"]}, "no row shows today: every line has the time it was said"

                holder.kill()
                holder.wait()
                holder = None
                wait_for(lambda: "읽기 전용" not in w.ui()["header"] and w.ui(), timeout=20)
        finally:
            if holder is not None:
                holder.kill()
                holder.wait()
