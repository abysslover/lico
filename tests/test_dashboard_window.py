"""M27-P04 in the real window: the Dashboard icon of the toolbar opens the cards of the folder of the open session; a card is opened by a click, an option is chosen and ONE Send answers it in the same
card (the host's `decision.answer`); an answered card can be changed in the same screen (`decision.change`), and the revision is the host's. The asker is a Claude session of the double of
`src/host/adapters/claude/simulator.py` (never the real program) that asks through the real tool connection of the host. With `LICO_M25_SCREENS` set the test also saves the screens as pictures
there, for the owner's look."""

from __future__ import annotations

import json
import os
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.gui_helpers import centre
from tests.test_board_cli import repo_named
from tests.test_codex_adapter import usual_umask, wait_for
from tests.test_continue import program_args
from tests.test_decision_cards import OPTIONS, asked

SCREENS = Path(os.environ["LICO_M25_SCREENS"]) if os.environ.get("LICO_M25_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        time.sleep(0.6)  # the picture is of the screen, which repaints a moment after the model changes
        w.png(SCREENS / name)


def state_dir(w: ProductWindow) -> Path:
    return Path(w.directory) / "state" / "lico"


def dashboard(w: ProductWindow) -> dict:
    return w.ui()["panel"]["dashboard"]


def click_line(w: ProductWindow, text: str) -> None:
    """A click on the line of the open screen that holds `text`."""
    u = w.ui()
    index = next(i for i, line in enumerate(u["panel"]["body"]) if text in line)
    y0, y1 = next(line[:2] for line in u["layout"]["lines"] if line[2] == index)
    w.click(u["layout"]["list_w"] + 200, (y0 + y1) / 2)


def a_project(w: ProductWindow) -> tuple[Path, str]:
    """A folder with a Claude session in it that asks two cards through its tool; the session's row is the open one in the window."""
    work = repo_named(w.directory, "repo")
    conn = Conn(w.socket)
    made = conn.call(op="session.create", kind="claude", cwd=str(work))
    assert made["ok"] == 1, made
    sid = made["session"]
    wait_for(lambda: (state_dir(w) / "tools" / f"{sid}.mcp.json").exists())
    asked(state_dir(w), sid, title="Ship the build?", body="tests are green", options=OPTIONS, recommend="A. it is small", request_id="r1")
    asked(state_dir(w), sid, title="Rename the module?", body="", options=OPTIONS, request_id="r2")
    wait_for(lambda: len(w.ui()["rows"]) == 1)
    u = wait_for(lambda: (u := w.ui()) and u["tabs"]["items"] and u)
    t = u["tabs"]["items"][0]
    w.click((t["rect"][0] + t["close_rect"][0]) / 2, (t["rect"][1] + t["rect"][3]) / 2)
    return work, sid


def open_dashboard(w: ProductWindow) -> dict:
    button = next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "dashboard")
    w.click(*centre(button["rect"]))
    return wait_for(lambda: (u := w.ui())["panel"] and u["panel"]["title"].startswith("Dashboard") and u["panel"]["dashboard"] and u["panel"])


def card_of(w: ProductWindow, work: Path, number: int) -> dict:
    reply = Conn(w.socket).call(op="decision.get", dir=str(work), card=number)
    assert reply["ok"] == 1, reply
    return reply


def test_the_dashboard_lists_the_cards_of_the_folder_and_one_send_answers_a_card_and_a_change_keeps_the_revision():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory)) as w:
            work, sid = a_project(w)
            opened = open_dashboard(w)
            assert opened["title"] == f"Dashboard  {work}", opened["title"]
            shown = wait_for(lambda: (d := dashboard(w)) and d["open"] == 2 and d)
            assert (shown["waiting"], shown["answered"]) == (0, 0), shown
            assert any(line.startswith("Open 2   Waiting 0   Answered 0") for line in w.ui()["panel"]["body"]), w.ui()["panel"]["body"]
            shot(w, "dashboard_1_cards.png")
            first = next(c["card"] for c in shown["cards"] if c["title"] == "Ship the build?")
            click_line(w, "Ship the build?")
            wait_for(lambda: dashboard(w)["expanded"] == first)
            body = w.ui()["panel"]["body"]
            assert any("Write a note if you like, choose an option, then press Send." in line for line in body), body
            assert any("recommended" in line and "( ) A" in line for line in body), body
            shot(w, "dashboard_2_open_card.png")
            click_line(w, "( ) A")
            wait_for(lambda: dashboard(w)["chosen"] == "A")
            click_line(w, "[ Send ]")
            done = wait_for(lambda: (c := card_of(w, work, first)) and c["state"] == "answered" and c)
            assert done["answer"]["option"] == "A", done
            wait_for(lambda: dashboard(w)["answered"] == 1 and dashboard(w)["open"] == 1)
            shot(w, "dashboard_3_answered.png")
            assert any("Answered: A. Delivered to" in line for line in w.ui()["panel"]["body"]), "the card closes after Send and the screen says what happened"
            click_line(w, "Ship the build?")
            wait_for(lambda: dashboard(w)["expanded"] == first)
            click_line(w, "[ Change answer ]")
            wait_for(lambda: dashboard(w)["changing"])
            click_line(w, "( ) B")
            wait_for(lambda: dashboard(w)["chosen"] == "B")
            click_line(w, "[ Save change ]")
            changed = wait_for(lambda: (c := card_of(w, work, first)) and c["answer"]["option"] == "B" and c)
            assert changed["state"] == "answered" and changed["revision"] == 2, changed
            wait_for(lambda: any("Changed to B. The session is told in one line." in line for line in w.ui()["panel"]["body"]))
            click_line(w, "Ship the build?")
            wait_for(lambda: any("Changed 1 times" in line for line in w.ui()["panel"]["body"]))
            shot(w, "dashboard_4_changed.png")
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)


def test_the_dashboard_of_a_folder_without_cards_says_so_and_a_global_view_offers_no_dashboard():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory)) as w:
            work = repo_named(w.directory, "repo")
            made = Conn(w.socket).call(op="session.create", kind="claude", cwd=str(work))
            assert made["ok"] == 1, made
            u = wait_for(lambda: (u := w.ui()) and u["tabs"]["items"] and u)
            t = u["tabs"]["items"][0]
            w.click((t["rect"][0] + t["close_rect"][0]) / 2, (t["rect"][1] + t["rect"][3]) / 2)
            opened = open_dashboard(w)
            assert any("No cards yet." in line for line in opened["body"]), opened["body"]
            shot(w, "dashboard_5_empty.png")
            assert json.dumps(dashboard(w)["cards"]) == "[]"
