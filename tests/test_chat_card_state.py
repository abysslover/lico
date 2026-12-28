"""M22-P04c in the window: a Chats card shows the state of its chat as a picture at the right end of its second line. A chat that is open in a tab is a disc (green while its memory is fine, orange
from the warning level, red from the limit: the colours of the tab list's figure and the same limits), a chat whose tab is closed is a ring, a chat that is not open has none. The card has the
provider as a picture (no letter), the title on the first line with the time at its right end, no word of state; the hint row says what the card says, with the figure. A private Xvfb, the
simulator that holds memory on request, synthetic homes: nothing of the real machine is looked at."""

from __future__ import annotations

import os
import re
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from lico_protocol import v1
from tests.account_helpers import account
from tests.test_activity import begin
from tests.adapter_helpers import status_of
from tests.domain_helpers import _records, _seed_claude_jsonl
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import claude_args, new_claude
from tests.adapter_helpers import records as _log_of
from tests.test_running_elsewhere_window import _centre

SCREENS = Path(os.environ["LICO_M22_SCREENS"]) if os.environ.get("LICO_M22_SCREENS") else None


def shot(w, name):
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        w.png(SCREENS / name)


def run(mib, check):
    """A window with an open chat whose agent holds `mib` MiB, a chat whose tab was closed and the limits 40 and 60 MB (the tests of the memory guard use the same file)."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj-card").resolve()
        proj.mkdir(mode=0o700)
        c_args, _rec = claude_args(root)
        made = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            work = account(conn, "ClaudeWork", "claude")
            heavy = conn.call(op="session.create", kind="claude", account=work, mode="auto", cwd=str(proj), name="Heavy")
            shut = conn.call(op="session.create", kind="claude", account=work, mode="auto", cwd=str(proj), name="Shut")
            assert heavy["ok"] == 1 and shut["ok"] == 1, (heavy, shut)
            begin(conn, shut["session"], shut["generation"], "initial turn")
            wait_for(lambda: "[turn completed]" in _records(root / "logs", shut["session"]))
            assert conn.call(op="session.close", session=shut["session"], generation=shut["generation"])["ok"] == 1
            wait_for(lambda: status_of(conn, shut["session"])["state"] == "disconnected")
            made.update(heavy=heavy["session"], generation=heavy["generation"], shut=shut["session"])
            setting = Path(w.directory) / "state" / "lico" / "memory.json"
            setting.write_text('{"warn_mb": 40, "limit_mb": 60}')
            setting.chmod(0o600)

        with ProductWindow(host_binary=LICO, host_args=[*c_args, "--log-dir", str(root / "logs")], env_extra={"LANG": "C.UTF-8"}, before_window=setup) as w:
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            wait_for(lambda: (x := w.ui()) and x["sidebar"]["shown"] is True and x)
            conn = Conn(w.socket)
            if mib:
                begin(conn, made["heavy"], made["generation"], f"hold:{mib}:0:0")
                wait_for(lambda: (m := status_of(conn, made["heavy"]).get("memory")) and m.get("max_rss_kb", 0) >= (mib + 20) * 1024 * 0.95 and m)
            w.click(*_centre(w.ui()["sidebar"]["chats_tab_rect"]))
            check(w, made)


def card_of(w, sid, memory=None):
    """The card of the chat that is open as `sid`, once it says `memory` (any level when none is asked for)."""
    def find():
        s = w.ui()["sidebar"]
        card = next((e for e in s.get("chats_entries", []) if e["open_session"] == sid), None)
        return card if card and s["chats_loading"] is False and (memory is None or card["memory"] == memory) else None
    return wait_for(find, timeout=40)


def test_an_open_chat_is_a_green_disc_a_closed_one_a_ring_and_the_card_has_a_picture_a_time_and_no_word_of_state():
    def check(w, made):
        card = card_of(w, made["heavy"], "ok")
        assert (card["state"], card["icon"], card["memory"]) == ("open", "claude", "ok"), card
        assert re.fullmatch(r"now|[0-4]m", card["age"]) and card["age_class"] == "fresh", card
        gone = card_of(w, made["shut"])
        assert (gone["state"], gone["memory"]) == ("closed", None), gone
        # the parts do not overlap: the picture is left of the text, the title stops before the state's picture, and the time is the last
        r, ic, ti, tm, gl = (card[k] for k in ("rect", "icon_rect", "title_rect", "time_rect", "glyph_rect"))
        assert ic[2] <= ti[0] and ti[2] <= gl[0] and gl[2] <= tm[0] and ti[1] == tm[1] and r[3] - r[1] < 1.5 * (ti[3] - ti[1]), card
        assert all(r[0] <= p[0] and p[2] <= r[2] and r[1] <= p[1] and p[3] <= r[3] for p in (ic, ti, tm, gl)), card
        # a click on a card still switches to its open tab and says nothing about words that are gone
        text = " ".join(str(v) for v in (card["title_shown"], card["age"]))
        assert not re.search(r"\[(open|closed|ended|elsewhere)\]|written|(^| )[CX]/", text), text
        shot(w, "1_green_disc_and_ring.png")
        # the card is one line; what was said last in it is in the box beside the title (M33-P39, the owner's words of 2026-12-28)
        for language, you in (("en", "You: "), ("ko", "나: ")):
            assert Conn(w.socket).call(op="settings.set", language=language)["ok"] == 1
            w.move(*_centre(w.ui()["sidebar"]["chats_tab_rect"]))
            w.move(*_centre(card_of(w, made["shut"])["title_rect"]))
            tip = wait_for(lambda: (t := w.ui()["tip"]) and any(line == you + "initial turn" for line in t["lines"]) and t)   # (the language comes with the next status)
            assert any(line.startswith("Claude: ") for line in tip["lines"]) and tip["rect"][0] >= card["rect"][2], tip
            shot(w, f"1_said_last_{language}.png")
    run(0, check)


def test_the_disc_turns_orange_from_the_warning_level_and_the_hint_row_says_how_much_it_holds():
    def check(w, made):
        card = card_of(w, made["heavy"], "orange")
        assert (card["state"], card["memory"]) == ("open", "orange"), card
        w.move(*_centre(card["rect"]))
        hint = wait_for(lambda: (h := w.ui()["hint"]) and "memory high" in h and h)
        assert re.search(r"open, \d+ MiB, memory high", hint) and "proj-card" in hint, hint
        shot(w, "2_orange_disc.png")
    run(22, check)


def test_the_disc_turns_red_from_the_limit_and_the_card_follows_the_tab_list_not_a_second_reading():
    def check(w, made):
        card = card_of(w, made["heavy"], "red")
        assert (card["state"], card["memory"]) == ("open", "red"), card
        tab = wait_for(lambda: next((t for t in w.ui()["tabs"]["items"] if t["session"] == made["heavy"]), None))
        w.move(*_centre(card["rect"]))
        hint = wait_for(lambda: (h := w.ui()["hint"]) and "over the limit" in h and h)
        assert "memory over the limit" in hint, hint
        assert tab, "the tab of the same session is in the tab list"
        shot(w, "3_red_disc.png")
        # the disc and the square both say the memory and the context, in a box beside the card (M33-P37, the owner's words of 2026-12-28)
        for part in ("glyph_rect", "context_rect"):
            if not card[part][2]:
                continue                                                                 # the square is drawn once the program said how much it holds
            w.move(*_centre(card[part]))
            tip = wait_for(lambda: (t := w.ui()["tip"]) and t["rect"] and t)
            assert re.fullmatch(r"Memory \d+ MiB, \d+ processes", tip["lines"][0]) and re.search(r"Largest process \d+ MiB, over your limit of 60 MiB", tip["lines"][1]) and tip["lines"][-1].startswith("Context "), tip
            assert tip["rect"][0] >= card["rect"][2], (tip, card["rect"])
            shot(w, f"4_box_{part}.png")
        w.move(*_centre(next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "words")["rect"]))
        tip = wait_for(lambda: (t := w.ui()["tip"]) and t["lines"][:1] == ["Search words"] and t)
        assert tip["lines"][1] == "Find what was said in any conversation", tip
        shot(w, "5_box_of_an_icon.png")
        assert Conn(w.socket).call(op="settings.set", language="ko")["ok"] == 1
        w.move(*_centre(card["glyph_rect"]))
        tip = wait_for(lambda: (t := w.ui()["tip"]) and t["lines"][:1] and "메모리" in t["lines"][0] and t)
        assert "컨텍스트" in tip["lines"][-1], tip
        shot(w, "6_box_in_korean.png")
    run(45, check)


# ---- the archive (M31-P07o, the owner's words of 2026-12-25): the right button on a card puts the conversation away; a click on it then opens it to be read, starts no program and does not make it
# the newest; nothing can be sent to it; and the same menu takes it out again

OLD, SAID = "c1111111-aaaa-4bbb-8ccc-000000000001", "the reply that was given long ago"


def shown_card(w, session: str) -> dict:
    """The card of a conversation, once the list that is shown has it."""
    return wait_for(lambda: next((c for c in w.ui()["sidebar"]["chats_entries"] if session in (c["provider_session"], c["open_session"])), None))


def pick_line(w, session: str, line: str) -> None:
    w.click(*_centre(shown_card(w, session)["rect"]), button=3)
    items = wait_for(lambda: (m := w.ui()["chatmenu"])["open"] and m["items"][0]["rect"] and m["items"])
    w.click(*_centre(next(i for i in items if i["label"].startswith(line))["rect"]))


def test_a_chat_is_put_away_from_its_card_opened_only_to_be_read_and_taken_out_again():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        args, _received = claude_args(root)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        made: dict[str, str] = {}
        spoken = int(time.time()) - 3 * 86400

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            acc = account(conn, "Work", "claude")
            made["record"] = _seed_claude_jsonl(Path(w.directory) / "state" / "lico" / "accounts" / acc / "claude", "p", OLD, str(proj), "An old question", SAID, spoken)
            made["here"], gen = new_claude(conn, account=acc, mode="auto", name="here", cwd=str(proj))
            assert conn.call(op="input", session=made["here"], generation=gen, request_id="q1", text="a word")["ok"] == 1
            wait_for(lambda: status_of(conn, made["here"]).get("activity") == "idle" and "[turn completed]" in _log_of(root / "logs", made["here"]))

        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(root / "logs")], before_window=setup) as w:
            conn = Conn(w.socket)
            w.proc.stdin.write("load\n")
            w.proc.stdin.flush()
            w.click(*wait_for(lambda: (r := w.ui()["sidebar"].get("chats_tab_rect")) and _centre(r)))
            assert shown_card(w, OLD)["age"] == "3d" and not shown_card(w, OLD)["archived"]

            # a conversation of no tab: put away, and a click shows what was said and starts nothing
            pick_line(w, OLD, "Archive (read only)")
            card = wait_for(lambda: (c := shown_card(w, OLD))["archived"] and c)
            day = time.strftime("%m-%d" if time.localtime(spoken).tm_year == time.localtime().tm_year else "%Y-%m", time.localtime(spoken))
            assert card["age"] == day, (card["age"], day)                       # the day it was last spoken in: an age would grow (M31-P07w)
            with open(made["record"], "a") as f:                                        # what the program writes for itself when it starts and ends
                f.write('{"type":"cost-state","totalCostUSD":1}\n')
            assert next(i for i in conn.call(op="session.chats", all=True)["items"] if i["provider_session"] == OLD)["updated_at"] == spoken
            shot(w, "archived_card.png")
            w.click(*_centre(card["rect"]))
            u = wait_for(lambda: (x := w.ui()) and any(SAID in row for row in x["screen"]) and x)
            sid = u["selected"]
            entry = status_of(conn, sid)
            assert entry["state"] == "disconnected" and entry["archived"] is True, entry
            assert wait_for(lambda: "읽기 전용 (보관됨)" in w.ui()["header"])
            shot(w, "archived_open.png")
            w.key("h", "i", "Return")
            assert w.ui()["editor"]["text"] == "" and status_of(conn, sid)["state"] == "disconnected"
            assert conn.call(op="input", session=sid, generation=entry["generation"], request_id="r1", text="hi")["error"] == "session_disconnected"
            assert conn.call(op="session.resume", session=sid, generation=entry["generation"])["error"] == "archived"
            assert conn.call(op="session.create", kind="claude", mode="auto", cwd=str(proj), resume_id=OLD, account=entry["account"])["error"] == "archived"
            assert shown_card(w, OLD)["age"] == day, "looking at it does not make it new"

            # a conversation whose program runs: the line says that it ends, and its tab goes
            pick_line(w, made["here"], "Archive (ends its program)")
            wait_for(lambda: status_of(conn, made["here"]).get("archived") and status_of(conn, made["here"])["state"] == "disconnected")
            w.click(*_centre(wait_for(lambda: (c := shown_card(w, made["here"]))["archived"] and c)["rect"]))
            wait_for(lambda: w.ui()["selected"] == made["here"])
            assert status_of(conn, made["here"])["state"] == "disconnected", "a click by mistake starts nothing"

            # taken out: a click goes on with it as before
            pick_line(w, made["here"], "Take out")
            wait_for(lambda: not shown_card(w, made["here"])["archived"] or None)
            w.click(*_centre(shown_card(w, made["here"])["rect"]))
            wait_for(lambda: status_of(conn, made["here"])["state"] == "running")
            assert "archived" not in status_of(conn, made["here"])

            listed = conn.call(op="session.chats", all=True, query="archived")
            assert [i["provider_session"] for i in listed["items"]] == [OLD], listed
            said = conn.call(op="session.archive", provider="claude", provider_session=OLD, archived=True)                # again: nothing changes
            assert said["ok"] == 1 and v1.validate_response("session.archive", said) == [], said
            assert conn.call(op="session.archive", provider="claude", provider_session="../x", archived=True)["ok"] == 0
