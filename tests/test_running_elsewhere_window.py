"""M11-P02 in the window: the Chats tab marks a chat that another program is writing, the card of it refuses Resume in the window and so does the host (New works; M27-P04: the `+ New chat` dialog is gone), and an empty Resume
says how many chats of the folder are under other accounts and homes. The other program is a script named `claude` that waits in the folder (M31-P02: the write of a moment ago alone
refuses nothing when no program can be the writer). A private Xvfb, synthetic homes, mocked providers: no real terminal or home is looked at."""

from __future__ import annotations

import os
import subprocess
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.domain_helpers import _seed_claude_jsonl
from tests.adapter_helpers import argv_of
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import claude_args


def _centre(rect: list[float]) -> tuple[float, float]:
    return (rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0


def _key(w: ProductWindow, *keys: str) -> None:
    subprocess.run(["xdotool", "key", *keys], env=w.env, check=True)


def test_the_window_marks_a_live_chat_refuses_its_resume_allows_new_and_hints_where_the_other_chats_are():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj-alpha").resolve()
        proj.mkdir(mode=0o700)
        c_args, c_rec = claude_args(root)
        fake = root / "fakebin" / "claude"
        fake.parent.mkdir()
        fake.write_text("#!/bin/sh\ni=0\nwhile [ $i -lt 600 ]; do sleep 1; i=$((i+1)); done\n")
        fake.chmod(0o755)
        terminal = subprocess.Popen([str(fake)], cwd=proj)  # "Claude Code in another terminal", in the project folder
        try:
            def setup(w: ProductWindow) -> None:
                conn = Conn(w.socket)
                work, _empty = account(conn, "ClaudeWork", "claude"), account(conn, "EmptyOne", "claude")
                home = Path(w.directory) / "state" / "lico" / "accounts" / work / "claude"
                live = _seed_claude_jsonl(home, "p", "cl-live", str(proj), "chat that another terminal writes", "answer", int(time.time()))
                os.utime(live, (time.time(), time.time()))
                _seed_claude_jsonl(home, "p", "cl-closed", str(proj), "chat that is closed", "answer", 1_760_000_100)
                _seed_claude_jsonl(Path(w.directory) / "home" / ".claude", "p", "cl-native", str(proj), "chat of the default home", "answer", 1_760_000_050)
                opened = conn.call(op="session.create", kind="claude", account=work, mode="auto", cwd=str(proj), name="Here")
                assert opened["ok"] == 1, opened

            with ProductWindow(host_binary=LICO, host_args=[*c_args, "--log-dir", str(root / "logs")], env_extra={"LANG": "C.UTF-8"}, before_window=setup) as w:
                w.proc.stdin.write("load\n")
                w.proc.stdin.flush()
                u = wait_for(lambda: (x := w.ui()) and len(x["tabs"]["items"]) == 1 and x["sidebar"]["shown"] is True and x)
                tab = u["tabs"]["items"][0]
                w.click(*w.tab_body(tab["session"]))
                wait_for(lambda: (x := w.ui()) and x["sidebar"]["cwd"] == str(proj) and x["sidebar"]["parent"] and x)
                assert "native_prompt" not in w.ui()["sidebar"]  # the default home has a chat and is on by default: no question is asked (M22-P03: the question is gone from the window)

                # the Chats tab marks the chat that is being written, not the closed one
                w.click(*_centre(w.ui()["sidebar"]["chats_tab_rect"]))
                listed = wait_for(lambda: (s := w.ui()["sidebar"]) and s["tab"] == "chats" and s["chats_loading"] is False and s["chats_total"] >= 2 and s)
                by_id = {e["provider_session"]: e for e in listed["chats_entries"]}
                assert by_id["cl-live"]["running_elsewhere"] is True and by_id["cl-closed"]["running_elsewhere"] is False, by_id

                # M27-P04: the `+ New chat` dialog is gone. The card of the live chat is refused in the window (no tab, no start, the reason in the header), the host refuses the same Resume for a script,
                # and a New session is allowed (the host operation the dialog's New used)
                live_card = by_id["cl-live"]
                assert "chat that another terminal writes" in live_card["title"], live_card["title"]
                before_tabs, before_starts = len(w.ui()["tabs"]["items"]), len(argv_of(c_rec))
                w.click(*_centre(live_card["rect"]))
                wait_for(lambda: "running in another terminal; it cannot be resumed from here" in w.ui()["header"])
                assert len(w.ui()["tabs"]["items"]) == before_tabs and len(argv_of(c_rec)) == before_starts, "nothing was started"
                conn = Conn(w.socket)
                work = next(a["account"] for a in conn.call(op="account.list")["accounts"] if a["label"] == "ClaudeWork")
                refused = conn.call(op="session.create", kind="claude", account=work, cwd=str(proj), mode="auto", resume_latest=True)
                assert refused["ok"] == 0 and refused["error"] == "chat_running_elsewhere", refused
                assert len(w.ui()["tabs"]["items"]) == before_tabs and len(argv_of(c_rec)) == before_starts, "nothing was started"
                fresh = conn.call(op="session.create", kind="claude", account=work, cwd=str(proj), mode="auto")
                assert fresh["ok"] == 1, fresh
                wait_for(lambda: len(w.ui()["tabs"]["items"]) == before_tabs + 1)
                wait_for(lambda: len(argv_of(c_rec)) == before_starts + 1)
                assert "--resume" not in argv_of(c_rec)[-1], argv_of(c_rec)[-1]

                # an account without a chat here: Resume would open a new one, and the host's note says where the other chats are
                empty = next(a["account"] for a in conn.call(op="account.list")["accounts"] if a["label"] == "EmptyOne")
                hinted = conn.call(op="session.create", kind="claude", account=empty, cwd=str(proj), mode="auto", resume_latest=True)
                assert hinted["ok"] == 1 and hinted["resumed"] is False, hinted
                note = hinted["note"]
                assert "3 chats of this folder exist under other accounts or homes (" in note and "ClaudeWork: 2" in note and "Native (~/.claude): 1" in note, note
                assert "chat of the default home" not in note, "counts only, no title"
        finally:
            terminal.kill()
            terminal.wait()
