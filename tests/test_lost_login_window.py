"""M25-P23b, in the window: an account whose login is lost is shown as lost (a key on its card in the list of accounts and on the cards of its chats) and a click on the key opens its sign-in screen and
returns to where it was clicked; a turn that fails because of the login opens that screen by itself, once for each failure, and a success or Esc goes back to the session. The programs are doubles (the
login double answers `status` the way Claude does, the Claude double fails a turn the way a signed-out program does); a private Xvfb and synthetic homes, nothing real is looked at."""

from __future__ import annotations

import os
import sys
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.gui_helpers import centre
from tests.test_chats_pagination_and_resume import _seed_claude_jsonl
from tests.test_codex_adapter import usual_umask, wait_for
from tests.test_login import FAKE
from tests.test_new_session_screen import claude_args
from tests.test_terminal_tab import shot

CODE = "CANARYCODE9"


def host_args(root: Path) -> list[str]:
    c_args, _received = claude_args(root)
    return [*c_args, "--login-bin", sys.executable, "--login-arg", "-I", "--login-arg", str(FAKE), "--login-arg", "code", "--log-dir", str(root / "logs")]


def sign_in(conn: Conn, who: str) -> None:
    """A whole sign-in through the host's own operations (the code is the double's)."""
    assert conn.call(op="account.login.start", account=who)["ok"] == 1
    wait_for(lambda: conn.call(op="account.login.status", account=who).get("needs_code"))
    assert conn.call(op="account.login.input", account=who, code=CODE)["ok"] == 1
    wait_for(lambda: conn.call(op="account.login.status", account=who)["state"] == "succeeded")


def finish_on_screen(w: ProductWindow, conn: Conn, who: str) -> None:
    """The sign-in the window started waits for a code: the person's typing is the host's `account.login.input`."""
    wait_for(lambda: conn.call(op="account.login.status", account=who).get("needs_code"))
    assert conn.call(op="account.login.input", account=who, code=CODE)["ok"] == 1


def title(w: ProductWindow) -> str:
    return ((w.ui()["panel"] or {}).get("title")) or ""


def signin(w: ProductWindow) -> dict:
    return w.ui()["signin"]


def bring_to_front(w: ProductWindow, sid: str) -> None:
    """The person clicks the tab of the session (the window does not put a session in front by itself)."""
    u = wait_for(lambda: (u := w.ui()) and any(t["session"] == sid for t in u["tabs"]["items"]) and u)
    t = next(t for t in u["tabs"]["items"] if t["session"] == sid)
    w.click((t["rect"][0] + t["close_rect"][0]) / 2, (t["rect"][1] + t["rect"][3]) / 2)
    wait_for(lambda: w.ui()["selected"] == sid and w.ui()["panel"] is None)


def inside(rect, outer) -> bool:
    return rect[2] > rect[0] and rect[3] > rect[1] and rect[0] >= outer[0] and rect[2] <= outer[2] and rect[1] >= outer[1] and rect[3] <= outer[3]


def test_a_lost_login_is_a_key_on_the_cards_of_the_chats_and_a_click_on_it_opens_the_sign_in_and_a_success_returns_to_the_place():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        made: dict[str, str] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            made["work"], made["fine"] = account(conn, "Work", "claude"), account(conn, "Fine", "claude")
            sign_in(conn, made["fine"])
            now = int(time.time())
            for who, chat, name in ((made["work"], "cl-work", "Work chat"), (made["fine"], "cl-fine", "Fine chat")):
                _seed_claude_jsonl(Path(w.directory) / "state" / "lico" / "accounts" / who / "claude", "p", chat, str(proj), name, "answer", now - 7200)
            assert conn.call(op="session.create", kind="claude", account=made["fine"], mode="auto", cwd=str(proj), name="Here")["ok"] == 1

        with ProductWindow(host_binary=LICO, host_args=host_args(root), env_extra={"LANG": "C.UTF-8", "LICO_NO_AUTO_OPEN": "1"}, before_window=setup) as w:
            conn = Conn(w.socket)
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            u = wait_for(lambda: (x := w.ui()) and len(x["tabs"]["items"]) == 1 and x["sidebar"]["shown"] is True and x)
            tab = u["tabs"]["items"][0]
            w.click((tab["rect"][0] + tab["close_rect"][0]) / 2.0, (tab["rect"][1] + tab["rect"][3]) / 2.0)
            wait_for(lambda: (x := w.ui()) and x["sidebar"]["cwd"] == str(proj) and x["sidebar"]["parent"] and x)
            wait_for(lambda: signin(w)["signed_out"] == [made["work"]])         # the host says which account is signed out; the other is signed in
            w.click(*centre(w.ui()["sidebar"]["chats_tab_rect"]))
            listed = wait_for(lambda: (s := w.ui()["sidebar"]) and s["tab"] == "chats" and s["chats_loading"] is False and s["chats_total"] >= 3 and s)
            by_id = {e["provider_session"]: e for e in listed["chats_entries"]}
            work, fine = by_id["cl-work"], by_id["cl-fine"]
            assert work["lost"] is True and fine["lost"] is False, (work, fine)
            assert inside(work["key_rect"], work["rect"]) and work["key_rect"][2] <= work["glyph_rect"][0] and work["folder_rect"][2] <= work["key_rect"][0], work
            assert fine["key_rect"] == [0.0, 0.0, 0.0, 0.0] and all(not e["lost"] for e in listed["chats_entries"] if e["provider_session"] != "cl-work")
            tabs_before = len(w.ui()["tabs"]["items"])
            shot(w, "p23b_1_chats_key.png")

            # a click on the key opens the sign-in screen of that account, not the chat; the screen returns to the place
            w.click(*centre(work["key_rect"]))
            wait_for(lambda: title(w).startswith("Sign in:") and signin(w)["back"] == "place")
            time.sleep(0.5)
            shot(w, "p23b_2_sign_in_from_chats.png")
            assert len(w.ui()["tabs"]["items"]) == tabs_before, "the chat was not opened by the click on its key"
            finish_on_screen(w, conn, made["work"])
            wait_for(lambda: w.ui()["panel"] is None and signin(w)["signed_out"] == [])
            assert "Signed in." in w.ui()["header"], "the person is told, in the words the screen already has"
            assert w.ui()["sidebar"]["tab"] == "chats", "back where the click was: the Chats list"
            fresh = wait_for(lambda: {e["provider_session"]: e for e in w.ui()["sidebar"]["chats_entries"]}["cl-work"]["lost"] is False)
            assert fresh is True


def test_a_lost_login_is_a_key_on_the_card_of_the_account_and_esc_or_a_success_goes_back_to_the_list():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        made: dict[str, str] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            made["fine"], made["work"] = account(conn, "Fine", "claude"), account(conn, "Work", "claude")
            sign_in(conn, made["fine"])

        with ProductWindow(host_binary=LICO, host_args=host_args(root), env_extra={"LANG": "C.UTF-8", "LICO_NO_AUTO_OPEN": "1"}, before_window=setup) as w:
            conn = Conn(w.socket)
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            wait_for(lambda: signin(w)["signed_out"] == [made["work"]])
            w.key("ctrl+a")
            wait_for(lambda: title(w) == "Accounts")

            def cards() -> dict:
                return {c["account"]: c for c in w.ui()["panel"]["acct"]["cards"] if not c["plus"]}

            wait_for(lambda: cards().get(made["work"], {}).get("key_rect"))
            fine, work = cards()[made["fine"]], cards()[made["work"]]
            assert work["lost"] is True and fine["lost"] is False and fine["signed_in"] is True, (fine, work)   # M25-P25: the account that is signed in has the green key, a picture only
            assert inside(work["key_rect"], work["rect"]), work
            shot(w, "p23b_3_account_key.png")

            # the key opens the sign-in of that account, not its page; Esc goes back to the list and ends the attempt
            w.click(*centre(work["key_rect"]))
            wait_for(lambda: title(w).startswith("Sign in:") and signin(w)["back"] == "accounts")
            w.key("Escape")
            wait_for(lambda: title(w) == "Accounts" and signin(w)["back"] is None)
            wait_for(lambda: conn.call(op="account.login.status", account=made["work"])["state"] in ("cancelled", "none"))
            assert made["work"] in signin(w)["signed_out"], "Esc renewed nothing"

            # the same again, to the end: the list is back with the account no longer lost
            w.click(*centre(cards()[made["work"]]["key_rect"]))
            wait_for(lambda: title(w).startswith("Sign in:") and signin(w)["back"] == "accounts")
            finish_on_screen(w, conn, made["work"])
            wait_for(lambda: title(w) == "Accounts" and "Signed in." in w.ui()["panel"]["body"])
            wait_for(lambda: cards()[made["work"]]["lost"] is False)
            assert signin(w)["signed_out"] == []
            wait_for(lambda: cards()[made["work"]]["signed_in"] is True)         # M25-P25: signed in again, the key is green now


def test_a_turn_that_fails_because_of_the_login_opens_the_sign_in_of_the_session_once_and_the_person_comes_back_to_the_session():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        made: dict[str, str] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            made["work"] = account(conn, "Work", "claude")
            session = conn.call(op="session.create", kind="claude", account=made["work"], mode="auto", cwd=str(proj), name="Left")
            assert session["ok"] == 1, session
            made["session"], made["generation"] = session["session"], session["generation"]

        with ProductWindow(host_binary=LICO, host_args=host_args(root), env_extra={"LANG": "C.UTF-8", "LICO_NO_AUTO_OPEN": "1"}, before_window=setup) as w:
            conn = Conn(w.socket)
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            bring_to_front(w, made["session"])
            assert signin(w)["opened_for"] == [], "nothing failed yet: the screen is not opened for an account that is merely signed out"

            counter = iter(range(1, 100))

            def fail() -> None:
                reply = conn.call(op="input", session=made["session"], generation=made["generation"], request_id=f"f{next(counter)}", text="loggedout")
                assert reply["ok"] == 1, reply

            # the failure opens the sign-in of the session's account, and the session is the one in front
            fail()
            wait_for(lambda: title(w).startswith("Sign in:") and signin(w)["opened_for"] == [made["session"]] and signin(w)["back"] == "place")
            # Esc is back in the session, and the screen is not opened again for the same failure
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None and w.ui()["selected"] == made["session"])
            for _ in range(8):
                time.sleep(0.5)
                assert w.ui()["panel"] is None, "once for each failure"
            assert signin(w)["opened_for"] == [made["session"]]
            # a sign-in that ends well clears the issue, so the next failure is a new one
            sign_in(conn, made["work"])
            wait_for(lambda: signin(w)["opened_for"] == [] and signin(w)["signed_out"] == [])
            fail()
            wait_for(lambda: title(w).startswith("Sign in:") and signin(w)["opened_for"] == [made["session"]])
            finish_on_screen(w, conn, made["work"])
            wait_for(lambda: w.ui()["panel"] is None and w.ui()["selected"] == made["session"])
            assert "Signed in." in w.ui()["header"]


def test_a_session_on_the_persons_own_login_opens_no_sign_in_screen_and_shows_no_key():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        made: dict[str, str] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            session = conn.call(op="session.create", kind="claude", account="native-claude", mode="auto", cwd=str(proj), name="Own")
            assert session["ok"] == 1, session
            made["session"], made["generation"] = session["session"], session["generation"]

        with ProductWindow(host_binary=LICO, host_args=host_args(root), env_extra={"LANG": "C.UTF-8", "LICO_NO_AUTO_OPEN": "1"}, before_window=setup) as w:
            conn = Conn(w.socket)
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            bring_to_front(w, made["session"])
            assert conn.call(op="input", session=made["session"], generation=made["generation"], request_id="n1", text="loggedout")["ok"] == 1
            wait_for(lambda: "account issue: authentication_failed" in w.ui()["header"])      # the status line says it, as it always did
            for _ in range(8):
                time.sleep(0.5)
                assert w.ui()["panel"] is None, "the person's own login is not signed in to from Lico"
            assert signin(w)["opened_for"] == [] and signin(w)["signed_out"] == []
