"""M31-P07h and M31-P07n in the window (the owner's reports of 2026-12-25): a person who goes to another conversation and comes back sees the earlier sayings again, also when the last answer is so long
that a whole page of the log goes into its one folded row; since P07n the screen is filled with them and no wheel is needed."""

from __future__ import annotations

import os
import re
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.adapter_helpers import claude_args, new_claude, records, status_of, usual_umask, wait_for
from tests.gui_helpers import centre

SCREENS = Path(os.environ["LICO_P03_SCREENS"]) if os.environ.get("LICO_P03_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        w.settled()
        w.png(SCREENS / name)


def test_the_sayings_above_a_very_long_answer_are_on_the_screen_after_a_visit_to_another_conversation():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        args, _received = claude_args(root)
        made: dict[str, str] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            assert conn.call(op="settings.set", fold_answers=True)["ok"] == 1
            acc = account(conn, "Work", "claude")
            made["long"], gen = new_claude(conn, account=acc, mode="auto", name="long")
            for n, text in enumerate(["the very first question", "lines:900"], 1):
                assert conn.call(op="input", session=made["long"], generation=gen, request_id=f"q{n}", text=text)["ok"] == 1
                wait_for(lambda: status_of(conn, made["long"])["activity"] == "idle" and records(root / "logs", made["long"]).count("[turn completed]") >= n)
            made["other"], _ = new_claude(conn, account=acc, mode="auto", name="other")

        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(root / "logs")], before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            for name in ("long", "other", "long"):
                w.click(*w.tab_body(made[name]))
                wait_for(lambda: w.ui()["selected"] == made[name])
            wait_for(lambda: w.ui()["lines_buffered"] > 0)
            wait_for(lambda: any("the very first question" in row for row in w.ui()["screen"]))        # with no wheel (M31-P07n): the long answer is one folded row and leaves room for what was said before it


def test_a_long_text_a_person_wrote_is_all_there_from_its_first_word_to_its_last():
    """The owner's report of 2026-12-26 (M31-P07q): the end of a long text was cut and could not be opened. One paragraph with no line break, of about four screens, and a list of thirty lines."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        args, _received = claude_args(root)
        paragraph = " ".join(f"낱말{n}번은 여기에 있습니다." for n in range(700))
        listed = "\n".join(f"{n}번째 줄입니다" for n in range(30))
        made: dict[str, object] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            made["conn"] = conn
            made["sid"], made["gen"] = new_claude(conn, account=account(conn, "Work", "claude"), mode="auto", name="long")

        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(root / "logs")], before_window=setup) as w:
            conn, sid = made["conn"], made["sid"]
            w.click(*w.tab_body(sid))
            wait_for(lambda: w.ui()["selected"] == sid)
            for n, text in enumerate([paragraph, listed], 1):
                assert conn.call(op="input", session=sid, generation=made["gen"], request_id=f"q{n}", text=text)["ok"] == 1
                wait_for(lambda: records(root / "logs", sid).count("[turn completed]") >= n)

            def whole(rows: list[str], lead: str) -> None:
                said = " ".join(rows)
                assert lead + paragraph in said, "all of the paragraph, in its order"
                assert all(any(f"{n}번째 줄입니다" in row for row in rows) for n in range(30)), "all of the list"

            rows = wait_for(lambda: (u := w.ui()) and any("29번째 줄입니다" in row for row in u["shown_lines"]) and u["shown_lines"])
            whole(rows, ">> ")                                       # what the person wrote
            whole(rows, "echo: ")                                    # and what the program answered, in one paragraph as long
            shot(w, "long_end.png")
            seen = []
            for _ in range(80):                                      # the wheel goes through all of it: the bottom of the screen comes to every part of the paragraph
                seen.append(w.ui()["screen"][-1])
                w.click(700, 300, button=4, times=4)
                w.settled()
                if w.ui()["screen"][-1] == seen[-1]:
                    break
            at = [int(found[1]) for row in seen if (found := re.search(r"낱말(\d+)번은", row))]
            steps = [abs(a - b) for a, b in zip(at, at[1:]) if a > b]
            assert len(at) > 8 and max(steps) < 100, ("no step jumps over a part that was not on the screen (a screen holds some 130 of these words)", at)
            assert any("낱말0번은" in row for row in w.ui()["screen"]), "the first word is on the screen at the top"
            shot(w, "long_top.png")
            w.key("End")
            wait_for(lambda: "29번째 줄입니다" in w.ui()["screen"][-1])
            # M31-P07y: while older words are shown a line says so, with a button that goes to the newest ones at once
            wait_for(lambda: w.ui()["newest"]["button"] is None)
            w.click(700, 300, button=4, times=6)
            button = wait_for(lambda: w.ui()["newest"]["button"])
            assert "29번째 줄입니다" not in w.ui()["screen"][-1]
            shot(w, "older_words.png")
            w.click(*centre(button))
            wait_for(lambda: (u := w.ui()) and u["newest"]["button"] is None and "29번째 줄입니다" in u["screen"][-1])
