"""M25-P31 in the window: the first screen of a resumed conversation shows, in the gutter, the time each saying was said (year, month, day, hour, minute, second), not the moment of opening.

The record is an old one of Claude (September), so the time of opening cannot be mistaken for any of its lines. A private Xvfb and the simulated agent; nothing of the real machine is looked at.
"""

from __future__ import annotations

import calendar
import re
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.test_chats_resume_latest import _claude_lines, _text
from tests.test_codex_adapter import usual_umask, wait_for
from tests.test_new_session_screen import claude_args


def test_the_gutter_of_a_resumed_conversation_shows_the_times_it_was_said_and_not_the_time_of_opening():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        args, _received = claude_args(root)
        stamps = [f"2026-09-01T10:{5 * n:02d}:07.500Z" for n in range(6)]
        record = [{**_text("user" if n % 2 == 0 else "assistant", f"saying {n}"), "timestamp": stamps[n]} for n in range(6)]
        made: dict[str, str] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            acc = account(conn, "Work", "claude")
            state = Path(w.directory) / "state" / "lico"      # where the window's own host keeps its state, and so the folder of the account
            _claude_lines(state / "accounts" / acc / "claude" / "projects" / "w" / "cl-old.jsonl", str(proj), record, 1_760_000_000)
            opened = conn.call(op="session.create", kind="claude", account=acc, cwd=str(proj), mode="auto", resume_latest=True)
            assert opened["ok"] == 1 and opened["resumed"] is True, opened
            made["sid"] = opened["session"]

        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(root / "logs")], before_window=setup) as w:
            sid = made["sid"]
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            u0 = wait_for(lambda: (u := w.ui()) and len(u["tabs"]["items"]) == 1 and u)
            tab0 = u0["tabs"]["items"][0]
            w.click((tab0["rect"][0] + tab0["close_rect"][0]) / 2.0, (tab0["rect"][1] + tab0["rect"][3]) / 2.0)
            wait_for(lambda: (u := w.ui())["selected"] == sid and len(u["shown_lines"]) >= 6 and u)

            def drawn_times():
                now = w.ui()["times"]
                return now if now["session"] == sid and now["pending"] is False and now["gutter"] > 0 and len(now["drawn"]) >= 4 else None
            shown = wait_for(drawn_times, timeout=20)
            texts = [row[2] for row in shown["drawn"]]
            assert all(re.fullmatch(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d", text) for text in texts), texts
            said = {time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(calendar.timegm(time.strptime(stamp[:19], "%Y-%m-%dT%H:%M:%S")))) for stamp in stamps}
            assert set(texts) <= said, ("a row of the gutter shows a time that nobody said anything at:", sorted(set(texts) - said))
            assert len(set(texts)) >= 3, ("the sayings were said at different times and the gutter says so:", texts)
            assert time.strftime("%Y-%m-%d") not in {text[:10] for text in texts}, "no row shows today, the day of opening"
