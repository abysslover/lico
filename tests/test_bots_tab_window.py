"""M27-P04 in the real window: the Bots tab is the third tab of the left side; it lists the Bots the window knows (a Bot of a folder, then the global Bots) and ends with the line that makes a global Bot;
the robot of the toolbar says what it does for the folder the window shows (`Make a Bot for this folder`, then `This folder has its Bot`), and the toolbar is in the owner's order with the theme
alone at the right. The program is the double of `src/host/adapters/claude/simulator.py` (never the real one). With `LICO_M25_SCREENS` set the test also saves the screens as pictures there, for the
owner's look."""

from __future__ import annotations

import os
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.gui_helpers import centre, last_in
from tests.test_board_cli import repo_named
from tests.adapter_helpers import usual_umask, wait_for
from tests.domain_helpers import program_args

SCREENS = Path(os.environ["LICO_M25_SCREENS"]) if os.environ.get("LICO_M25_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        time.sleep(0.6)  # the picture is of the screen, which repaints a moment after the model changes
        w.png(SCREENS / name)


def buttons(w: ProductWindow) -> list[dict]:
    return wait_for(lambda: (b := w.ui()["toolbar"]["buttons"]) and all(x["rect"] for x in b) and b)


def test_the_toolbar_is_in_the_owners_order_with_the_theme_alone_at_the_right():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory)) as w:
            bar = buttons(w)
            assert [b["id"] for b in bar] == ["accounts", "new_bot", "new_session", "words", "new_browser", "new_terminal", "dashboard", "call_tab", "fold_answers", "chat_verbosity", "theme"], [b["id"] for b in bar]
            gap = lambda a, b: bar[b]["rect"][0] - bar[a]["rect"][2]
            assert gap(1, 2) < gap(0, 1) and gap(2, 3) > gap(1, 2) and gap(3, 4) < gap(2, 3) and gap(4, 5) < gap(5, 6), "the icons are grouped: account, Bot and new session, search/browser/terminal, Dashboard"
            assert bar[-4]["rect"][0] > 900 and bar[-3]["rect"][0] > bar[-4]["rect"][2] and bar[-2]["rect"][0] > bar[-3]["rect"][2] and bar[-1]["rect"][0] > bar[-2]["rect"][2] and bar[-5]["rect"][2] < 700, "call_tab, fold_answers, chat_verbosity and theme sit together at the right edge"
            shot(w, "project_1_toolbar.png")


def test_the_bots_tab_lists_the_bot_of_the_folder_and_ends_with_the_line_of_a_global_bot_and_the_robot_follows_the_folder():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=last_in(lambda w: repo_named(w.directory, "repo"))) as w:  # M29-P19: the window of a person who works in the project
            work = Path(w.directory) / "work" / "repo"
            conn = Conn(w.socket)
            made = conn.call(op="session.create", kind="claude", cwd=str(work))
            assert made["ok"] == 1, made
            tab = wait_for(lambda: (u := w.ui()) and u["tabs"]["items"] and u["tabs"]["items"][0])
            w.click(*w.tab_body(tab["session"]))
            robot = lambda: next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "new_bot")["label"]
            assert wait_for(lambda: robot() == "Make a Bot for this folder" and robot())
            pinned = conn.call(op="bot.pin", dir=str(work), kind="claude")
            assert pinned["ok"] == 1, pinned
            wait_for(lambda: len(w.ui()["rows"]) == 2)
            global_one = conn.call(op="session.create", kind="claude")  # a session of the Bots place: a global Bot
            assert global_one["ok"] == 1, global_one
            wait_for(lambda: len(w.ui()["rows"]) == 3)
            w.click(*centre(w.ui()["sidebar"]["bots_tab_rect"]))
            side = wait_for(lambda: (s := w.ui()["sidebar"]) and s["tab"] == "bots" and s["bots_lines"] and s)
            assert side["tab_labels"] == ["Directories", "Chats", "Bots"], side["tab_labels"]
            assert side["bots_lines"] == [pinned["session"], global_one["session"], ""], side["bots_lines"]
            shot(w, "project_2_bots_tab.png")
            w.click(*centre(w.ui()["sidebar"]["dir_tab_rect"]))
            wait_for(lambda: w.ui()["sidebar"]["tab"] == "directories")
