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
from tests.gui_helpers import centre, last_in
from tests.test_board_cli import repo_named
from tests.adapter_helpers import usual_umask, wait_for
from tests.domain_helpers import program_args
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


IN_THE_PROJECT = last_in(lambda w: repo_named(w.directory, "repo"))  # M29-P19: the window of a person who works in the project, so the tab of its session is in the strip


def a_project(w: ProductWindow) -> tuple[Path, str]:
    """A folder with a Claude session in it that asks two cards through its tool; the session's row is the open one in the window."""
    work = Path(w.directory) / "work" / "repo"
    conn = Conn(w.socket)
    made = conn.call(op="session.create", kind="claude", cwd=str(work))
    assert made["ok"] == 1, made
    sid = made["session"]
    wait_for(lambda: (state_dir(w) / "tools" / f"{sid}.mcp.json").exists())
    asked(state_dir(w), sid, title="Ship the build?", body="tests are green", options=OPTIONS, recommend="A. it is small", request_id="r1")
    asked(state_dir(w), sid, title="Rename the module?", body="", options=OPTIONS, recommend="B. nobody asked for it", request_id="r2")
    wait_for(lambda: len(w.ui()["rows"]) == 1)
    u = wait_for(lambda: (u := w.ui()) and u["tabs"]["items"] and u)
    t = u["tabs"]["items"][0]
    w.click(*w.tab_body(t["session"]))
    return work, sid


def open_dashboard(w: ProductWindow) -> dict:
    button = next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "dashboard")
    w.click(*centre(button["rect"]))
    return wait_for(lambda: (u := w.ui())["panel"] and u["panel"]["title"].startswith("Dashboard") and u["panel"]["dashboard"] and u["panel"])


def click_tab(w: ProductWindow, tab: str) -> None:
    """A click on the drawn box of a tab of the Dashboard. The boxes are those of the last frame and an answer that is told moves them, so the click waits for a frame that shows the tabs of the
    state, and is made again when they moved under it."""
    pressed = 0.0

    def there() -> bool:
        nonlocal pressed
        panel = w.ui()["panel"]
        tabs = {t["id"]: t for t in panel["dashboard"]["tabs"]}
        drawn_now = all((t["name"] in panel["body"][0]) == bool(t["rect"]) for t in tabs.values())
        if not tabs[tab]["active"] and drawn_now and time.monotonic() - pressed > 1:
            w.click(*centre(tabs[tab]["rect"]))
            pressed = time.monotonic()
        return tabs[tab]["active"]

    wait_for(there)


def titles(w: ProductWindow) -> list[str]:
    return [c["title"] for c in dashboard(w)["cards"]]


def card_of(w: ProductWindow, work: Path, number: int) -> dict:
    reply = Conn(w.socket).call(op="decision.get", dir=str(work), card=number)
    assert reply["ok"] == 1, reply
    return reply


def test_the_dashboard_lists_the_cards_of_the_folder_and_one_send_answers_a_card_and_a_change_keeps_the_revision():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=IN_THE_PROJECT) as w:
            work, sid = a_project(w)
            opened = open_dashboard(w)
            assert opened["title"] == f"Dashboard  {work.name}", opened["title"]
            shown = wait_for(lambda: (d := dashboard(w)) and d["open"] == 2 and d)
            assert (shown["waiting"], shown["answered"]) == (0, 0), shown
            assert w.ui()["panel"]["body"][0] == "[Unanswered 2]   Decided   Usage", w.ui()["panel"]["body"]
            assert not any("Esc" in line for line in w.ui()["panel"]["body"]), "a cross closes the screen, no words about a key"
            shot(w, "dashboard_1_cards.png")
            assert dashboard(w)["tab"] == "unanswered" and dashboard(w)["pictured"], dashboard(w)
            assert [(t["id"], t["count"], t["active"]) for t in dashboard(w)["tabs"]] == [("unanswered", 2, True), ("recorded", 0, False), ("decided", 0, False), ("all", 2, False)]
            first = next(c["card"] for c in shown["cards"] if c["title"] == "Ship the build?")
            click_line(w, "Ship the build?")
            wait_for(lambda: dashboard(w)["expanded"] == first)
            body = w.ui()["panel"]["body"]
            assert not any("Rename the module?" in line for line in body), "the card stands alone"
            assert any("Recommended" in line and "( ) A" in line for line in body), body
            shot(w, "dashboard_2_open_card.png")
            w.type_text("가라")                                                               # the keys of the cursor work in the note as in the box of a session (M33-P34)
            w.key("Left")
            w.type_text("나다")
            wait_for(lambda: w.ui()["panel"]["input"] == "가나다라")
            shot(w, "dashboard_2b_note_edited_in_the_middle.png")
            w.key("Home", "Delete", "Right", "Right", "Right", "BackSpace", "BackSpace", "BackSpace", *"son", "Left", "o")
            wait_for(lambda: w.ui()["panel"]["input"] == "soon")
            w.type_text(" and well done")                                                     # typed before the n: "soo" + this + "n"
            w.key("ctrl+Left", "ctrl+Left")                                                   # over whole words (the owner's words of 2026-12-28)
            w.type_text("very ")
            w.key("ctrl+Right")
            w.type_text("!")
            wait_for(lambda: w.ui()["panel"]["input"] == "soo and very well! donen")
            w.key("End", *["BackSpace"] * 24, *"soon")
            wait_for(lambda: w.ui()["panel"]["input"] == "soon")
            click_line(w, "( ) A")
            wait_for(lambda: dashboard(w)["chosen"] == "A")
            click_line(w, "[ Send ]")
            done = wait_for(lambda: (c := card_of(w, work, first)) and c["state"] == "answered" and c)
            assert (done["answer"]["option"], done["answer"]["note"]) == ("A", "soon"), done
            wait_for(lambda: dashboard(w)["answered"] == 1 and dashboard(w)["open"] == 1)
            shot(w, "dashboard_3_answered.png")
            assert any("Answered: A. Delivered to" in line for line in w.ui()["panel"]["body"]), "the list comes back after Send and says what happened"
            assert wait_for(lambda: titles(w) == ["Rename the module?"] and titles(w)), "the answered card left the Unanswered tab"
            click_tab(w, "all")
            wait_for(lambda: sorted(titles(w)) == ["Rename the module?", "Ship the build?"])
            line = next(line for line in w.ui()["panel"]["body"] if "Ship the build?" in line)
            assert next(o["text"] for o in json.loads(OPTIONS) if o["id"] == "A") in line, f"the list says what was answered: {line}"
            shot(w, "dashboard_3b_all.png")
            click_line(w, "Ship the build?")
            wait_for(lambda: dashboard(w)["expanded"] == first)
            assert any("(*) A" in line and "Your answer" in line for line in w.ui()["panel"]["body"]) and any(line.strip() == "soon" for line in w.ui()["panel"]["body"])
            shot(w, "dashboard_3c_answer.png")
            click_line(w, "[ Change answer ]")
            wait_for(lambda: dashboard(w)["changing"])
            click_line(w, "( ) B")
            wait_for(lambda: dashboard(w)["chosen"] == "B")
            shot(w, "dashboard_3d_changing.png")
            click_line(w, "[ Save change ]")
            changed = wait_for(lambda: (c := card_of(w, work, first)) and c["answer"]["option"] == "B" and c)
            assert changed["state"] == "answered" and changed["revision"] == 2, changed
            wait_for(lambda: any("Changed to B. The session is told in one line." in line for line in w.ui()["panel"]["body"]))
            click_line(w, "Ship the build?")
            wait_for(lambda: any("answer changed once" in line for line in w.ui()["panel"]["body"]))
            shot(w, "dashboard_4_changed.png")
            w.key("Escape")
            wait_for(lambda: dashboard(w)["expanded"] is None)
            w.click(*centre(wait_for(lambda: dashboard(w)["close"])))
            wait_for(lambda: w.ui()["panel"] is None)


def test_the_dashboard_of_a_folder_without_cards_says_so_and_a_global_view_offers_no_dashboard():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=IN_THE_PROJECT) as w:
            work = Path(w.directory) / "work" / "repo"
            made = Conn(w.socket).call(op="session.create", kind="claude", cwd=str(work))
            assert made["ok"] == 1, made
            u = wait_for(lambda: (u := w.ui()) and u["tabs"]["items"] and u)
            t = u["tabs"]["items"][0]
            w.click(*w.tab_body(t["session"]))
            opened = open_dashboard(w)
            assert any("No cards yet." in line for line in opened["body"]), opened["body"]
            shot(w, "dashboard_5_empty.png")
            assert json.dumps(dashboard(w)["cards"]) == "[]"


def test_the_tabs_are_boxes_inside_the_window_and_an_answer_made_elsewhere_reaches_the_open_screen_without_a_touch():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=IN_THE_PROJECT) as w:
            work, sid = a_project(w)
            open_dashboard(w)
            shown = wait_for(lambda: (d := dashboard(w)) and d["open"] == 2 and d["watching"] and d)
            u = w.ui()
            rects = [t["rect"] for t in shown["tabs"] if t["rect"]] + [shown["close"]]
            assert [t["id"] for t in shown["tabs"] if t["rect"]] == ["unanswered", "decided"] and all(rects), shown["tabs"]
            for left, right in zip(rects, rects[1:]):
                assert left[2] <= right[0], f"two tabs touch: {rects}"
            assert all(0 <= r[0] < r[2] <= u["layout"]["window_size"][0] and 0 <= r[1] < r[3] <= u["layout"]["window_size"][1] for r in rects), rects
            first = next(c["card"] for c in shown["cards"] if c["title"] == "Ship the build?")
            answered = Conn(w.socket).call(op="decision.answer", dir=str(work), card=first, option="A", via="terminal")
            assert answered["ok"] == 1, answered
            wait_for(lambda: (d := dashboard(w)) and d["open"] == 1 and d["answered"] == 1 and titles(w) == ["Rename the module?"])
            shot(w, "dashboard_6_changed_elsewhere.png")
            click_tab(w, "all")
            wait_for(lambda: sorted(titles(w)) == ["Rename the module?", "Ship the build?"])
            states = {t["id"]: t["count"] for t in dashboard(w)["tabs"]}
            assert states["unanswered"] == 1 and states["recorded"] + states["decided"] == 1 and states["all"] == 2, states
            click_tab(w, "unanswered")
            wait_for(lambda: titles(w) == ["Rename the module?"])


def test_a_long_card_is_read_to_its_end_with_the_wheel_the_page_keys_and_the_bar_while_send_stays_in_sight():
    """M33-P36 (the owner's words of 2026-12-28): what is in a long decision is read with a scrollbar, over the conversation and in the Dashboard, and no text of an option is cut."""
    background = "\n".join(f"Point {n}: what was measured, and why it matters for the choice." for n in range(1, 41))
    long = "a sentence that goes on for a while and says one thing after another " * 3
    options = json.dumps([{"id": i, "text": f"{i} is chosen", "pro": f"{long}PRO-END-{i}", "con": f"{long}CON-END-{i}"} for i in "ABC"])

    def read_through(w: ProductWindow, what: str) -> None:
        """From the first line to the last with the wheel; every word came by, and Send never left."""
        seen, below = "", 1
        rect = wait_for(lambda: dashboard(w)["scroll"]["track"])
        middle = (rect[0] / 2 + w.ui()["layout"]["list_w"] / 2, (rect[1] + rect[3]) / 2)
        shot(w, f"{what}_1_top.png")
        for _ in range(60):
            body = w.ui()["panel"]["body"]
            seen += "\n".join(body)
            assert any("[ Send ]" in line for line in body), body
            below = dashboard(w)["scroll"]["below"]
            if not below:
                break
            w.click(*middle, button=5)
        shot(w, f"{what}_2_end.png")
        missing = [word for word in [f"Point {n}:" for n in range(1, 41)] + [f"{side}-END-{i}" for side in ("PRO", "CON") for i in "ABC"] if word not in seen]
        assert not below and not missing, (below, missing)
        w.click((rect[0] + rect[2]) / 2, rect[1] + 2)                                          # a press at the top of the bar
        wait_for(lambda: dashboard(w)["scroll"]["above"] == 0)
        w.key("Next")
        wait_for(lambda: dashboard(w)["scroll"]["above"] > 0)

    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=IN_THE_PROJECT) as w:
            made = Conn(w.socket).call(op="session.create", kind="claude", cwd=str(Path(w.directory) / "work" / "repo"))
            sid = made["session"]
            wait_for(lambda: (state_dir(w) / "tools" / f"{sid}.mcp.json").exists())
            w.click(*w.tab_body(sid))
            wait_for(lambda: w.ui()["selected"] == sid)
            Conn(w.socket).call(op="input", session=sid, generation=made["generation"], request_id="t1", text="hello")
            wait_for(lambda: w.ui()["shown_lines"])
            asked(state_dir(w), sid, title="A long one", body=background, options=options, recommend="A. it is small", request_id="long")
            wait_for(lambda: (p := w.ui()["panel"]) and p["dashboard"] and p["dashboard"]["solo"])
            read_through(w, "long_card_over_chat")
            press(w, "[ Later ]")
            wait_for(lambda: w.ui()["panel"] is None)
            open_dashboard(w)
            wait_for(lambda: "A long one" in titles(w))
            click_line(w, "A long one")
            wait_for(lambda: dashboard(w)["expanded"])
            read_through(w, "long_card_dashboard")


def press(w: ProductWindow, text: str) -> None:
    """A click on the line of the question over the conversation that holds `text`."""
    index = next(i for i, line in enumerate(w.ui()["panel"]["body"]) if text in line)
    w.click(*centre(next(p["rect"] for p in w.ui()["panel"]["over_chat"] if p["line"] == index)))


def test_a_question_of_an_agent_comes_up_by_itself_when_nothing_is_typed_and_is_answered_there_and_later_puts_it_off():
    """M31-P07m: the window that asks, with the background, the options with what speaks for and against each, and a recommendation (the owner's words of 2026-12-25)."""
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=IN_THE_PROJECT) as w:
            work = Path(w.directory) / "work" / "repo"
            made = Conn(w.socket).call(op="session.create", kind="claude", cwd=str(work))
            sid = made["session"]
            wait_for(lambda: (state_dir(w) / "tools" / f"{sid}.mcp.json").exists())
            w.click(*w.tab_body(sid))
            wait_for(lambda: w.ui()["selected"] == sid)
            Conn(w.socket).call(op="input", session=sid, generation=made["generation"], request_id="t1", text="hello")
            wait_for(lambda: w.ui()["shown_lines"])
            icon = lambda: next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "dashboard")
            badge = lambda: w.ui()["toolbar"]["questions"]
            w.key(*"draft")
            background = "The engine runs on two kinds of phones.\nBoth were measured last week."
            asked(state_dir(w), sid, title="Which engine first?", body=background, options=OPTIONS, recommend="A. it is small", request_id="q1")
            asked(state_dir(w), sid, title="Which phone?", body="", options=OPTIONS, recommend="B. it is cheaper", request_id="q2")
            wait_for(lambda: "2 questions wait for you" in json.dumps(icon()))
            other = Conn(w.socket).call(op="session.create", kind="claude", cwd=str(work.parent), name="elsewhere")
            Conn(w.socket).call(op="input", session=other["session"], generation=other["generation"], request_id="t2", text="another work")
            other = other["session"]
            wait_for(lambda: any(r["session"] == other for r in w.ui()["rows"]))
            pill, at = wait_for(lambda: (b := badge()) and b["number"] == "2" and b)["rect"], icon()["rect"]
            assert at[0] < pill[0] < pill[2] <= at[2] + 4 and pill[1] < at[1] < pill[3] < at[3], "the number is on the upper right corner of the icon"
            assert w.ui()["panel"] is None, "a screen never comes up over words that are being typed"
            w.proc.stdin.write(f"show {other}\n")
            w.proc.stdin.flush()
            wait_for(lambda: w.ui()["selected"] == other)
            first = wait_for(lambda: (p := w.ui()["panel"]) and p["dashboard"] and p["dashboard"]["solo"] and p)
            text = "\n".join(first["body"])
            assert first["title"].startswith("Question for you") and all(word in text for word in ("Which engine first?", *background.split("\n"), "Recommended", "+ fast", "\u2212 slow", "[ Later ]")), text
            assert wait_for(lambda: "another work" in json.dumps(w.ui()["shown_lines"])), "the conversation stays in sight behind the question"
            shot(w, "question_1.png")
            press(w, "\u2212 slow")
            wait_for(lambda: dashboard(w)["chosen"] == "B")                                    # any line of an option chooses it, not only the dot
            shot(w, "question_3_chosen.png")
            press(w, "+ fast")
            wait_for(lambda: dashboard(w)["chosen"] == "A")
            press(w, "[ Send ]")
            wait_for(lambda: card_of(w, work, 1)["state"] == "answered")
            wait_for(lambda: (p := w.ui()["panel"]) and "Which phone?" in "\n".join(p["body"])), "the next question follows"
            assert w.ui()["selected"] == sid, "over the conversation that asked, which the window went to"
            wait_for(lambda: "the person chose A" in json.dumps(w.ui()["shown_lines"])), "where the answer is seen to arrive"
            press(w, "[ Later ]")
            wait_for(lambda: w.ui()["panel"] is None and "1 question waits for you" in json.dumps(icon()) and badge()["number"] == "1")
            shot(w, "question_2_later.png")
            time.sleep(2.5)                                                                    # two more lists of the host have come: what was put off stays off
            assert w.ui()["panel"] is None
            assert card_of(w, work, 2)["state"] == "open"
            assert Conn(w.socket).call(op="decision.answer", dir=str(work), card=2, option="A", via="terminal")["ok"] == 1
            wait_for(lambda: badge() is None and "wait" not in icon()["label"])
