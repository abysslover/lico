"""The place of a tab is read from the settled window (M28-P09-S6f).

The tabs stand in the order in which their sessions were opened and nothing a session says moves one (M29-P17; until then the order followed the last
activity). A place still changes when a tab is opened, closed or pinned, and the window learns of that by the next list of the sessions it takes from
the host; a test that read a place before that list pressed another tab after it. `ProductWindow.settled` gives the window's account once every session it lists is as the host says at that moment and its last frame was drawn
after the last list that left one to draw (the window counts them: `frame.listings`, `frame.listing_wanted`, `frame.listing_drawn`); `tab` and `tab_body` read a place from that account.

M29-P19: the strip shows the tabs of the folder the left side lists (the owner's words of 2026-12-22: once the folder is decided, the sessions that belong to it are shown, the browser tabs
and the terminals among them, and none of another folder). The last test is a real window with the doubles of the programs, the fake engine of the browser tests and `/bin/sh` as the
shell: two projects with their conversations, a terminal and a browser tab; the strip of each project; the tab in front that stays; the tab of no folder that is in both; and the box that
says a conversation of the other project waits, with the press that goes there."""
from __future__ import annotations

import os
import subprocess
import time
from pathlib import Path

import pytest

from lico_measure import captures
from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.test_activity import begin
from tests.adapter_helpers import new_claude, status_of
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import claude_args
from tests.domain_helpers import program_args
from tests.gui_helpers import centre, last_in, side, walk
from tests.test_board_cli import repo_named
from tests.test_browser_tab import browser, fake_engine, open_tab
from tests.test_terminal_tab import rig, term, terminal_from_the_icon


SCREENS = Path(os.environ["LICO_P03_SCREENS"]) if os.environ.get("LICO_P03_SCREENS") else None   # pictures of the window kept for the owner when it is set


def keep(w, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        w.png(SCREENS / name)


def order(account: dict) -> list[str]:
    return [t["session"] for t in account["tabs"]["items"]]


def test_a_session_that_speaks_keeps_its_tab_where_it_is_and_a_press_at_the_settled_place_reaches_the_tab_it_names():
    with usual_umask(), private_dir() as directory:
        args, _ = claude_args(directory)
        made: dict = {}

        def first(w):
            conn = Conn(w.socket)
            made["one"] = new_claude(conn, name="one")
            made["two"] = new_claude(conn, name="two")

        with ProductWindow(host_binary=LICO, host_args=args, before_window=first) as w:
            conn = Conn(w.socket, timeout=30)
            before = w.settled()
            assert before["frame"]["listings"] >= 1 and before["frame"]["listing_drawn"] >= before["frame"]["listing_wanted"] >= 1
            assert order(before) == [made["one"][0], made["two"][0]], "the tabs stand in the order in which the sessions were opened"
            last = order(before)[-1]                                  # the tab at the end speaks: it stays at the end
            other = order(before)[0]
            keep(w, "tabs_before_the_last_one_speaks.png")
            generation = dict([made["one"], made["two"]])[last]
            newest = max(status_of(conn, s)["last_active_at"] for s in order(before))
            wait_for(lambda: int(time.time()) > newest)               # the time of an activity is in whole seconds: the next one must be a later second
            begin(conn, last, generation, "lines:2", rid="speak")
            wait_for(lambda: (s := status_of(conn, last)).get("activity") == "idle" and s["last_active_at"] > newest)
            after = w.settled()
            assert order(after) == [other, last], "the session that spoke is still the last tab in the account of the settled window"
            keep(w, "tabs_after_the_last_one_spoke.png")
            assert {r["session"]: r["last_active_at"] for r in after["rows"]} == {s: status_of(conn, s)["last_active_at"] for s in order(after)}
            for session in (other, last, other):
                w.click(*w.tab_body(session))
                wait_for(lambda: w.ui()["selected"] == session)


def test_a_tab_dragged_into_a_gap_stands_there_for_the_window_and_the_host_and_the_pinned_bot_stays_the_first():
    """M29-P18: the person moves a tab by dragging it. The bar in the gap says where it would land; the release asks the host (`session.place`), so the order is the
    host's and another window or a restart shows the same. A pinned Bot's tab is not dragged and nothing lands before it; a release far from the strip and Esc move nothing."""
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=last_in(lambda w: repo_named(w.directory, "repo"))) as w:  # the window of a person who works in the Bot's folder
            conn = Conn(w.socket, timeout=30)
            pinned = conn.call(op="bot.pin", dir=str(Path(w.directory) / "work" / "repo"), kind="claude")
            assert pinned["ok"] == 1, pinned
            bot = pinned["session"]
            a, b, c = (new_claude(conn, name=name)[0] for name in ("one", "two", "three"))
            wait_for(lambda: order(w.settled()) == [bot, a, b, c])
            wid = w.window_id()
            hosts = lambda: [s["session"] for s in conn.call(op="status")["sessions"] if s["session"] != bot]

            def pointer(*words):
                subprocess.run(["xdotool", *map(str, words)], env=w.env, check=True)

            def held(session, x, y):
                """The tab of `session` is pressed, held and brought to (x, y) in the window in a few moves; what the window says of the drag there."""
                x0, y0 = w.tab_body(session)
                pointer("mousemove", "--window", wid, int(x0), int(y0), "mousedown", 1)
                for step in range(1, 5):
                    pointer("mousemove", "--window", wid, int(x0 + (x - x0) * step / 4), int(y0 + (y - y0) * step / 4))
                return wait_for(lambda: (u := w.ui()) and u["selected"] == session and u["tabs"]["drag"] is not None and u["tabs"])

            def gap_before(session):
                rect = w.tab(session)["rect"]
                return rect[0] + 4.0, (rect[1] + rect[3]) / 2.0

            # 1. the last tab is dragged into the gap between the first two: the bar stands in that gap, and after the release the tab does
            x, y = gap_before(b)
            held(c, x, y)
            tabs = wait_for(lambda: (t := w.ui()["tabs"]) and t["drag"] and t["drag"]["mark_x"] is not None and t)  # the bar is placed by the frame that draws it, a moment after the drag knows where it lands
            edge = {t["session"]: t["rect"] for t in tabs["items"]}
            assert tabs["drag"]["session"] == c and tabs["drag"]["lands"] and tabs["drag"]["before"] == b
            assert edge[a][2] <= tabs["drag"]["mark_x"] <= edge[b][0], "the bar is in the gap between the two tabs"
            assert order(w.settled()) == [bot, a, b, c] and hosts() == [a, b, c], "nothing has moved while the button is held"
            keep(w, "tab_drag_1_the_bar_in_the_gap.png")
            pointer("mouseup", 1)
            wait_for(lambda: order(w.settled()) == [bot, a, c, b] and w.ui()["tabs"]["drag"] is None)
            assert hosts() == [a, c, b], "the host's list has the new order: it is the one every window and a restart show"
            keep(w, "tab_drag_2_the_tab_at_its_new_place.png")
            # 2. over the pinned Bot nothing lands before it: the tab becomes the first after the pinned one
            x, y = w.tab_body(bot)
            tabs = held(b, x, y)
            assert tabs["drag"]["lands"] and tabs["drag"]["before"] == a, "the first place after the pinned Bot"
            pointer("mouseup", 1)
            wait_for(lambda: order(w.settled()) == [bot, b, a, c])
            assert hosts() == [b, a, c]
            # 3. past the last tab is the last place
            rect = w.tab(c)["rect"]
            tabs = held(b, rect[2] + 40.0, (rect[1] + rect[3]) / 2.0)
            assert tabs["drag"]["lands"] and tabs["drag"]["before"] is None
            pointer("mouseup", 1)
            wait_for(lambda: order(w.settled()) == [bot, a, c, b])
            assert hosts() == [a, c, b]
            # 4. a release far below the strip, Esc, a plain click and a pull at the pinned tab move nothing
            x, y = gap_before(a)
            tabs = held(b, x, y + 300.0)
            assert tabs["drag"] == {"session": b, "lands": False, "before": None, "mark_x": None}
            pointer("mouseup", 1)
            wait_for(lambda: w.ui()["tabs"]["drag"] is None)
            assert held(b, x, y)["drag"]["before"] == a
            w.key("Escape")
            assert w.ui()["tabs"]["drag"] is None, "Esc lets the tab go where it was"
            pointer("mouseup", 1)
            x0, y0 = w.tab_body(bot)
            pointer("mousemove", "--window", wid, int(x0), int(y0), "mousedown", 1, "mousemove", "--window", wid, int(x), int(y + 2), "mousemove", "--window", wid, int(x + 3), int(y))
            wait_for(lambda: w.ui()["selected"] == bot)
            assert w.ui()["tabs"]["drag"] is None, "a pinned Bot's tab is not dragged"
            pointer("mouseup", 1)
            w.click(*w.tab_body(c))
            wait_for(lambda: w.ui()["selected"] == c)
            assert order(w.settled()) == [bot, a, c, b] and hosts() == [a, c, b] and w.ui()["sidebar"]["dirmenu"]["flash"] is None, "no refusal was shown"


def test_a_tab_that_is_closed_and_opened_again_is_the_last_tab_and_no_other_tab_moves():
    """M29-P20 (the owner's answer to the card OD-235): a tab that was dismissed with its cross and is opened again from its card in Chats stands last, as a new tab does. The two
    tabs that stayed do not move when it comes back, the host's list is in the same order, and the order is the same after the next list from the host."""
    with usual_umask(), private_dir() as directory:
        made: dict = {}

        def first(w):
            conn = Conn(w.socket)
            work = Path(w.directory) / "work" / "repo"
            for name in ("one", "two", "three"):
                made[name] = new_claude(conn, name=name, cwd=str(work))
            begin(conn, *made["one"], "lines:2", rid="said")           # it has a conversation: the cross dismisses its tab and deletes nothing
            wait_for(lambda: status_of(conn, made["one"][0]).get("activity") == "idle" and status_of(conn, made["one"][0])["seq"] > 2)

        with ProductWindow(host_binary=LICO, host_args=claude_args(directory)[0], before_window=last_in(lambda w: repo_named(w.directory, "repo"), first)) as w:
            conn = Conn(w.socket, timeout=30)
            one, two, three = (made[name][0] for name in ("one", "two", "three"))
            hosts = lambda: [s["session"] for s in conn.call(op="status")["sessions"]]
            assert order(w.settled()) == [one, two, three] == hosts()
            keep(w, "reopened_1_three_tabs.png")
            # 1. the cross of the first tab: the tab is gone, the two after it come one place nearer, and the host keeps the session at its place of the list
            w.click(*centre(w.tab(one)["close_rect"]))
            wait_for(lambda: status_of(conn, one).get("tab_closed") is True and status_of(conn, one)["state"] == "disconnected")
            wait_for(lambda: order(w.settled()) == [two, three])
            assert hosts() == [one, two, three]
            places = {s: w.tab(s)["rect"] for s in (two, three)}
            keep(w, "reopened_2_the_first_tab_closed.png")
            # 2. its card in Chats: the tab comes back as the last one, in front; the two others stand where they stood
            w.click(*centre(w.ui()["sidebar"]["chats_tab_rect"]))
            card = wait_for(lambda: (s := w.ui()["sidebar"]) and s["chats_loading"] is False and next((e for e in s["chats_entries"] if e["open_session"] == one and e["rect"]), None))
            assert card["state"] == "closed", card
            w.click(*centre(card["rect"]))
            wait_for(lambda: w.ui()["selected"] == one and status_of(conn, one)["state"] == "running" and "tab_closed" not in status_of(conn, one))
            back = wait_for(lambda: (a := w.settled()) and order(a) == [two, three, one] and a)
            assert hosts() == [two, three, one], "the host's list is in the order of the tabs"
            assert {s: w.tab(s)["rect"] for s in (two, three)} == places, "no other tab moved when the tab came back"
            assert back["tabs"]["items"][-1]["session"] == one
            keep(w, "reopened_3_back_as_the_last_tab.png")


class ScriptedWindow(ProductWindow):
    """A window that is not started: its accounts are the ones a test gives it, one for each time it is asked."""

    def __init__(self, accounts: list[dict]):
        self.socket, self.accounts, self.asked = "unused", accounts, 0

    def ui(self) -> dict:
        self.asked += 1
        return self.accounts[min(self.asked, len(self.accounts)) - 1]


def account(listings: int, wanted: int, drawn: int, last_active_at: int, tabs: tuple[str, ...] = ("s1",)) -> dict:
    return {"frame": {"listings": listings, "listing_wanted": wanted, "listing_drawn": drawn}, "rows": [{"session": "s1", "state": "running", "activity": "idle", "last_active_at": last_active_at}],
            "tabs": {"items": [{"session": s, "rect": [10.0, 0.0, 110.0, 20.0], "close_rect": [90.0, 0.0, 110.0, 20.0]} for s in tabs]}}


def test_the_settled_account_is_the_first_one_whose_rows_are_what_the_host_says_and_whose_frame_is_of_its_last_list(monkeypatch):
    class Host:
        """The host says one session, idle, last active at 7 (its `state_at` is older and a session without a provider is not a row of the window)."""
        closed, last_active_at, state_at = 0, 7, 3

        def __init__(self, path, timeout=10.0):
            assert path == "unused"

        def call(self, **request):
            assert request == {"op": "status"}
            return {"sessions": [{"session": "s1", "provider": "claude", "state": "running", "activity": "idle", "last_active_at": Host.last_active_at, "state_at": Host.state_at}, {"session": "synthetic", "state": "running"}]}

        def close(self):
            Host.closed += 1

    monkeypatch.setattr(captures, "ProtoConn", Host)
    monkeypatch.setattr(captures.time, "sleep", lambda seconds: None)
    stale, no_list, owed, good = account(4, 4, 4, 5), account(0, 0, 0, 7), account(4, 4, 3, 7), account(9, 4, 4, 7)   # `good`: five lists since changed nothing
    w = ScriptedWindow([stale, no_list, owed, good])
    assert w.settled() is good and w.asked == 4, "an older time of activity, no list taken yet and a frame owed for a newer list are each not settled"
    assert Host.closed == 1, "the connection the question was asked on is closed"
    assert ScriptedWindow([good]).tab("s1")["rect"] == [10.0, 0.0, 110.0, 20.0] and ScriptedWindow([good]).tab_body("s1") == (50.0, 10.0)
    later = account(9, 4, 4, 7, tabs=("s1", "s2"))
    assert ScriptedWindow([good, good, later]).tab("s2")["session"] == "s2", "a tab that is not drawn yet is waited for"
    with pytest.raises(TimeoutError, match=r"lists 4, a frame wanted for 4, drawn after 3, differing \[\]"):
        ScriptedWindow([owed]).settled(upto=0.0)
    with pytest.raises(TimeoutError, match=r"differing \['s1'\]"):
        ScriptedWindow([stale]).settled(upto=0.0)
    with pytest.raises(TimeoutError, match="no tab of s9"):
        ScriptedWindow([good]).tab("s9", upto=0.0)
    Host.last_active_at, Host.state_at = 2, 7       # a state that changed after the last activity: the window keeps the later of the two as the time of the row, and so does the comparison
    assert ScriptedWindow([stale, good]).settled() is good


def drawn_terminals(w: ProductWindow) -> list[str]:
    return [t["id"] for t in term(w)["tabs"] if t["rect"]]


def test_the_strip_shows_the_tabs_of_the_folder_on_the_left_and_a_box_says_what_waits_elsewhere():
    with usual_umask(), private_dir() as directory:
        made: dict = {}

        def before(w: ProductWindow) -> None:
            fake_engine(w)
            base = Path(w.directory).resolve()
            made["one"], made["two"] = repo_named(str(base), "one"), repo_named(str(base), "two")
            (made["one"] / "src").mkdir()
            conn = Conn(w.socket)
            made["a1"] = new_claude(conn, name="a1", cwd=str(made["one"]))
            made["a2"] = new_claude(conn, name="a2", cwd=str(made["one"] / "src"))          # a folder inside the project is the same project
            made["b1"] = new_claude(conn, name="b1", cwd=str(made["two"]))
            made["bot"] = new_claude(conn, name="bot")                             # a session of no folder
            far = conn.call(op="terminal.open", cwd=str(made["two"]), shell="/bin/sh", workspace=str(made["two"]))   # a terminal someone opened in the other project
            assert far["ok"] == 1, far
            made["far"] = far["tab"]
            assert conn.call(op="settings.set", last_cwd=str(made["one"]), last_view="start")["ok"] == 1              # the window was last in the first project

        with ProductWindow(**rig(Path(directory), host_args=program_args(directory), before_window=before)) as w:
            conn = Conn(w.socket, timeout=30)
            one, two = made["one"], made["two"]
            a1, a2, b1, bot = (made[k][0] for k in ("a1", "a2", "b1", "bot"))
            side(w, one)
            first = wait_for(lambda: (u := w.settled()) and u["tabs"]["folder"]["workspace"] == str(one) and u)
            assert order(first) == [a1, a2, bot], "the conversations of this project and the one of no folder; the one of the other project is no tab here"
            assert first["tabs"]["folder"]["elsewhere"] is None, "nothing waits elsewhere: no box"
            assert wait_for(lambda: term(w)["listed"]) and drawn_terminals(w) == [], "the terminal of the other project is no tab here"
            keep(w, "folder_tabs_1_first_project.png")

            # a terminal and a browser tab opened here belong here, also for the host
            w.click(*w.tab_body(a1))
            wait_for(lambda: w.tab(a1)["selected"])
            terminal_from_the_icon(w)
            mine = wait_for(lambda: next((t["id"] for t in term(w)["tabs"] if t["id"] != made["far"]), None))
            assert wait_for(lambda: drawn_terminals(w) == [mine] and drawn_terminals(w))
            assert {t["tab"]: t["workspace"] for t in conn.call(op="terminal.list")["terminals"]} == {made["far"]: str(two), mine: str(one)}
            page = open_tab(w, "https://pages.test/start")
            assert [e["id"] for e in browser(w)["strip"]] == [page]
            assert [(t["tab"], t["workspace"]) for t in conn.call(op="browser.list")["tabs"]] == [(page, str(one))]
            keep(w, "folder_tabs_2_terminal_and_page.png")
            # M29-P22: every tab of the strip begins with the picture of its kind (the program, the robot of a Bot session, a terminal, a browser) and no letter says it
            # the page is a tab for the window before the strip is drawn again: the frame that holds all five is waited for, and all five are read from it
            drawn = wait_for(lambda: (u := w.settled()["tabs"]) and [e["id"] for e in u["browser_items"]] == [page] and drawn_terminals(w) == [mine] and u)
            assert {t["session"]: (t["picture"], t["label"].split(" ")[0]) for t in drawn["items"]} == {a1: ("claude", "a1"), a2: ("claude", "a2"), bot: ("bot", "bot")}, drawn["items"]
            pictures = [(t["rect"], t["picture_rect"]) for t in drawn["items"]]
            pictures += [(e["rect"], e["picture_rect"]) for e in drawn["browser_items"] if (e["id"], e["picture"]) == (page, "browser")]
            pictures += [(t["rect"], t["picture_rect"]) for t in term(w)["tabs"] if (t["id"], t["picture"]) == (mine, "terminal")]
            assert len(pictures) == 5, (pictures, drawn["browser_items"], term(w)["tabs"])
            for box, at in pictures:
                left, top, right, bottom = (int(v) for v in at)
                assert box[0] <= left and right <= box[2] and right - left >= 8 and w.bright(left, top, right, bottom, 120) > 8, (box, at, "the picture is drawn at the front of its tab")

            # the left side goes to the other project: up one folder, then into it
            walk(w, "..", "two")
            side(w, two)
            second = wait_for(lambda: (u := w.settled()) and u["tabs"]["folder"]["workspace"] == str(two) and u)
            assert order(second) == [b1, bot], "the strip is of the other project now; the tab of no folder is in both"
            assert [e["id"] for e in browser(w)["strip"]] == [page] and browser(w)["shown"], "the page in front keeps its tab, whatever folder it is of"
            assert drawn_terminals(w) == [made["far"]], "the terminal of this project is here and the one of the first project is not"
            w.click(*w.tab_body(b1))
            wait_for(lambda: w.tab(b1)["selected"] and browser(w)["strip"] == [])
            assert drawn_terminals(w) == [made["far"]] and order(w.settled()) == [b1, bot]
            keep(w, "folder_tabs_3_second_project.png")

            # a conversation of the first project finishes an answer nobody has seen: one box says so, and a press goes to it and takes the left side to its folder
            assert conn.call(op="input", session=a2, generation=made["a2"][1], request_id="r-a2", text="hello")["ok"] == 1
            wait_for(lambda: (e := status_of(conn, a2)) and e.get("activity") == "idle" and e.get("finished_seq") is not None, timeout=30)
            box = wait_for(lambda: (f := w.settled()["tabs"]["folder"]["elsewhere"]) and f["rect"] and f)
            assert (box["count"], box["asks"], box["session"], box["label"]) == (1, False, a2, "\u2022 1"), box
            assert all(t["rect"][2] <= box["rect"][0] for t in w.settled()["tabs"]["items"]), "the box stands right of the tabs"
            keep(w, "folder_tabs_4_waits_elsewhere.png")
            w.click(*centre(box["rect"]))
            side(w, one / "src")
            back = wait_for(lambda: (u := w.settled()) and u["tabs"]["folder"]["workspace"] == str(one) and u)
            assert order(back) == [a1, a2, bot] and w.tab(a2)["selected"], "the conversation that waited is in front, among the tabs of its project"
            assert back["tabs"]["folder"]["elsewhere"] is None and [e["id"] for e in browser(w)["strip"]] == [page]
            assert drawn_terminals(w) == [mine], "the terminal and the page of the first project are tabs again"
            keep(w, "folder_tabs_5_back_in_the_first.png")
