"""M25-P37b in the real window: every tab of a session of the Bots place carries a slide switch, right of the title and before the close cross; a click on it pins the session in the folder the left
side shows (the program comes back there with the same conversation and is told it is a Bot), the tab becomes the first of the tabs, and a click on the switch of a pinned Bot lets it go and puts it back
in the Bots place. A refusal of the host is one line after the session's header. The program is the double of `src/host/adapters/claude/simulator.py` (never the real one); what a real Claude does with the move is the
owner's gate G3. With `LICO_M25_SCREENS` set the test also saves the screens as pictures there, for the owner's look."""

from __future__ import annotations

import os
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.adapter_helpers import usual_umask, wait_for
from tests.domain_helpers import program_args
from tests.gui_helpers import last_in, walk
from tests.test_pin_session import note_of, settled, start_after, starts

SCREENS = Path(os.environ["LICO_M25_SCREENS"]) if os.environ.get("LICO_M25_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        time.sleep(0.6)  # the picture is of the screen, which repaints a moment after the model changes
        w.png(SCREENS / name)


def centre(rect: list[float]) -> tuple[float, float]:
    return (rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0


def sessions_of(folders: dict[str, Path | None], made: dict):
    """The sessions that are there before the window opens: one per name, in its folder (none: the Bots place), each with one turn said and done."""
    def before(w):
        conn = Conn(w.socket)
        for name, folder in folders.items():
            extra = {"cwd": str(folder)} if folder else {}
            reply = conn.call(op="session.create", kind="claude", name=name, **extra)
            assert reply["ok"] == 1, reply
            made[name] = reply["session"]
            said = conn.call(op="input", session=reply["session"], generation=reply["generation"], request_id=f"r-{name}", text=f"hello {name}")
            assert said["ok"] == 1, said
        for sid in made.values():
            wait_for(lambda: (e := entry(conn, sid)) and e.get("activity") == "idle" and e.get("finished_seq") is not None, timeout=30)
    return before


def entry(conn, sid):
    return next(s for s in conn.call(op="status")["sessions"] if s["session"] == sid)


def ready(w: ProductWindow, count: int) -> dict:
    w.proc.stdin.write("load\n")
    w.proc.stdin.flush()
    return wait_for(lambda: (u := w.ui()) and u["sidebar"]["shown"] and len(u["tabs"]["items"]) == count and all(t["rect"] for t in u["tabs"]["items"]) and u)


def tab(w: ProductWindow, sid: str) -> dict:
    return w.tab(sid)       # as the settled window drew it: a pin and an unpin move the tabs when the window learns of them


def order(w: ProductWindow) -> list[str]:
    return [t["session"] for t in w.ui()["tabs"]["items"]]


def open_tab(w: ProductWindow, sid: str) -> None:
    """A click on the title of the tab (its left end: the switch and the cross are at the right)."""
    t = tab(w, sid)
    w.click(t["rect"][0] + 12, (t["rect"][1] + t["rect"][3]) / 2)
    wait_for(lambda: tab(w, sid)["selected"])


def slide(w: ProductWindow, sid: str) -> None:
    w.click(*centre(tab(w, sid)["switch_rect"]))


def test_the_switch_is_seen_on_each_tab_of_the_bots_place_between_the_title_and_the_cross_and_on_no_other():
    with usual_umask(), private_dir() as directory:
        api = Path(directory) / "api"
        api.mkdir()
        made: dict = {}
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=sessions_of({"api": api, "alpha": None, "beta": None}, made)) as w:
            ready(w, 3)
            for name in ("alpha", "beta"):
                t = tab(w, made[name])
                s = t["switch_rect"]
                assert s is not None and t["pinned"] is False, (name, t)
                assert t["rect"][0] < s[0] and s[2] <= t["close_rect"][0] and t["close_rect"][2] <= t["rect"][2] + 1, f"{name}: the switch is right of the title and before the cross, inside the tab: {t}"
                assert s[1] <= t["rect"][1] + 1 and s[3] >= t["rect"][3] - 2, "the box of a click is the whole height of the tab"
                assert s[2] - s[0] >= 24, "a bar that is seen, not a dot"
            assert tab(w, made["api"])["switch_rect"] is None and tab(w, made["api"])["pinned"] is False, "a session in a folder that is no Bot's has none"
            assert tab(w, made["alpha"])["switch_rect"][0] > tab(w, made["alpha"])["rect"][0] + 40, "the title has its room to the left of it"
            shot(w, "switch_1_off.png")


def test_a_slide_pins_the_session_in_the_folder_on_the_left_first_in_the_row_and_a_second_slide_lets_it_go_and_a_refusal_is_one_line():
    with usual_umask(), private_dir() as directory:
        a, b = Path(directory) / "api", Path(directory) / "web"
        a.mkdir()
        b.mkdir()
        made: dict = {}
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=last_in(a, sessions_of({"api": a, "web": b, "alpha": None, "beta": None}, made))) as w:
            ready(w, 3)  # M29-P19: the tabs of the folder on the left (`api`) and the two of no folder; the tab of `web` is drawn when the left side goes there
            conn = Conn(w.socket)
            open_tab(w, made["api"])
            wait_for(lambda: w.ui()["sidebar"]["cwd"] == str(a.resolve()))  # the left side shows the folder of the session in front
            count = settled(directory)
            slide(w, made["alpha"])
            seen = wait_for(lambda: (e := entry(conn, made["alpha"])) and e.get("bot") and e, timeout=30)
            assert seen["cwd"] == str(a.resolve()), "pinned in the folder the left side shows, not in the folder of the session in front by chance"
            moved = start_after(directory, count)
            assert (moved["cwd"], "--resume" in moved["argv"], "pinned Bot" in note_of(moved)) == (str(a.resolve()), True, True), moved
            wait_for(lambda: order(w)[0] == made["alpha"] and tab(w, made["alpha"])["pinned"] is True, timeout=30)
            assert [t["pinned"] for t in w.ui()["tabs"]["items"]] == [True, False, False], "only the Bot is on, and it is the first tab"
            assert next(r for r in w.ui()["rows"] if r["session"] == made["alpha"])["bot"] == seen["bot"]
            shot(w, "switch_2_pinned.png")
            # the folder of the Bot is the address of its tab
            open_tab(w, made["alpha"])
            wait_for(lambda: w.ui()["path_bar"]["text"] == "lico://bots/" + str(a.resolve()).lstrip("/"))  # M27-P04: a Bot of a folder says lico://bots/<its folder>
            # a second Bot in the same folder is refused, in one line, and nothing moves
            count = settled(directory)
            slide(w, made["beta"])
            line = wait_for(lambda: (h := w.ui()["header"]) and "Pin: this folder has a Bot already" in h and h)
            assert "\n" not in line and tab(w, made["beta"])["pinned"] is False and order(w)[0] == made["alpha"]
            assert len(starts(directory)) == count, "no program was stopped for a refusal"
            # a Bot in another folder: the newest pin is the first tab
            walk(w, "..", "web")  # the person goes to the other folder on the left: its tab is drawn now, and the Bot in front keeps its own
            wait_for(lambda: w.ui()["sidebar"]["cwd"] == str(b.resolve()) and order(w) == [made["alpha"], made["web"], made["beta"]])
            slide(w, made["beta"])
            wait_for(lambda: order(w)[:2] == [made["beta"], made["alpha"]], timeout=30)
            assert entry(conn, made["beta"])["cwd"] == str(b.resolve()), "pinned in the folder the left side went to"
            assert [t["pinned"] for t in w.ui()["tabs"]["items"]][:2] == [True, True]
            shot(w, "switch_3_two_pinned.png")
            # letting go: the session goes back to the Bots place and is no longer among the first tabs
            slide(w, made["alpha"])
            wait_for(lambda: (e := entry(conn, made["alpha"])) and not e.get("bot") and e.get("cwd") in (None, "") and e, timeout=30)
            wait_for(lambda: tab(w, made["alpha"])["pinned"] is False and order(w)[0] == made["beta"] and made["alpha"] not in order(w)[:1], timeout=30)
            assert tab(w, made["alpha"])["switch_rect"] is not None, "back in the Bots place it has its switch, off"
            wait_for(lambda: tab(w, made["alpha"])["selected"] and w.ui()["path_bar"]["text"] == "lico://bots")  # M29-P19: it was in front all along, and its address follows it without a second press
            shot(w, "switch_4_let_go.png")
            # the light theme is the same switch in the other colours (the screens are looked at by the owner)
            wait_for(lambda: any(b["id"] == "theme" and b["rect"] for b in w.ui()["toolbar"]["buttons"]))
            was = [t["switch_rect"] for t in w.ui()["tabs"]["items"]]
            w.click(*centre(next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "theme")["rect"]))
            wait_for(lambda: w.ui()["theme"]["choice"] == "light")
            assert [t["switch_rect"] for t in w.ui()["tabs"]["items"]] == was, "the theme changes the colours, not the places"
            shot(w, "switch_6_light.png")


def test_a_codex_session_slides_into_the_folder_like_a_claude_one_and_a_turn_that_runs_is_refused_in_a_line_and_nothing_is_stopped():
    with usual_umask(), private_dir() as directory:
        made: dict = {}

        def before(w):
            conn = Conn(w.socket)
            for name, kind in (("gamma", "codex"), ("delta", "claude")):
                reply = conn.call(op="session.create", kind=kind, name=name)
                assert reply["ok"] == 1, reply
                made[name] = reply["session"]
                assert conn.call(op="input", session=reply["session"], generation=reply["generation"], request_id=f"r-{name}", text=f"hello {name}")["ok"] == 1
            for sid in made.values():
                wait_for(lambda: (e := entry(conn, sid)) and e.get("activity") == "idle" and e.get("finished_seq") is not None, timeout=30)
            running = conn.call(op="input", session=made["delta"], generation=entry(conn, made["delta"])["generation"], request_id="r-slow", text="slow:25")
            assert running["ok"] == 1, running
            wait_for(lambda: entry(conn, made["delta"]).get("activity") == "working", timeout=20)

        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=before) as w:
            ready(w, 2)
            conn = Conn(w.socket)
            count = len(starts(directory))
            slide(w, made["delta"])
            line = wait_for(lambda: (h := w.ui()["header"]) and "Pin: wait until the answer is done" in h and h, timeout=30)
            assert "\n" not in line and tab(w, made["delta"])["pinned"] is False and not entry(conn, made["delta"]).get("bot"), "a turn that runs is refused and nothing is recorded"
            assert not conn.call(op="bot.list")["bots"] and len(starts(directory)) == count, "nothing was stopped"
            slide(w, made["gamma"])
            seen = wait_for(lambda: (e := entry(conn, made["gamma"])) and e.get("bot") and e, timeout=30)
            assert seen["cwd"] == w.ui()["sidebar"]["cwd"], "pinned in the folder the left side shows, as a session of Claude is"
            wait_for(lambda: order(w)[0] == made["gamma"] and tab(w, made["gamma"])["pinned"] is True, timeout=30)
            wait_for(lambda: (e := entry(conn, made["gamma"])) and e["state"] == "running" and e.get("activity") == "idle", timeout=30)
            shot(w, "switch_5_codex_pinned.png")
