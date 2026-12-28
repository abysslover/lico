"""M25-P25 (the owner's words of 2026-11-28: icons of being signed in rather than sentences; show an account found signed out without a failed turn; the Bots line only once): the state of a login is a
key, green when the host says signed in, red when it is lost, none when it is not known or the session has no account of Lico's; it stands on the card of the account in the list of accounts and at the left of
the strip of the session in front (the red one there opens the sign-in and the person comes back to the session); and the place of a Bot session is said once (M27-P04: by the path bar alone; the strip no longer shows a folder). The programs are doubles (the login double answers `status` the way Claude does); a private Xvfb and synthetic homes, nothing real is looked at. A picture of each state is
kept for the owner under `LICO_P03_SCREENS` when it is set."""

from __future__ import annotations

import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.gui_helpers import centre, menu_click
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import claude_args
from tests.test_lost_login_window import bring_to_front, finish_on_screen, host_args, inside, signin, sign_in, title
from tests.terminal_tab_helpers import shot

ENV = {"LANG": "C.UTF-8", "LICO_NO_AUTO_OPEN": "1"}


def step_title(panel):
    return (((panel or {}).get("form") or {}).get("wizard") or {}).get("title", "")


def _telemetry(w: ProductWindow) -> dict:
    return w.ui()["telemetry"]


def _grays(w: ProductWindow, rect: list[float]) -> list[int]:
    data, width, _ = w.gray()
    x0, y0, x1, y1 = (int(round(v)) for v in rect)
    return [data[y * width + x] for y in range(y0, y1) for x in range(x0, x1)]


def test_a_signed_in_account_has_a_green_key_a_lost_one_a_red_key_in_the_list_of_accounts_and_in_the_strip_and_the_red_one_in_the_strip_opens_the_sign_in():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        made: dict[str, str] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            made["fine"], made["work"] = account(conn, "Fine", "claude"), account(conn, "Work", "claude")
            sign_in(conn, made["fine"])
            for who, name in ((made["fine"], "Fine-S"), (made["work"], "Work-S")):
                session = conn.call(op="session.create", kind="claude", account=who, mode="auto", cwd=str(proj), name=name)
                assert session["ok"] == 1, session
                made[name] = session["session"]
            native = conn.call(op="session.create", kind="claude", account="native-claude", mode="auto", cwd=str(proj), name="Own")
            assert native["ok"] == 1, native
            made["Own"] = native["session"]

        with ProductWindow(host_binary=LICO, host_args=host_args(root), env_extra=ENV, before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            wait_for(lambda: signin(w)["signed_out"] == [made["work"]])            # the host found it signed out: no turn has failed
            assert signin(w)["opened_for"] == []

            # the list of accounts: green on the one signed in, red on the one that is lost; a click on the green one is a click on the card
            w.key("ctrl+a")
            wait_for(lambda: title(w) == "Accounts")

            def cards() -> dict:
                return {c["account"]: c for c in w.ui()["panel"]["acct"]["cards"] if not c["plus"]}

            wait_for(lambda: cards().get(made["fine"], {}).get("signed_in") is True and cards().get(made["work"], {}).get("lost") is True)
            fine, work = cards()[made["fine"]], cards()[made["work"]]
            assert fine["signed_in"] is True and fine["lost"] is False and inside(fine["key_rect"], fine["rect"]), fine
            assert work["lost"] is True and work["signed_in"] is False and inside(work["key_rect"], work["rect"]), work
            shot(w, "p25_1_accounts_keys.png")
            w.click(*centre(fine["key_rect"]))
            wait_for(lambda: title(w).startswith("Account: claude / Fine"))        # the green key is part of the card: a click on it does what a click on the card does, it opens no sign-in
            assert signin(w)["back"] is None
            w.key("Escape")
            wait_for(lambda: title(w) == "Accounts")
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)

            # the strip of the session in front: green for the account that is signed in
            bring_to_front(w, made["Fine-S"])
            t = wait_for(lambda: (x := _telemetry(w)) and x["key"] == "in" and x)
            assert inside(t["key_rect"], t["rect"]) and t["status_text"].startswith("idle"), t
            ink = _grays(w, [t["key_rect"][0] - 4, t["key_rect"][1], t["key_rect"][2] + 4, t["key_rect"][3]])
            assert max(ink) - min(ink) > 60, "the picture of the key is drawn on the strip"
            gap = _grays(w, [t["key_rect"][2], t["key_rect"][1], t["key_rect"][2] + 3, t["key_rect"][3]])
            assert len(set(gap)) == 1, "the words of the strip start after the key, not on it"
            shot(w, "p25_2_strip_green.png")

            # red for the account found signed out with no failed turn; a click on it opens that sign-in and the person comes back to the session
            bring_to_front(w, made["Work-S"])
            t = wait_for(lambda: (x := _telemetry(w)) and x["key"] == "lost" and x)
            assert inside(t["key_rect"], t["rect"]), t
            shot(w, "p25_3_strip_red.png")
            w.click(*centre(t["key_rect"]))
            wait_for(lambda: title(w).startswith("Sign in:") and signin(w)["back"] == "place")
            finish_on_screen(w, Conn(w.socket), made["work"])
            wait_for(lambda: w.ui()["panel"] is None and w.ui()["selected"] == made["Work-S"])
            t = wait_for(lambda: (x := _telemetry(w)) and x["key"] == "in" and x)
            assert signin(w)["signed_out"] == [], "signed in: the key is green now"

            # a session on the person's own login has no account of Lico's: no key
            bring_to_front(w, made["Own"])
            t = wait_for(lambda: (x := _telemetry(w)) and x["shown"] and x["key"] == "" and x)
            assert t["key_rect"] is None, t


def test_the_strip_of_a_bots_place_session_shows_no_folder_and_no_place_word():
    """M27-P04 changed the second half of M25-P25: the strip no longer shows a folder at all, and the bar says the place of a Bot session of this machine (`lico://bots`, or `lico://bots/<folder>`) whatever
    the left side shows. The global Bot of this test is made by Session > New Bot session (the robot of the toolbar makes the Bot of the folder that is current)."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        c_args, _rec = claude_args(root)

        def setup(w: ProductWindow) -> None:
            account(Conn(w.socket), "ClaudeWork", "claude")

        with ProductWindow(host_binary=LICO, host_args=[*c_args, "--log-dir", str(root / "logs")], env_extra={"LANG": "C.UTF-8"}, before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            wait_for(lambda: (x := w.ui()) and x["toolbar"]["shown"] and x["sidebar"]["shown"] and x)
            menu_click(w, 1, "New Bot session")
            wait_for(lambda: (x := w.ui()) and x["panel"] and step_title(x["panel"]) == "New Bot session - step 1 of 3 - Choose" and x)
            w.key("shift+Return")
            wait_for(lambda: (x := w.ui()) and x["panel"] and x["panel"]["form"]["wizard"]["page"] == 1 and x)
            w.key("Return")
            wait_for(lambda: (x := w.ui()) and x["panel"] and x["panel"]["form"]["wizard"]["page"] == 2 and x)
            w.key("Return")
            home = wait_for(lambda: (x := w.ui()) and x["panel"] is None and len(x["tabs"]["items"]) == 1 and x["telemetry"]["shown"] and x)

            # M27-P04: the strip never shows a folder (its `Bots` place word is gone too for a session on this machine); where the session is, is the path bar's to say. The bar's text for a Bots-place
            # session that the left side does not follow is not pinned here: the old test reached the global scope by the pill `Bots  lico://bots`, which is gone.
            strip = home["telemetry"]
            assert strip["cwd_text"] == "" and strip["cwd_rect"] is None and strip["global"] is True, strip
            assert strip["tokens_text"] != "" and strip["model_text"] != "", "the rest of the strip is as it was"
            assert home["path_bar"]["text"], "the bar is never empty"
            shot(w, "p25_4_bots_left_on_a_folder.png")

            # the Bots tab (the third tab of the left side) opens: the strip is as it was
            w.click(*centre(home["sidebar"]["bots_tab_rect"]))
            home = wait_for(lambda: (x := w.ui()) and x["sidebar"]["tab"] == "bots" and x)
            strip = home["telemetry"]
            assert strip["cwd_text"] == "" and strip["cwd_rect"] is None and strip["global"] is True, strip
            assert strip["tokens_text"] != "" and strip["model_text"] != "", "the rest of the strip is as it was"
            shot(w, "p25_5_bots_once.png")
