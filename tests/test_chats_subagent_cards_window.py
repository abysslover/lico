"""M25-P27 in the window: a conversation that had sub-agents has their number on its Chats card, left of its time and a little apart from it (no word; the hint row says it); the sub-agents
themselves are no cards; the sub-agents of a conversation whose record is gone are one card, its second line starting with `Deleted`, and a click on it opens nothing and says so; a Codex
conversation behind long instructions has its first question for a title. A private Xvfb, the default home of Codex made here with synthetic records: nothing of the real machine is looked at."""

from __future__ import annotations

import os
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.test_chats_subagents import GONE, HELPER_A, HELPER_B, LONG, MAIN, ORPHAN_1, ORPHAN_2, codex_record
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import claude_args
from tests.test_running_elsewhere_window import _centre


def test_the_card_has_the_number_of_its_sub_agents_the_sub_agents_are_no_cards_and_the_deleted_card_opens_nothing():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj-sub").resolve()
        proj.mkdir(mode=0o700)
        c_args, _rec = claude_args(root)

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            work = account(conn, "ClaudeWork", "claude")
            native = Path(w.directory) / "home" / ".codex"
            base = 1_760_000_000
            codex_record(native, MAIN, str(proj), "the main question", base + 10)
            codex_record(native, HELPER_A, str(proj), "a helper's task", base + 20, parent=MAIN)
            codex_record(native, HELPER_B, str(proj), "a helper of a helper", base + 30, parent=HELPER_A)
            codex_record(native, ORPHAN_1, str(proj), "orphan one", base + 40, parent=GONE)
            codex_record(native, ORPHAN_2, str(proj), "orphan two", base + 50, parent=GONE)
            codex_record(native, LONG, str(proj), "fix the sidebar width", base + 5, fill_kb=(70, 40, 120))
            opened = conn.call(op="session.create", kind="claude", account=work, mode="auto", cwd=str(proj), name="Here")
            assert opened["ok"] == 1, opened

        with ProductWindow(host_binary=LICO, host_args=[*c_args, "--log-dir", str(root / "logs")], env_extra={"LANG": "C.UTF-8"}, before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            u = wait_for(lambda: (x := w.ui()) and len(x["tabs"]["items"]) == 1 and x["sidebar"]["shown"] is True and x)
            tab = u["tabs"]["items"][0]
            w.click(*w.tab_body(tab["session"]))
            wait_for(lambda: (x := w.ui()) and x["sidebar"]["cwd"] == str(proj) and x["sidebar"]["parent"] and x)
            w.click(*_centre(w.ui()["sidebar"]["chats_tab_rect"]))
            listed = wait_for(lambda: (s := w.ui()["sidebar"]) and s["tab"] == "chats" and s["chats_loading"] is False and s["chats_total"] >= 3 and s)
            by_id = {e["provider_session"]: e for e in listed["chats_entries"]}
            assert {MAIN, GONE, LONG} <= set(by_id) and not {HELPER_A, HELPER_B, ORPHAN_1, ORPHAN_2} & set(by_id) and len(by_id) == 4, ("the helpers are no cards (the fourth is the session opened here); the Deleted card is one", sorted(by_id))

            main = by_id[MAIN]
            assert (main["count"], main["deleted"]) == ("2", False), main
            c, t, time_ = main["count_rect"], main["title_rect"], main["time_rect"]
            assert c[0] < c[2] < time_[0] and time_[0] - c[2] >= 5 and t[2] <= c[0], ("the number is left of the time with a gap and the title stops before it", c, t, time_)
            assert (c[1], c[3]) == (time_[1], time_[3]), "on the line of the time"
            assert by_id[LONG]["count"] == "" and by_id[LONG]["count_rect"] == [0.0] * 4 and by_id[LONG]["title_shown"].startswith("fix the sidebar width"), by_id[LONG]

            gone = by_id[GONE]
            assert (gone["count"], gone["deleted"], gone["title_shown"]) == ("2", True, "codex (019a2222)"), gone
            w.move(*_centre(gone["title_rect"]))
            wait_for(lambda: any(line.startswith("Deleted:") for line in w.ui()["tip"]["lines"]))   # the box beside the card says it (M33-P39)
            before = len(w.ui()["tabs"]["items"])
            w.click(*_centre(gone["title_rect"]))
            flash = wait_for(lambda: (f := w.ui()["sidebar"]["dirmenu"]["flash"]) and f)
            assert flash.startswith("Deleted") and len(w.ui()["tabs"]["items"]) == before, ("a click on the Deleted card opens nothing and says so", flash)
