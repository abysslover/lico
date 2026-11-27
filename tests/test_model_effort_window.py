"""M25-P14b in the real window: `/model` and `/effort` typed in the chat of a Claude, Codex or agy session open one window for the model and the effort (cards for the models, pictures of bars for the
efforts, the ring and the tick), a click or Enter switches it through `session.choose`, `/model sonnet` switches without a click, and the text is never sent to the agent. The programs are the doubles
of `src/host/adapters/*/simulator.py` (never the real ones); what a real turn does after a switch is the owner's gate G3. With `LICO_M25_SCREENS` set the test also saves the screens as pictures there,
for the owner's look."""

from __future__ import annotations

import os
import sys
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.gui_helpers import centre, menu_reveal
from tests.test_agy_session import folder_in, new_agy, simulator_args
from tests.test_claude_adapter import new_claude
from tests.test_codex_adapter import FIXTURE as CODEX_FIXTURE, SIM as CODEX_SIM, usual_umask, wait_for
from tests.test_new_session_screen import claude_args
from tests.test_session_choices import config_requests, control_requests
from tests.test_terminal_tab import open_by_menu, rig, run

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
    u = wait_for(lambda: (u := w.ui()) and any(t["session"] == sid for t in u["tabs"]["items"]) and u)
    t = next(t for t in u["tabs"]["items"] if t["session"] == sid)
    return (t["rect"][0] + t["close_rect"][0]) / 2, (t["rect"][1] + t["rect"][3]) / 2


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
            shown = pictured(w, 4)
            assert w.ui()["panel"]["title"] == "Model and effort: claude" and shown["group"] == "model"
            assert shown["ids"] == ["default", "fable", "opus", "sonnet"] and shown["model"] == "default"
            assert [m["current"] for m in shown["models"]] == [True, False, False, False] and shown["models"][0]["focused"]
            assert [e["name"] for e in shown["efforts"]] == ["low", "medium", "high", "xhigh"] and all(e["enabled"] for e in shown["efforts"])
            for rect in [m["rect"] for m in shown["models"]] + [e["rect"] for e in shown["efforts"]]:
                assert rect and rect[2] > rect[0] and rect[3] > rect[1], shown
            tiles = {round(e["rect"][2] - e["rect"][0]) for e in shown["efforts"]}
            assert len(tiles) == 1 and next(iter(tiles)) >= 40, "pictures of one size, as the wizard's"
            assert "/model" not in (w.ui()["panel"] or {}).get("input", ""), "the command is not left in the input line"
            shot(w, "model_claude_1_open.png")
            # a number the row does not have is no pick (the models are four): 9 changes nothing and asks nothing; 3 is the third card, Opus
            w.key("9")
            assert screen(w)["model"] == "default" and not control_requests(received), "nothing was asked"
            w.key("3")
            wait_for(lambda: screen(w)["model"] == "opus" and screen(w)["sentence"] == "Now on opus.")
            # a click on the card of Sonnet switches the model through the host and the program is told
            w.click(*centre(shown["models"][3]["rect"]))
            done = wait_for(lambda: (s := screen(w)) and s["model"] == "sonnet" and s["sentence"] == "Now on sonnet." and s)
            assert done["models"][3]["current"] and not done["loading"]
            assert conn.call(op="session.choices", session=sid)["model"] == "sonnet"
            assert [r["request"] for r in control_requests(received)] == [{"subtype": "set_model", "model": "opus"}, {"subtype": "set_model", "model": "sonnet"}]
            # a click on the picture of the effort High switches the effort
            w.click(*centre(done["efforts"][2]["rect"]))
            wait_for(lambda: screen(w)["effort"] == "high")
            assert control_requests(received)[-1]["request"] == {"subtype": "apply_flag_settings", "settings": {"effortLevel": "high"}}
            shot(w, "model_claude_2_switched.png")
            # the keys: the click left the ring on the picture of High (the efforts' row), so Left twice and Enter switch to Low; Tab goes to the models' row
            assert screen(w)["group"] == "effort" and screen(w)["efforts"][2]["focused"]
            w.key("Left", "Left")
            wait_for(lambda: screen(w)["efforts"][0]["focused"])
            w.key("Return")
            wait_for(lambda: screen(w)["effort"] == "low")
            w.key("Tab")
            wait_for(lambda: screen(w)["group"] == "model" and screen(w)["models"][3]["focused"])
            w.key("Up")  # four cards are two in a row: Up is a row up, Down a row down
            wait_for(lambda: screen(w)["models"][1]["focused"])
            w.key("Down")
            wait_for(lambda: screen(w)["models"][3]["focused"])
            # Esc closes the window
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            sent_texts = [m for m in received.read_text().splitlines() if "/model" in m]
            assert not sent_texts, f"the command was sent to the agent: {sent_texts}"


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
            wait_for(lambda: (s := screen(w)) and s["model"] == "opus" and s["sentence"] == "Now on opus.")
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            command(w, "/model gpt-9")
            wait_for(lambda: (s := screen(w)) and s["sentence"] == 'The program does not offer "gpt-9" as a model.' and s["model"] == "opus")
            command(w, "")  # Enter inside the window picks the card the keys are on: the model that runs
            wait_for(lambda: screen(w)["sentence"] == "Already on opus.")
            w.key("Escape")
            command(w, "/effort high")
            wait_for(lambda: (s := screen(w)) and s["effort"] == "high" and s["sentence"] == "Effort is now high.")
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
            shown = pictured(w, 4)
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
