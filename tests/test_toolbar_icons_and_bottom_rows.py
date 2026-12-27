"""M22-P04: the top and the bottom of the window. The toolbar under the menu bar is icon buttons (`M22-P04b`: Accounts first, then New Bot session and New session, `M25-P10`, then Open browser; M27-P04: the owner's
order Account, Bot and New session, Search words and Open browser, Dashboard, and the theme alone at the right), the tab row holds tabs only (no `+ +B +BL +G`),
the window never says Global (the menu, the start screen, the tab caption `H`, the telemetry strip), and the bottom is the telemetry strip, the PATH row, then the HINT row last; the path row is
never empty (`lico://bots` in Bots, M25-P18). A private Xvfb, synthetic homes, mocked providers: no real home is read."""

from __future__ import annotations

from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.gui_helpers import menu_click
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import claude_args
from tests.test_running_elsewhere_window import _centre


def step_title(panel):
    """The wizard's step as the state says it (the title of the panel is only the name of what is made)."""
    return (((panel or {}).get("form") or {}).get("wizard") or {}).get("title", "")

LEFT_OVER_TAB_BUTTONS = ("new_rect", "new_global_rect", "new_browser_rect", "new_browser_local_rect")


def _menu_labels(w: ProductWindow, index: int) -> list[str]:
    w.click(*_centre(w.ui()["menu"]["titles"][index]["rect"]))
    items = wait_for(lambda: (m := w.ui()["menu"]) and m["open"] == index and m["items"] and m["items"])
    labels = [i["label"] for i in items]
    w.key("Escape")
    wait_for(lambda: w.ui()["menu"]["open"] is None)
    return labels


def test_the_toolbar_is_four_icon_buttons_the_tab_row_has_none_and_no_word_says_global():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        c_args, _rec = claude_args(root)

        def setup(w: ProductWindow) -> None:
            account(Conn(w.socket), "ClaudeWork", "claude")

        with ProductWindow(host_binary=LICO, host_args=[*c_args, "--log-dir", str(root / "logs")], env_extra={"LANG": "C.UTF-8"}, before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            u = wait_for(lambda: (x := w.ui()) and x["toolbar"]["shown"] and x["sidebar"]["shown"] and x["start_screen"] and x)

            # the toolbar (M27-P04): seven icon buttons in the owner's order of 2026-12-09 (the account; the Bot and the plus; the magnifier and the browser; the Dashboard; the theme alone at the right edge),
            # square, with their words in the state; the text buttons are not drawn. The robot's word and the Dashboard's use follow the folder: with a folder current the robot says it makes the folder's Bot
            has_folder = bool(u["sidebar"]["cwd"]) and not u["sidebar"]["global_scope"]
            buttons = u["toolbar"]["buttons"]
            assert [b["id"] for b in buttons] == ["accounts", "new_bot", "new_session", "words", "new_browser", "new_terminal", "dashboard", "call_tab", "fold_answers", "chat_verbosity", "theme"], [b["id"] for b in buttons]
            assert [b["icon"] for b in buttons] == ["account", "bot", "plus", "search", "browser", "terminal", "dashboard", "phone", "unfold", "chat_only", "moon"]
            bot_word = "Make a Bot for this folder" if has_folder else "New global Bot"
            assert [b["label"] for b in buttons] == ["Accounts", bot_word, "New session", "Search words", "Open browser", "Open terminal", "Dashboard", "Call tab: shown", "Answers: expanded (all open)", "Chat view: chat only (tools hidden)", "Theme: dark"]
            assert [b["enabled"] for b in buttons] == [True, True, True, True, True, True, has_folder, True, True, True, True] and all(b["rect"] for b in buttons)
            # M24-P09: each icon is a square of TWICE the old side (one text line and a pixel), at any text size or scale: the menu bar's height is (line + 6) x scale (M24-P11g: it was
            # line + 4, the height of the left column's tabs now), so the scale is the menu bar's height over (font + 10)
            font = u["settings"]["font_px"]
            menu_h = u["menu"]["titles"][0]["rect"][3] - u["menu"]["titles"][0]["rect"][1]
            scale = menu_h / (font + 10)
            want = 2 * (font + 5) * scale
            for b in buttons:
                wd, ht = b["rect"][2] - b["rect"][0], b["rect"][3] - b["rect"][1]
                assert abs(wd - ht) <= 2 and abs(ht - want) <= 2, (b["id"], b["rect"], want)
                assert b["rect"][1] >= u["menu"]["titles"][0]["rect"][3], ("below the menu bar", b["id"], b["rect"])
            assert all(a["rect"][2] <= b["rect"][0] for a, b in zip(buttons, buttons[1:])), "left to right, not overlapping"
            # the groups: a gap of about half an icon before the Bot, the magnifier and the Dashboard, the ordinary gap inside a group; fold_answers, chat_verbosity and theme sit at the right edge
            gap = [b["rect"][0] - a["rect"][2] for a, b in zip(buttons, buttons[1:])]  # accounts|bot, bot-plus, plus|words, words-browser, browser-terminal, terminal|dashboard, dashboard|call_tab, call_tab-fold_answers, fold_answers-chat_verbosity, chat_verbosity-theme
            half = want / 2
            assert all(gap[i] >= 0.45 * want for i in (0, 2, 5)), (gap, want)
            assert all(gap[i] < half for i in (1, 3, 4, 7, 8, 9)) and min(gap[0], gap[2], gap[5]) > max(gap[1], gap[3], gap[4], gap[7], gap[8], gap[9]), ("no group gap inside a group", gap, want)
            window_w = u["layout"]["window_size"][0]
            assert gap[6] >= 0.45 * want and window_w - 12 * scale <= buttons[-1]["rect"][2] <= window_w, ("right-edge icons flush right", buttons[-4]["rect"], buttons[-3]["rect"], buttons[-2]["rect"], buttons[-1]["rect"], window_w)

            # the tab row holds tabs only
            assert not any(k in u["tabs"] for k in LEFT_OVER_TAB_BUTTONS), sorted(u["tabs"])
            assert "Global" not in u["start_screen"] and "Ctrl+Shift+N  new Bot session" in u["start_screen"], u["start_screen"]

            # the menus: no entry says Global; the Session menu has the new entries with their keys
            session_menu = _menu_labels(w, 1)
            assert "New Bot session" in session_menu and "New browser tab" in session_menu, session_menu
            assert "New local browser tab" in _menu_labels(w, 4), "M24-P04: the local tab is on the menu More"
            for index in range(5):
                assert not any("Global" in label for label in _menu_labels(w, index)), index

            # a click on each icon opens what it says (M22-P04b, M25-P10: the Bot and the plus open the wizard, on its first step)
            w.click(*_centre(buttons[0]["rect"]))
            wait_for(lambda: (x := w.ui()) and x["panel"] and x["panel"]["title"] == "Accounts" and x)
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            w.click(*_centre(buttons[1]["rect"]))
            if has_folder:
                # M27-P04: the robot makes the Bot of the folder on the left: the wizard's first step, the folder fixed to it (a global Bot is Session > New Bot session or the Bots tab's last line)
                home = wait_for(lambda: (x := w.ui()) and x["panel"] and x["panel"]["form"] and x["panel"]["form"]["wizard"] and x["panel"]["form"]["folder"] == u["sidebar"]["cwd"] and x)
            else:
                home = wait_for(lambda: (x := w.ui()) and x["panel"] and step_title(x["panel"]) == "New Bot session - step 1 of 3 - Choose" and x["panel"]["form"]["folder"] == "" and x)
            assert not any("Global" in line for line in home["panel"]["body"]) and "Global" not in home["panel"]["title"], home["panel"]
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            menu_click(w, 1, "New Bot session")  # the global Bot is on the Session menu, on its first step, with no folder
            home = wait_for(lambda: (x := w.ui()) and x["panel"] and step_title(x["panel"]) == "New Bot session - step 1 of 3 - Choose" and x["panel"]["form"]["folder"] == "" and x)
            assert not any("Global" in line for line in home["panel"]["body"]) and "Global" not in home["panel"]["title"], home["panel"]
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            w.click(*_centre(buttons[2]["rect"]))
            wait_for(lambda: (x := w.ui()) and x["panel"] and step_title(x["panel"]) == "New session - step 1 of 3 - Choose" and x)
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            w.click(*_centre(buttons[3]["rect"]))  # M27-P04: the magnifier is the fourth icon, the browser the fifth
            wait_for(lambda: (x := w.ui()) and x["panel"] and x["panel"]["title"] == "Search words" and x)
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            w.click(*_centre(buttons[4]["rect"]))
            wait_for(lambda: (b := w.ui()["browser"]) and b["shown"] and b["prompt"] is False)
            w.click(*_centre(buttons[5]["rect"]))
            wait_for(lambda: (t := w.ui()["terminal"]) and t["shown"] and t["tabs"])
            w.key("ctrl+shift+w")
            wait_for(lambda: w.ui()["terminal"]["tabs"] == [])


def test_a_home_session_has_the_caption_h_and_a_telemetry_strip_with_no_folder_and_the_path_row_that_is_never_empty():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        c_args, _rec = claude_args(root)

        def setup(w: ProductWindow) -> None:
            account(Conn(w.socket), "ClaudeWork", "claude")

        with ProductWindow(host_binary=LICO, host_args=[*c_args, "--log-dir", str(root / "logs")], env_extra={"LANG": "C.UTF-8"}, before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            u = wait_for(lambda: (x := w.ui()) and x["toolbar"]["shown"] and x["sidebar"]["shown"] and x)

            # nothing selected, Home: the path row says where the person is, never `none`
            bar = u["path_bar"]
            assert bar["text"] != "" and bar["source"] != "none", bar

            menu_click(w, 1, "New Bot session")  # M27-P04: the robot makes the Bot of the current folder; the Bots-place session is Session > New Bot session
            wait_for(lambda: (x := w.ui()) and x["panel"] and step_title(x["panel"]) == "New Bot session - step 1 of 3 - Choose" and x["panel"]["form"]["folder"] == "" and x)
            w.key("shift+Return")  # the icon that has the focus, with the options (a plain Enter starts the Bot session at once, M24-P02)
            wait_for(lambda: (x := w.ui()) and x["panel"] and x["panel"]["form"]["wizard"]["page"] == 1 and x)
            w.key("Return")  # Next
            wait_for(lambda: (x := w.ui()) and x["panel"] and x["panel"]["form"]["wizard"]["page"] == 2 and x)
            w.key("Return")  # Enter on the name row starts
            home = wait_for(lambda: (x := w.ui()) and x["panel"] is None and len(x["tabs"]["items"]) == 1 and x["telemetry"]["shown"] and x)
            tab = home["tabs"]["items"][0]
            assert tab["global"] is True and tab["picture"] == "bot", tab["picture"]
            # M27-P04: the strip says no folder and no place word for a session on this machine (the path row says where the session is)
            assert home["telemetry"]["cwd_text"] == "" and home["telemetry"]["cwd_rect"] is None, home["telemetry"]
            assert "Home" not in home["path_bar"]["text"] and "Global" not in home["path_bar"]["text"] and home["path_bar"]["text"] != "", home["path_bar"]

            # the bottom: the hint row is the last row, the path row is above it, the telemetry strip above that
            width, height = home["layout"]["window_size"]
            bar, hint = home["path_bar"], home["path_bar"]["hint_rect"]
            assert hint[0] == 0 and hint[2] == width and hint[3] == height and hint[3] - hint[1] >= 16, (hint, width, height)
            assert bar["rect"][0] == 0 and bar["rect"][2] == width and bar["rect"][3] == hint[1] and bar["rect"][3] - bar["rect"][1] >= 16, (bar["rect"], hint)
            assert bar["telem_rect"] is None or bar["telem_rect"][3] <= bar["rect"][1], bar
            assert "Ctrl+N" in home["hint"], home["hint"]


def test_the_sidebar_runs_from_the_top_of_the_window_and_the_menu_the_toolbar_and_the_dropdowns_stay_to_its_right():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        c_args, _rec = claude_args(root)

        def setup(w: ProductWindow) -> None:
            account(Conn(w.socket), "ClaudeWork", "claude")

        with ProductWindow(host_binary=LICO, host_args=[*c_args, "--log-dir", str(root / "logs")], env_extra={"LANG": "C.UTF-8"}, before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            u = wait_for(lambda: (x := w.ui()) and x["toolbar"]["shown"] and x["sidebar"]["shown"] and x["start_screen"] and x)
            list_w = u["layout"]["list_w"]
            assert list_w > 100, list_w

            # the sidebar's tabs are the first thing at the top of the window, and its column runs the whole height
            sb = u["sidebar"]
            assert sb["dir_tab_rect"][1] <= 4 and sb["chats_tab_rect"][1] <= 4, (sb["dir_tab_rect"], sb["chats_tab_rect"])
            assert sb["dir_tab_rect"][0] < list_w and sb["chats_tab_rect"][2] <= list_w, "the tabs are inside the column"

            # the menu bar, the toolbar and the window button are all to the right of the column
            titles = u["menu"]["titles"]
            assert all(t["rect"][0] >= list_w for t in titles), [t["rect"] for t in titles]
            assert all(b["rect"][0] >= list_w for b in u["toolbar"]["buttons"]), [b["rect"] for b in u["toolbar"]["buttons"]]
            assert u["window_btn"]["rect"][0] >= list_w, u["window_btn"]

            # a click on the sidebar's tab at the very top reaches the sidebar, not the menu
            w.click(*_centre(sb["chats_tab_rect"]))
            wait_for(lambda: w.ui()["sidebar"]["tab"] == "chats")

            # every dropdown opens to the right of the column, whichever title opened it
            for index in range(len(titles)):
                w.click(*_centre(titles[index]["rect"]))
                items = wait_for(lambda: (m := w.ui()["menu"]) and m["open"] == index and m["items"] and m["items"])
                assert all(i["rect"][0] >= list_w for i in items), (index, [i["rect"] for i in items])
                w.key("Escape")
                wait_for(lambda: w.ui()["menu"]["open"] is None)
