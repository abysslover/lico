"""M25-P14b and M25-P14c in the real window: `/model` and `/effort` typed in the chat of a Claude, Codex or agy session open one window for the model and the effort (cards for the models, pictures of bars for the
efforts, the ring and the tick), a click or Enter switches it through `session.choose`, `/model sonnet` switches without a click, and the text is never sent to the agent. The programs are the doubles
of `src/host/adapters/*/simulator.py` (never the real ones); what a real turn does after a switch is the owner's gate G3. With `LICO_M25_SCREENS` set the test also saves the screens as pictures there,
for the owner's look. M25-P14c: a right click in the chat of such a session opens a menu of two lines, `Model: ...` and `Effort: ...`, and a click, Enter or Space on a line opens the same window on that row. M27-P04: a third line, `Rename`, opens the field window of F2."""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.gui_helpers import centre, menu_reveal
from tests.test_agy_session import folder_in, new_agy, simulator_args
from tests.adapter_helpers import new_claude
from tests.adapter_helpers import CODEX_FIXTURE, CODEX_SIM, usual_umask, wait_for
from tests.adapter_helpers import claude_args
from tests.test_session_choices import config_requests, control_requests
from tests.terminal_tab_helpers import open_by_menu, rig, run

SCREENS = Path(os.environ["LICO_M25_SCREENS"]) if os.environ.get("LICO_M25_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        w.png(SCREENS / name)


def codex_args(directory) -> tuple[list[str], Path]:
    received = Path(directory) / "codex_received.jsonl"
    return ["--codex", sys.executable, "--codex-arg", "-I", "--codex-arg", str(CODEX_SIM), "--codex-arg", "--received", "--codex-arg", str(received), "--codex-arg", "--fixture",
            "--codex-arg", str(CODEX_FIXTURE)], received


def screen(w: ProductWindow) -> dict:
    """The window of the model and the effort as the window says it."""
    return (w.ui()["panel"] or {}).get("choices") or {}


def row_centre(w: ProductWindow, sid: str) -> tuple[float, float]:
    return w.tab_body(sid)


def command(w: ProductWindow, text: str) -> None:
    """Types a command into the chat and presses Enter."""
    w.type_text(text)
    w.key("Return")


def pictured(w: ProductWindow, models: int) -> dict:
    return wait_for(lambda: (s := screen(w)) and s["pictured"] and not s["loading"] and len(s["ids"]) == models and s)


def test_a_claude_session_opens_the_window_with_slash_model_and_a_click_switches_and_nothing_is_sent_to_the_agent():
    with usual_umask(), private_dir() as directory:
        args, received = claude_args(directory)
        made = {}

        def sessions(w):
            made["id"], made["generation"] = new_claude(Conn(w.socket), mode="default")

        with ProductWindow(host_binary=LICO, host_args=args, before_window=sessions) as w:
            conn = Conn(w.socket)
            sid = made["id"]
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            w.click(*row_centre(w, sid))
            command(w, "/model")
            shown = pictured(w, 5)
            assert w.ui()["panel"]["title"] == "Model and effort: claude" and shown["group"] == "model"
            assert shown["ids"] == ["default", "opus", "fable", "sonnet", "haiku"] and shown["model"] == "default", "the program's own list, in its own order: the help text names three of these and not Haiku"
            assert [m["current"] for m in shown["models"]] == [True, False, False, False, False] and shown["models"][0]["focused"]
            assert [e["name"] for e in shown["efforts"]] == ["low", "medium", "high", "xhigh", "max", "Ultracode"] and all(e["enabled"] for e in shown["efforts"])
            for rect in [m["rect"] for m in shown["models"]] + [e["rect"] for e in shown["efforts"]]:
                assert rect and rect[2] > rect[0] and rect[3] > rect[1], shown
            tiles = {round(e["rect"][2] - e["rect"][0]) for e in shown["efforts"]}
            assert len(tiles) == 1 and next(iter(tiles)) >= 40, "pictures of one size, as the wizard's"
            assert "/model" not in (w.ui()["panel"] or {}).get("input", ""), "the command is not left in the input line"
            shot(w, "model_claude_1_open.png")
            # a number the row does not have is no pick (the models are five): 9 changes nothing and asks nothing; 2 is the second card, Opus
            w.key("9")
            assert screen(w)["model"] == "default" and not control_requests(received), "nothing was asked"
            w.key("2")
            wait_for(lambda: screen(w)["model"] == "opus" and screen(w)["sentence"] == "Now on Opus.")
            # a click on the card of Sonnet switches the model through the host and the program is told
            w.click(*centre(shown["models"][3]["rect"]))
            done = wait_for(lambda: (s := screen(w)) and s["model"] == "sonnet" and s["sentence"] == "Now on Sonnet." and s)
            assert done["models"][3]["current"] and not done["loading"]
            assert conn.call(op="session.choices", session=sid)["model"] == "sonnet"
            assert [r["request"] for r in control_requests(received)] == [{"subtype": "set_model", "model": "opus"}, {"subtype": "set_model", "model": "sonnet"}]
            # a click on the picture of the effort xhigh switches the effort (it runs on high, which the program said itself: M31-P07y)
            assert done["effort"] == "high" and done["efforts"][2]["current"], done
            w.click(*centre(done["efforts"][3]["rect"]))
            wait_for(lambda: screen(w)["effort"] == "xhigh")
            assert control_requests(received)[-1]["request"] == {"subtype": "apply_flag_settings", "settings": {"effortLevel": "xhigh"}}
            shot(w, "model_claude_2_switched.png")
            # the keys: the click left the ring on the picture of xhigh (the efforts' row), so Left three times and Enter switch to Low; Tab goes to the models' row
            assert screen(w)["group"] == "effort" and screen(w)["efforts"][3]["focused"]
            w.key("Left", "Left", "Left")
            wait_for(lambda: screen(w)["efforts"][0]["focused"])
            w.key("Return")
            wait_for(lambda: screen(w)["effort"] == "low")
            # the last picture is no level: a click turns Ultracode on, one more turns it off, and the level stays (M31-P07y)
            for on in (True, False):
                w.click(*centre(screen(w)["efforts"][5]["rect"]))
                wait_for(lambda: screen(w)["ultracode"] is on and screen(w)["sentence"] == f"Ultracode is now {'on' if on else 'off'}.")
                shot(w, f"ultracode_{on}.png")
            assert screen(w)["effort"] == "low"
            w.key("Tab")
            wait_for(lambda: screen(w)["group"] == "model" and screen(w)["models"][3]["focused"])
            w.key("Up")  # the cards are two in a row: Up is a row up, Down a row down
            wait_for(lambda: screen(w)["models"][1]["focused"])
            w.key("Down")
            wait_for(lambda: screen(w)["models"][3]["focused"])
            # Esc closes the window
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            # M31-P07y: `/` alone lists what the program takes, narrowed by what is typed; Enter writes the name and sends nothing
            w.type_text("/")
            listed = wait_for(lambda: (p := w.ui()["mention_popup"]) and p["shown"] and p["items"])
            names = [it["insert_token"] for it in listed]
            assert {"/compact", "/review", "/model"} <= set(names), names
            shot(w, "slash_list.png")
            w.type_text("rev")
            wait_for(lambda: [it["insert_token"] for it in w.ui()["mention_popup"]["items"]] == ["/review"])
            w.key("Return")
            wait_for(lambda: not w.ui()["mention_popup"]["shown"] and w.ui()["input"].startswith("/review"))
            assert "/review" not in received.read_text()
            sent_texts = [m for m in received.read_text().splitlines() if "/model" in m]
            assert not sent_texts, f"the command was sent to the agent: {sent_texts}"


def test_an_effort_picked_while_the_agent_works_is_marked_next_and_the_window_says_when_the_turn_has_ended_and_it_is_in_use():
    """M33-P05, the owner's words of 2026-12-26: it was refused while the agent worked. It waits for the end of the turn now, and the person is told so."""
    with usual_umask(), private_dir() as directory:
        args, received = claude_args(directory)
        made = {}

        def sessions(w):
            made["id"], made["generation"] = new_claude(Conn(w.socket), mode="default")

        with ProductWindow(host_binary=LICO, host_args=args, before_window=sessions) as w:
            conn, sid = Conn(w.socket), made["id"]
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            w.click(*row_centre(w, sid))
            conn.call(op="input", session=sid, generation=made["generation"], request_id="t1", text="stall")
            wait_for(lambda: conn.call(op="session.choices", session=sid)["busy"])
            command(w, "/effort")
            shown = pictured(w, 5)
            assert shown["sentence"] == "A turn is running: what you choose is used as soon as this turn ends." and all(e["enabled"] for e in shown["efforts"]), shown
            w.click(*centre(shown["efforts"][3]["rect"]))
            kept = wait_for(lambda: (s := screen(w)) and s["next"] == "effort xhigh" and not s["loading"] and s)
            assert kept["sentence"] == "Effort xhigh is used as soon as this turn ends." and kept["effort"] == "high" and kept["efforts"][3]["next"], kept
            shot(w, "effort_next.png")
            w.key("Escape")
            wait_for(lambda: "effort xhigh after this turn" in w.ui()["telemetry"]["status_text"])      # and with the window closed the strip says it
            shot(w, "effort_next_strip.png")
            command(w, "/effort")
            wait_for(lambda: (s := screen(w)) and s["sentence"] == "Chosen: effort xhigh. It is used as soon as this turn ends.")
            assert not control_requests(received), "nothing is asked of the program under its turn"
            Path(f"{received}.end").touch()
            done = wait_for(lambda: (s := screen(w)) and s["effort"] == "xhigh" and s["next"] == "" and s)
            assert done["sentence"] == "The turn has ended. In use now: effort xhigh.", done
            w.key("Escape")
            wait_for(lambda: (t := w.ui()["telemetry"]["status_text"]) and "after this turn" not in t)
            assert control_requests(received)[-1]["request"] == {"subtype": "apply_flag_settings", "settings": {"effortLevel": "xhigh"}}


def test_a_word_after_the_command_switches_without_a_click_and_a_word_the_program_does_not_offer_does_not():
    with usual_umask(), private_dir() as directory:
        args, received = claude_args(directory)
        made = {}

        def sessions(w):
            made["id"], _ = new_claude(Conn(w.socket), mode="default")

        with ProductWindow(host_binary=LICO, host_args=args, before_window=sessions) as w:
            sid = made["id"]
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            w.click(*row_centre(w, sid))
            command(w, "/model Opus")
            wait_for(lambda: (s := screen(w)) and s["model"] == "opus" and s["sentence"] == "Now on Opus.")
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            command(w, "/model gpt-9")
            wait_for(lambda: (s := screen(w)) and s["sentence"] == 'The program does not offer "gpt-9" as a model.' and s["model"] == "opus")
            command(w, "")  # Enter inside the window picks the card the keys are on: the model that runs
            wait_for(lambda: screen(w)["sentence"] == "Already on Opus.")
            w.key("Escape")
            command(w, "/effort max")
            wait_for(lambda: (s := screen(w)) and s["effort"] == "max" and s["sentence"] == "Effort is now max.")
            assert [r["request"]["subtype"] for r in control_requests(received)] == ["set_model", "apply_flag_settings"]


def test_the_session_menu_has_the_line_and_it_opens_the_same_window():
    with usual_umask(), private_dir() as directory:
        args, _ = claude_args(directory)
        made = {}

        def sessions(w):
            made["id"], _ = new_claude(Conn(w.socket), mode="default")

        with ProductWindow(host_binary=LICO, host_args=args, before_window=sessions) as w:
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            w.click(*row_centre(w, made["id"]))
            w.click(*centre(w.ui()["menu"]["titles"][1]["rect"]))
            line = menu_reveal(w, 1, lambda label: label == "Model and effort...")
            assert line["reason"] is None and line["key"] == "/model", line
            w.click(*centre(line["rect"]))
            shown = pictured(w, 5)
            assert w.ui()["panel"]["title"] == "Model and effort: claude"
            assert shown["group"] == "model" and shown["models"][0]["focused"], "the line of the menu starts on the models, as `/model` does"


def test_a_codex_session_shows_the_models_the_program_offers_and_a_pick_is_asked_of_the_host():
    with usual_umask(), private_dir() as directory:
        args, received = codex_args(directory)
        made = {}

        def sessions(w):
            conn = Conn(w.socket)
            created = conn.call(op="session.create", kind="codex")
            assert created["ok"] == 1, created
            made["id"] = created["session"]

        with ProductWindow(host_binary=LICO, host_args=args, before_window=sessions) as w:
            conn = Conn(w.socket)
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            w.click(*row_centre(w, made["id"]))
            wait_for(lambda: conn.call(op="session.choices", session=made["id"]).get("ready"))
            command(w, "/model")
            shown = wait_for(lambda: (s := screen(w)) and s["pictured"] and not s["loading"] and len(s["ids"]) >= 2 and s)
            assert w.ui()["panel"]["title"] == "Model and effort: codex" and shown["provider"] == "codex"
            other = next(m for m in shown["models"] if not m["current"])
            w.click(*centre(other["rect"]))
            wait_for(lambda: (s := screen(w)) and s["model"] == shown["ids"][other["index"]] and s["sentence"].startswith("Now on "))
            assert conn.call(op="session.choices", session=made["id"])["model"] == shown["ids"][other["index"]]
            shot(w, "model_codex.png")


def test_an_agy_session_shows_the_models_and_a_pick_is_a_set_config_option():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        received = root / "agy_received.txt"
        folder = folder_in(directory)
        made = {}

        def sessions(w):
            made["id"], _ = new_agy(Conn(w.socket), folder)

        with ProductWindow(host_binary=LICO, host_args=simulator_args(received), before_window=sessions) as w:
            conn = Conn(w.socket)
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            w.click(*row_centre(w, made["id"]))
            wait_for(lambda: conn.call(op="session.choices", session=made["id"]).get("ready"))
            command(w, "/model")
            shown = wait_for(lambda: (s := screen(w)) and s["pictured"] and not s["loading"] and len(s["ids"]) >= 2 and s)
            assert w.ui()["panel"]["title"] == "Model and effort: agy"
            other = next(m for m in shown["models"] if not m["current"])
            w.click(*centre(other["rect"]))
            wait_for(lambda: (s := screen(w)) and s["sentence"].startswith("Now on "))
            assert config_requests(received) and config_requests(received)[0]["configId"] == "model"
            shot(w, "model_agy.png")


def test_a_terminal_session_gets_the_text_as_it_is_and_the_window_does_not_open():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(**rig(Path(directory))) as w:
            open_by_menu(w)
            run(w, "/model", "not found")  # the shell got the text and answered it
            assert w.ui()["panel"] is None, "a terminal is a real program: nothing is caught"


def chat_point(w: ProductWindow) -> tuple[float, float]:
    """A point in the middle of the chat: right of the list, under the tabs, above the input box."""
    u = w.ui()
    return u["layout"]["list_w"] + 300.0, u["layout"]["chat_top"] + 150.0


def chatmenu(w: ProductWindow) -> dict:
    return w.ui()["chatmenu"]


def test_a_right_click_in_the_chat_opens_a_menu_of_three_lines_and_a_line_opens_the_window_on_its_row():
    with usual_umask(), private_dir() as directory:
        args, received = claude_args(directory)
        made = {}

        def sessions(w):
            made["id"], _ = new_claude(Conn(w.socket), mode="default")

        with ProductWindow(host_binary=LICO, host_args=args, before_window=sessions) as w:
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            w.click(*row_centre(w, made["id"]))
            assert chatmenu(w) == {"open": False}
            point = chat_point(w)
            w.click(*point, button=3)
            shown = wait_for(lambda: (m := chatmenu(w)) and m["open"] and m["rect"][2] > m["rect"][0] and m)
            assert [i["label"].split(":")[0] for i in shown["items"]] == ["Model", "Effort", "Rename", "Reset session..."] and shown["selected"] == 0  # M27-P04: Rename is the third line
            assert all(i["rect"] and i["rect"][2] > i["rect"][0] for i in shown["items"]), shown
            shot(w, "model_chat_menu.png")
            # the click on the line of the effort opens the window with the keys on the efforts' row, and the menu is gone
            w.click(*centre(shown["items"][1]["rect"]))
            wait_for(lambda: (s := screen(w)) and s["pictured"] and s["group"] == "effort" and s)
            assert chatmenu(w) == {"open": False} and w.ui()["panel"]["title"] == "Model and effort: claude"
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            # Escape closes the menu and opens nothing; Down and Enter take the second line; the first line is the models'
            w.click(*point, button=3)
            wait_for(lambda: chatmenu(w)["open"])
            w.key("Escape")
            wait_for(lambda: not chatmenu(w)["open"])
            assert w.ui()["panel"] is None
            w.click(*point, button=3)
            wait_for(lambda: chatmenu(w)["open"])
            w.key("Down")
            wait_for(lambda: chatmenu(w)["selected"] == 1)
            w.key("Up")
            wait_for(lambda: chatmenu(w)["selected"] == 0)
            # the pointer over a line selects it; any other key is the menu's while it is open (a letter is not typed into the input line)
            lines = chatmenu(w)["items"]
            w.move(*centre(lines[1]["rect"]))
            wait_for(lambda: chatmenu(w)["selected"] == 1)
            w.move(*centre(lines[0]["rect"]))
            wait_for(lambda: chatmenu(w)["selected"] == 0)
            w.key("x")
            assert chatmenu(w)["open"] and "x" not in w.ui()["input"], "the menu took the key"
            # Space on the second line (the efforts') opens the window on the efforts' row
            w.key("Down")
            wait_for(lambda: chatmenu(w)["selected"] == 1)
            w.key("space")
            wait_for(lambda: (s := screen(w)) and s["pictured"] and s["group"] == "effort" and s)
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            w.click(*point, button=3)
            wait_for(lambda: chatmenu(w)["open"])
            w.key("Return")
            wait_for(lambda: (s := screen(w)) and s["pictured"] and s["group"] == "model" and s)
            assert not control_requests(received), "opening the menu and the window asked the program nothing"
            # the second card is Opus: after the pick the lines of the menu say what runs now
            w.key("2")
            wait_for(lambda: screen(w)["model"] == "opus")
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            w.click(*point, button=3)
            again = wait_for(lambda: (m := chatmenu(w)) and m["open"] and m["items"][0]["label"] == "Model: opus" and m)
            assert again["items"][1]["label"].startswith("Effort"), again
            w.key("Escape")
            wait_for(lambda: not chatmenu(w)["open"])
            # a click elsewhere only closes the menu (the left click goes no further); another right click moves it
            w.click(*point, button=3)
            wait_for(lambda: chatmenu(w)["open"])
            w.click(point[0] + 200.0, point[1] + 100.0)
            wait_for(lambda: not chatmenu(w)["open"])
            assert w.ui()["panel"] is None
            # M27-P04: the third line, Rename, opens the field window of F2 with the present name (a click, or Down Down and Enter); the program is asked nothing
            w.click(*point, button=3)
            third = wait_for(lambda: (m := chatmenu(w)) and m["open"] and m["items"][2]["label"] == "Rename" and m)
            w.click(*centre(third["items"][2]["rect"]))
            wait_for(lambda: (p := w.ui()["panel"]) and p.get("text_entry") is True and "Rename" in p.get("title", "") and p)
            assert chatmenu(w) == {"open": False}, "the menu is gone"
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            w.click(*point, button=3)
            wait_for(lambda: chatmenu(w)["open"])
            w.key("Down")
            w.key("Down")
            wait_for(lambda: chatmenu(w)["selected"] == 2)
            w.key("Return")
            wait_for(lambda: (p := w.ui()["panel"]) and p.get("text_entry") is True and "Rename" in p.get("title", ""))
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            assert [r["request"] for r in control_requests(received)] == [{"subtype": "set_model", "model": "opus"}], "only the pick asked the program, the menu did not"


def test_a_terminal_gets_no_menu_from_a_right_click_in_its_view():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(**rig(Path(directory))) as w:
            open_by_menu(w)
            w.click(*chat_point(w), button=3)
            assert chatmenu(w) == {"open": False}, "a terminal is a real program: the right click is not caught"


def test_a_goal_that_the_usage_limit_stopped_says_so_under_the_conversation_and_a_click_sets_it_to_work_again():
    """M31-P13: nobody has to know the command; and while a terminal has the conversation, the line under `read only` says what brings the box back."""
    with usual_umask(), private_dir() as directory:
        args, received = codex_args(directory)
        thread, made = "019a0000-aaaa-7bbb-8ccc-0123456789ab", {}

        def sessions(w):
            made["id"] = Conn(w.socket).call(op="session.create", kind="codex", resume_id=thread)["session"]

        with ProductWindow(host_binary=LICO, host_args=args, before_window=sessions) as w:
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            w.click(*row_centre(w, made["id"]))
            command(w, "/goal a better picture")
            wait_for(lambda: w.ui()["goal"] == {"state": "active", "button": None} and w.ui()["turn_stop"]["runs"])
            shot(w, "goal_active.png")
            Path(f"{received}.goal_end").write_text("usageLimited", encoding="utf-8")
            button = wait_for(lambda: (g := w.ui()["goal"])["state"] == "usage" and g["button"])
            shot(w, "goal_stopped.png")
            w.click(*centre(button))
            wait_for(lambda: w.ui()["goal"] == {"state": "active", "button": None})
            command(w, "/goal pause")
            wait_for(lambda: w.ui()["goal"]["state"] == "paused")
            Path(f"{received}.goal_end").write_text("paused", encoding="utf-8")    # the turn that ran ends, and no other begins
            wait_for(lambda: w.ui()["goal"]["button"])
            kept = Path(directory) / "sessions" / f"rollout-2026-10-01T10-00-00-{thread}.jsonl"
            kept.parent.mkdir()
            kept.touch()
            with open(kept, "rb") as opened:
                holder = subprocess.Popen(["sleep", "120"], stdin=opened, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            try:
                wait_for(lambda: "읽기 전용 (sleep)" in w.ui()["header"], timeout=20)
                wait_for(lambda: w.ui()["goal"] == {"state": "", "button": None})
                shot(w, "goal_held.png")
            finally:
                holder.kill()
                holder.wait()
            wait_for(lambda: w.ui()["goal"]["button"], timeout=20)
