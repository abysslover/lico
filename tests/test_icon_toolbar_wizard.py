"""M22-P04b: the account icon and the new-session wizard in the real window. The toolbar starts with the account icon (lit while the host says there is no account); the plus and the house are
never greyed, because Local LLM needs no account. The plus opens four icons (Claude, Codex, Local LLM and Terminal, drawn by the window, the ones with no account grey) and nothing else; each icon goes on to
a step of its own (the account and the folder, or the server; then the options and the start), Esc goes a step back, and the session that starts is the one the one-page form starts for the same
answers (still at File > New session options...). A private Xvfb, synthetic homes, mocked providers, a fake server on a loopback port listed by a process table the test wrote."""

from __future__ import annotations

import subprocess
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.gui_helpers import centre, menu_click
from tests.llm_fixtures import FakeServer, openai_models, write_proc
from tests.test_codex_adapter import usual_umask, wait_for
from tests.test_new_session_screen import claude_args


def step_title(panel):
    """The wizard's step as the state says it (the title of the panel is only the name of what is made)."""
    return (((panel or {}).get("form") or {}).get("wizard") or {}).get("title", "")


def _shift_click(w: ProductWindow, x: float, y: float) -> None:
    """A click with Shift held: M24-P02 made a plain click on a picture start the session at once, and Shift is the way into the second and third step (the options)."""
    wid = w.window_id()
    since = w.frames()
    subprocess.run(["xdotool", "mousemove", "--window", wid, str(int(x)), str(int(y)), "keydown", "shift", "click", "1", "keyup", "shift"], env=w.env, check=True)
    w.settle(since, 0.20)


def _rig(root: Path, accounts: list[tuple[str, str]], extra: tuple[str, ...] = ()):
    """What a window needs: the host's arguments, the ids of the accounts made before the window starts (by label), the file the mocked Claude records into."""
    c_args, received = claude_args(root)
    made: dict[str, str] = {}

    def setup(w: ProductWindow) -> None:
        for label, provider in accounts:
            made[label] = account(Conn(w.socket), label, provider)

    return dict(host_binary=LICO, host_args=[*c_args, *extra, "--log-dir", str(root / "logs")], env_extra={"LANG": "C.UTF-8"}, before_window=setup), made, received


def _ready(w: ProductWindow) -> dict:
    w.proc.stdin.write("load\n")
    w.proc.stdin.flush()
    return wait_for(lambda: (x := w.ui()) and x["toolbar"]["shown"] and x["sidebar"]["shown"] and x["toolbar"]["buttons"][0]["rect"] and x)


def _button(w: ProductWindow, which: str) -> dict:
    return next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == which)


def _panel(w: ProductWindow, until=lambda p: True) -> dict:
    return wait_for(lambda: (x := w.ui()) and x["panel"] and until(x["panel"]) and x["panel"])


def _step(w: ProductWindow, page: int) -> dict:
    """The panel once the wizard is on step `page` (0, 1 or 2) and, on the first step, the four icons have been drawn."""
    return _panel(w, lambda p: p["form"] and p["form"]["wizard"] and p["form"]["wizard"]["page"] == page and (page > 0 or all(t["rect"] for t in p["form"]["tiles"])))


def _boxes(w: ProductWindow, page: int) -> dict:
    """The panel once step `page` has painted its chips and cards (every box has its rectangle), and the boxes by their row's word (a card with no word of its own by its first text)."""
    panel = _panel(w, lambda p: p["form"] and p["form"]["wizard"] and p["form"]["wizard"]["page"] == page and p["form"]["cards"] and all(i["rect"] for c in p["form"]["cards"] for i in c["items"]))
    return {(c["label"] or c["items"][0]["text"]): c for c in panel["form"]["cards"]} | {"panel": panel}


def _gray(w: ProductWindow, rect: list[float], inset: int = 4) -> int:
    """The grey level of the fill of a box, read inside its edge (the ring of the focus is outside it)."""
    data, width, _ = w.gray()
    return data[int(rect[1] + inset) * width + int(rect[0] + inset)]


def _ink(w: ProductWindow, rect: list[float], threshold: int) -> int:
    return w.bright(int(rect[0]), int(rect[1]), int(rect[2]), int(rect[3]), threshold)


def test_the_account_icon_leads_the_toolbar_it_is_lit_while_there_is_no_account_and_the_plus_and_the_house_are_never_greyed():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        kwargs, _made, _received = _rig(root, [])
        with ProductWindow(**kwargs) as w:
            _ready(w)
            buttons = wait_for(lambda: (b := w.ui()["toolbar"]["buttons"]) and b[0]["active"] and b)  # the host has answered: there is no account
            assert [b["id"] for b in buttons] == ["accounts", "new_bot", "new_session", "words", "new_browser", "dashboard", "theme"], [b["id"] for b in buttons]  # M27-P04: the owner's order, the theme last
            assert [b["icon"] for b in buttons] == ["account", "bot", "plus", "search", "browser", "dashboard", "moon"]
            assert buttons[0]["label"].startswith("Accounts: none yet") and [b["active"] for b in buttons] == [True, False, False, False, False, False, False]
            # the Dashboard is the one that may be greyed (it needs a folder: M27-P04); the plus and the robot never are: Local LLM needs no account, and the robot makes a global Bot with no folder
            has_folder = bool(w.ui()["sidebar"]["cwd"]) and not w.ui()["sidebar"]["global_scope"]
            assert all(b["enabled"] and b["reason"] is None for b in buttons if b["id"] != "dashboard") and all(b["rect"] for b in buttons), "the plus and the robot are not greyed: Local LLM needs no account"
            assert next(b for b in buttons if b["id"] == "dashboard")["enabled"] is has_folder
            assert all(a["rect"][2] <= b["rect"][0] for a, b in zip(buttons, buttons[1:])), "left to right, the account first"
            # drawn: the lit icon's box is not the colour of the one beside it
            assert _gray(w, buttons[0]["rect"], 2) > _gray(w, buttons[1]["rect"], 2), "the account icon is lit"

            # the icon opens the Accounts screen
            w.click(*centre(buttons[0]["rect"]))
            _panel(w, lambda p: p["title"] == "Accounts")
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)

            # an account was made: the icon is not lit any more and says Accounts
            account(Conn(w.socket), "ClaudeWork", "claude")
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            after = wait_for(lambda: (b := w.ui()["toolbar"]["buttons"]) and b[0]["active"] is False and b)
            assert after[0]["label"] == "Accounts" and all(b["enabled"] for b in after), after


def test_the_plus_shows_three_icons_one_is_grey_without_an_account_and_each_step_asks_one_thing_until_the_session_starts():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        project = root.resolve() / "project"
        project.mkdir()
        kwargs, made, _received = _rig(root, [("Work", "claude")])
        with ProductWindow(**kwargs) as w:
            conn = Conn(w.socket)
            _ready(w)
            w.click(*centre(_button(w, "new_session")["rect"]))

            # step one: five icons and nothing else; Codex has no account here and agy is not on the window's PATH, so they are grey, and Local LLM and Terminal never are
            first = _step(w, 0)
            form = first["form"]
            assert step_title(first) == "New session - step 1 of 3 - Choose" and first["text_entry"] is False
            assert [t["provider"] for t in form["tiles"]] == ["claude", "agy", "codex", "local", "terminal"] and [t["enabled"] for t in form["tiles"]] == [True, False, False, True, True]
            assert [t["icon"] for t in form["tiles"]] == ["claude", "agy", "codex", "local", "terminal"] and [t["word"] for t in form["tiles"]] == ["Claude", "agy", "Codex", "Local LLM", "Terminal"]
            said = "\n".join(first["body"])
            assert not any(word in said for word in ("Provider", "Account", "Folder", "Name", "Model", "Effort", "Start session")), first["body"]
            assert "Codex needs an account first" in said and "agy is not installed on this machine" in said and "agy needs an account" not in said, first["body"]
            rects = [t["rect"] for t in form["tiles"]]
            assert len({(round(r[2] - r[0]), round(r[3] - r[1])) for r in rects}) == 1 and rects[0][2] - rects[0][0] >= 40 and all(a[2] < b[0] for a, b in zip(rects, rects[1:])), rects
            claude, agy, codex, local, _terminal = rects
            assert _ink(w, claude, 180) > 150 and _ink(w, local, 180) > 150, "the icons are drawn"
            assert _ink(w, codex, 180) == 0 and _ink(w, codex, 90) > 100 and _ink(w, agy, 180) == 0 and _ink(w, agy, 90) > 100, "the icons with no account and with no agy are drawn dim"
            assert form["tiles"][0]["focus"] is True and _gray(w, claude) > _gray(w, local) > _gray(w, codex), "the focus is lit, an icon that can be chosen is not, a grey one is darker still"

            # the pointer lights an icon, and the word under the icons is the one the pointer is on
            w.move(*centre(local))
            hovered = _step(w, 0)["form"]["tiles"]
            assert [t["hover"] for t in hovered] == [False, False, False, True, False] and _gray(w, local) == _gray(w, claude), hovered
            assert "Local LLM" in _step(w, 0)["body"], "the word of the icon the pointer is on"

            # a click on a grey icon takes nothing: it says why
            w.click(*centre(codex))
            grey = _step(w, 0)
            assert grey["form"]["focus"] == "Pick(2)" and any("Codex needs an account" in line for line in grey["body"]) and grey["form"]["wizard"]["page"] == 0
            w.click(*centre(agy))
            grey = _step(w, 0)
            assert grey["form"]["focus"] == "Pick(1)" and any("agy is not installed on this machine" in line for line in grey["body"]) and grey["form"]["wizard"]["page"] == 0 and w.ui()["terminal"]["tabs"] == [], "agy is not on the PATH: the click opens nothing and says why"

            # Esc on the first step closes the screen; the keys do what they say on the icons: Right and Left move, Enter chooses
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            w.key("ctrl+n")
            assert _step(w, 0)["form"]["focus"] == "Pick(0)"
            w.key("Right")
            _panel(w, lambda p: p["form"]["focus"] == "Pick(1)")
            w.key("Left")
            _panel(w, lambda p: p["form"]["focus"] == "Pick(0)")
            w.key("shift+Return")  # Shift+Enter chooses with the options (a plain Enter starts the session at once: `test_one_touch_window`)

            # step two: the account and the folder (what the form's rows say), Back and Next
            second = _step(w, 1)
            assert step_title(second) == "New session - step 2 of 3 - Account and folder" and second["text_entry"] and second["form"]["focus"] == "Folder"
            assert (second["form"]["provider"], second["form"]["account"]) == ("claude", made["Work"])
            assert [line.lstrip("> ").split()[0] for line in second["body"][:5] if line.strip()] == ["Account", "Folder", "Sign", "Back", "Next"], second["body"]
            assert not any(line.lstrip("> ").startswith(("Name", "Model", "Effort", "Permission")) for line in second["body"]), "the options are the next step"
            w.type_text(str(project))
            w.key("Return")  # Enter is Next

            # step three: the options and the start; Esc goes back with what was typed kept, and the name is asked here
            third = _step(w, 2)
            assert step_title(third) == "New session - step 3 of 3 - Options and start" and third["form"]["focus"] == "Name" and third["form"]["folder"] == str(project)
            assert any(line.lstrip("> ").startswith("Start session") for line in third["body"]) and any(line.lstrip("> ").startswith("Back") for line in third["body"])
            w.key("Escape")
            back = _step(w, 1)
            assert back["input"] == str(project) and back["form"]["focus"] == "Folder", "the folder is on the input line again"
            w.key("Escape")
            _step(w, 0)
            assert conn.call(op="status")["sessions"] == [], "choosing creates nothing"
            w.key("shift+Return")
            _step(w, 1)
            w.key("Return")
            _step(w, 2)
            w.type_text("api")
            w.key("Return")
            state = wait_for(lambda: (u := w.ui())["panel"] is None and len(u["rows"]) == 1 and u)
            entry = conn.call(op="status")["sessions"][0]
            assert (entry["cwd"], entry["name"], entry["account"], entry["provider"]) == (str(project), "api", made["Work"], "claude"), entry
            assert state["selected"] == entry["session"]

            # the one-page form is still there, with every row, on its key (M24-P04: the line of the File menu is gone)
            w.key("ctrl+shift+o")
            plain = _panel(w, lambda p: p["form"] is not None)
            assert plain["title"] == "New session" and plain["form"]["wizard"] is None and plain["form"]["tiles"] is None, plain["title"]
            rows = [line.lstrip("> ").split()[0] for line in plain["body"] if line.strip()]
            assert [r for r in rows if r != "recent"][:4] == ["Provider", "Account", "Folder", "Name"], plain["body"]  # a recent folder (the one just used) is a row of its own
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)


def test_local_llm_needs_no_account_and_looks_at_this_machine_as_soon_as_its_icon_is_chosen():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        server = FakeServer(openai_models(("tiny-llama", "qwen-small")))
        try:
            write_proc(root / "fake_proc", [{"port": server.port, "address": "127.0.0.1", "inode": 10}], {7: ("server-process", [10])})
            kwargs, _made, _received = _rig(root, [], ("--llm-proc-root", str(root / "fake_proc")))
            with ProductWindow(**kwargs) as w:
                conn = Conn(w.socket)
                _ready(w)
                w.click(*centre(_button(w, "new_session")["rect"]))
                first = _step(w, 0)
                assert [t["enabled"] for t in first["form"]["tiles"]] == [False, False, False, True, True], "no account and no agy: Claude, agy and Codex are grey, Local LLM and Terminal are not"
                assert first["form"]["focus"] == "Pick(3)", "and it has the focus"
                assert any("Claude and Codex need an account first" in line for line in first["body"]), first["body"]
                time.sleep(0.8)
                assert server.connections == 0, "the icons look at nothing"

                w.click(*centre(first["form"]["tiles"][3]["rect"]))
                second = _step(w, 1)
                wait_for(lambda: w.ui()["panel"]["form"]["scanned"])
                form = w.ui()["panel"]["form"]
                assert server.connections > 0, "choosing the Local LLM icon looked at this machine"
                assert step_title(second) == "New session - step 2 of 3 - Local LLM server" and len(form["servers"]) == 1 and "openai" in form["servers"][0], form["servers"]
                assert form["focus"] == "Server" and form["local_model"] == "tiny-llama" and form["problem"] is None, form
                body = w.ui()["panel"]["body"]
                assert any(line.startswith("> 127.0.0.1:") and "openai" in line for line in body) and any("Found 1 server" in line for line in body), body

                two = _boxes(w, 1)
                servers = [c for c in two["panel"]["form"]["cards"] if c["items"][0]["text"].startswith("127.0.0.1:")]
                assert len(servers) == 1 and servers[0]["items"][0]["chosen"] is True and servers[0]["items"][0]["icon"] == "local" and "openai" in servers[0]["items"][0]["hint"], two["panel"]["form"]["cards"]
                assert two["Server"]["items"][0]["text"] == "Look again", "a card that looks again, where the Server row was"
                look = two["Server"]["items"][0]["rect"]
                assert w.bright(int(look[2]) + 14, int(look[1]), 1190, int(look[3]), 90) == 0, "the text of the row (the server's line, much longer than the card) is covered: nothing is left beside the card"
                w.click(*centre(two["Next"]["items"][0]["rect"]))  # Next
                third = _step(w, 2)
                assert step_title(third) == "New session - step 3 of 3 - Options and start" and not any(line.lstrip("> ").startswith(("Folder", "Account")) for line in third["body"]), third["body"]
                three = _boxes(w, 2)
                assert [i["text"] for i in three["Model"]["items"]] == ["tiny-llama", "qwen-small"] and "Effort" not in three and "Permission" not in three
                w.click(*centre(three["Model"]["items"][1]["rect"]))
                assert _boxes(w, 2)["panel"]["form"]["local_model"] == "qwen-small"
                w.click(*centre(_boxes(w, 2)["Start session"]["items"][0]["rect"]))  # the card starts
                wait_for(lambda: conn.call(op="status")["sessions"])
                entry = conn.call(op="status")["sessions"][0]
                assert entry["provider"] == "local", entry
        finally:
            server.close()


def test_the_house_opens_the_same_wizard_for_a_home_session_with_no_folder_and_starts_one():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        kwargs, made, _received = _rig(root, [("Work", "claude")])
        with ProductWindow(**kwargs) as w:
            conn = Conn(w.socket)
            _ready(w)
            menu_click(w, 1, "New Bot session")  # M27-P04: the robot makes the Bot of the current folder; the Bots-place session is Session > New Bot session (Ctrl+Shift+N)
            first = _step(w, 0)
            assert step_title(first) == "New Bot session - step 1 of 3 - Choose" and first["form"]["wizard"]["home"] is True
            _shift_click(w, *centre(first["form"]["tiles"][0]["rect"]))
            second = _step(w, 1)
            assert step_title(second) == "New Bot session - step 2 of 3 - Account" and second["form"]["focus"] == "Account" and second["text_entry"] is False, second["title"]
            assert not any(line.lstrip("> ").startswith(("Folder", "Recent")) for line in second["body"]), second["body"]
            assert any("Bot session" in line and "scratch workspace" in line for line in second["body"]), second["body"]
            w.key("Return")  # Next
            _step(w, 2)
            w.key("Return")  # Enter on the name row starts
            home = wait_for(lambda: (x := w.ui()) and x["panel"] is None and len(x["tabs"]["items"]) == 1 and x["telemetry"]["shown"] and x)
            tab = home["tabs"]["items"][0]
            assert tab["global"] is True and tab["label"].startswith("B·"), tab
            entry = conn.call(op="status")["sessions"][0]
            assert entry["account"] == made["Work"] and entry["provider"] == "claude", entry


def test_the_second_and_third_step_paint_chips_and_cards_and_a_click_on_one_chooses_it():
    """M22-P07: the account, the model, the effort and the permission are chips in one row (the chosen one filled), the recent folders, Back, Next and Start are cards; a click on a box does
    what the keys did on its row, the text rows keep what only the keys and the typing can do, and what the person chose is what the host started."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        project = root.resolve() / "project"
        project.mkdir()
        kwargs, made, received = _rig(root, [("Work", "claude"), ("Home", "claude")])
        with ProductWindow(**kwargs) as w:
            conn = Conn(w.socket)
            _ready(w)
            w.click(*centre(_button(w, "new_session")["rect"]))
            _shift_click(w, *centre(_step(w, 0)["form"]["tiles"][0]["rect"]))
            w.type_text(str(project))                                     # the folder is typed: its row stays text
            two = _boxes(w, 1)
            account = two["Account"]
            names = [i["text"] for i in account["items"]]
            assert account["chips"] is True and names[-1] == "+ New account" and sorted(n.split(" ")[0] for n in names[:-1]) == ["Home", "Work"], names
            assert [i["icon"] for i in account["items"]] == ["claude", "claude", "plus"] and sum(i["chosen"] for i in account["items"]) == 1
            assert "Folder" not in two and two["Back"]["items"][0]["icon"] == "back" and two["Next"]["items"][0]["enabled"] is True and two["Next"]["items"][0]["hint"] == "Enter"
            first, other = (next(i for i in account["items"] if i["chosen"]), next(i for i in account["items"][:-1] if not i["chosen"]))
            assert _gray(w, first["rect"], 2) > _gray(w, other["rect"], 2), "the chosen chip is filled, the other is not"
            row = (first["rect"][1], first["rect"][3])

            # a click beside the chips, on the covered text of the row, is no choice (the text under it used to change on a click)
            w.click(account["items"][-1]["rect"][2] + 60, (row[0] + row[1]) / 2)
            assert _boxes(w, 1)["panel"]["form"]["account"] == made[first["text"].split(" ")[0]], "a click beside the chips changed the account"

            # a click on a chip chooses that account (the folder that was typed is kept), the keys are then on the account row
            w.click(*centre(other["rect"]))
            now = _boxes(w, 1)
            label = other["text"].split(" ")[0]
            assert [i["chosen"] for i in now["Account"]["items"]] == [i["text"] == other["text"] for i in account["items"]] and now["panel"]["form"]["account"] == made[label], now["panel"]["form"]
            assert now["Account"]["focus"] is True and now["panel"]["form"]["folder"] == str(project)
            w.click(*centre(now["Next"]["items"][0]["rect"]))             # a card: Next
            three = _boxes(w, 2)
            assert [three[k]["chips"] for k in ("Model", "Effort", "Permission")] == [True, True, True] and "Name" not in three
            assert [i["text"] for i in three["Model"]["items"]] == ["default", "fable", "opus", "sonnet", "haiku"] and [i["text"] for i in three["Permission"]["items"]] == ["Skip agent prompts", "Ask for approval"]
            pick = lambda row, text: w.click(*centre(next(i for i in _boxes(w, 2)[row]["items"] if i["text"] == text)["rect"]))
            pick("Model", "opus")
            pick("Effort", "high")
            pick("Permission", "Ask for approval")
            form = _boxes(w, 2)["panel"]["form"]
            assert (form["model"], form["effort"], form["mode"], form["focus"]) == ("opus", "high", "default", "Permission"), form
            assert conn.call(op="status")["sessions"] == [], "choosing creates nothing"
            w.click(*centre(_boxes(w, 2)["Start session"]["items"][0]["rect"]))
            wait_for(lambda: w.ui()["panel"] is None and conn.call(op="status")["sessions"])
            entry = conn.call(op="status")["sessions"][0]
            assert (entry["cwd"], entry["account"], entry["chosen_model"], entry["chosen_effort"]) == (str(project), made[label], "opus", "high"), entry

            # the next wizard offers the folder just used as a card: a click on it takes it into the folder row
            w.key("ctrl+n")
            _step(w, 0)
            w.key("shift+Return")
            again = _boxes(w, 1)
            card = next(c for c in again["panel"]["form"]["cards"] if c["items"][0]["text"] == str(project))   # (the first recent folder carries the word `recent`)
            assert card["chips"] is False and card["items"][0]["chosen"] is True
            w.key("ctrl+u")
            _panel(w, lambda p: p["input"] == "")
            w.click(*centre(card["items"][0]["rect"]))
            _panel(w, lambda p: p["input"] == str(project) and p["form"]["focus"] == "Folder")
            w.key("Escape")
            w.key("Escape")
