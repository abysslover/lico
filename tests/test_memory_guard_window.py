"""The marks of a session in the window: memory (M19-P01), which is information, and context (M31-P07v), which asks. A simulator session holds a known amount in its agent, or says how many tokens its
conversation holds; over the person's limit of 300,000 the square is red and a question comes over the conversation. Pictures go to LICO_M19_SCREENS when it is set."""
import json
import os
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir

from tests.test_activity import begin
from tests.adapter_helpers import new_claude, status_of
from tests.adapter_helpers import wait_for
from tests.adapter_helpers import claude_args

SCREENS = Path(os.environ["LICO_M19_SCREENS"]) if os.environ.get("LICO_M19_SCREENS") else None


def shot(w, name):
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        w.png(SCREENS / name)


RECEIVED = []     # the file of the last session's simulator: `<file>.end` ends the turn `stall`


def run(mib, check, auto_close=False, stall_s=None, env_extra=None, own_settings=None, goes_on=False):
    with private_dir() as directory:
        args, received = claude_args(directory)
        RECEIVED[:] = [received]
        made = {}
        if own_settings is not None:                              # the person's own settings of Claude Code, in a home that is the test's
            (Path(directory) / "claude-home").mkdir(mode=0o700)
            (Path(directory) / "claude-home" / "settings.json").write_text(json.dumps(own_settings))
            env_extra = {**(env_extra or {}), "CLAUDE_CONFIG_DIR": str(Path(directory) / "claude-home")}

        def session(w):
            made["sid"], made["generation"] = new_claude(Conn(w.socket), name="heavy")
            if not goes_on:                                       # the question is for a conversation that does not go on by itself (M33-P17)
                assert Conn(w.socket).call(op="settings.set", goes_on=False)["ok"] == 1
            # the owner's file `memory.json` in the state folder, owner-only: small limits, so that the tests hold little memory (the defaults 400 and 500 MB are the unit tests')
            setting = Path(w.directory) / "state" / "lico" / "memory.json"
            setting.write_text('{"warn_mb": 40, "limit_mb": 60' + (', "auto_close": true' if auto_close else "") + (f', "stall_s": {stall_s}' if stall_s else "") + "}")
            setting.chmod(0o600)

        looks = {"LICO_MEMORY_EVERY_MS": "500"}   # the host looks at the memory twice a second here, not every three seconds (the knob only ever shortens)
        with ProductWindow(host_binary=LICO, host_args=args, before_window=session, env_extra={**looks, **(env_extra or {})}) as w:
            conn, sid, generation = Conn(w.socket), made["sid"], made["generation"]
            if not mib:                                       # the context is what is looked at, not the memory
                return check(w, conn, sid, None)
            begin(conn, sid, generation, f"hold:{mib}:0:0")
            if auto_close:
                # with the short quiet time the guard may close the session before a poll here has seen the red figure (the host looks every three seconds, the guard acts at the next look at the status): the check waits for the resume itself, from the generation the session started with
                figure = {"started_generation": generation}
            else:
                figure = wait_for(lambda: (m := status_of(conn, sid).get("memory")) and m.get("max_rss_kb", 0) >= (mib + 20) * 1024 * 0.95 and m, timeout=30)
            check(w, conn, sid, figure)


def centre(r):
    return (r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0


def tab_rect(w, sid):
    return w.tab(sid)["rect"]


def window_sees(w, mb):
    """The window has read a status that carries the session's figure (the line under the list sums the sessions): a click before that finds the old figure and asks nothing."""
    wait_for(lambda: "sessions " in w.ui()["memory"]["total"] and int(w.ui()["memory"]["total"].split("sessions ")[1].split("M")[0].split(".")[0]) >= mb, timeout=30)


def settle(w):
    """The window redraws after the model changed: let the picture catch up, but only when a picture is to be taken (nothing a test asserts waits for it)."""
    if SCREENS:
        import time
        time.sleep(1.2)


def test_much_memory_colours_the_round_mark_and_asks_nothing_and_a_close_by_the_guard_is_its_own():
    """Memory is information (the owner's words of 2026-12-26): a session that holds much of it does so for its work, and nothing is asked."""
    def check(w, conn, sid, figure):
        import time
        assert figure["max_rss_kb"] >= 60 * 1024, figure
        status = conn.call(op="status")
        assert status["memory_limits"] == {"warn_mb": 40, "limit_mb": 60, "stall_s": 3}, "the host sends the owner's limits, and the stall time, in every status reply"
        assert status["context_limits"] == {"warn": 240000, "limit": 300000}
        window_sees(w, 60)
        w.click(*centre(tab_rect(w, sid)))
        wait_for(lambda: w.ui()["selected"] == sid)
        time.sleep(0.8)
        assert w.ui()["panel"] is None, "a red memory mark asks nothing"
        settle(w)
        shot(w, "1_red_memory_asks_nothing.png")
        # the guard's own close records who closed it and a resume clears it
        reply = conn.call(op="session.close", session=sid, generation=status_of(conn, sid)["generation"], by="guard")
        assert reply["ok"] == 1 and status_of(conn, sid)["closed_by"] == "guard", reply
        reply = conn.call(op="session.resume", session=sid, generation=reply["generation"])
        assert reply["ok"] == 1 and "closed_by" not in status_of(conn, sid), reply
    run(70, check, stall_s=3)


def line_of(w, words):
    """The place of the line of the question that holds `words`, once the question is painted: the window says what it asks a frame before it has drawn it."""
    body = w.ui()["panel"]["body"]
    at = next(i for i, text in enumerate(body) if words in text)
    return centre(wait_for(lambda: next((line["rect"] for line in w.ui()["panel"]["over_chat"] if line["line"] == at), None)))


def fill(conn, sid, tokens, rid):
    """A turn after which the conversation holds `tokens` of a window of 1.05M (the simulator says it as the program does)."""
    begin(conn, sid, status_of(conn, sid)["generation"], f"tokens:{tokens}:10:0:1050000", rid=rid)
    wait_for(lambda: (status_of(conn, sid).get("context") or {}).get("used") == tokens)


def asked(w):
    return wait_for(lambda: (p := w.ui()["panel"]) and p["title"] == "Reset session" and p, timeout=30)


def card_of(w, sid, level):
    """The card of the session in the Chats tab, once its square says `level`."""
    return wait_for(lambda: next((c for c in w.ui()["sidebar"].get("chats_entries", []) if c["open_session"] == sid and c["context"] == level), None), timeout=30)


def card_after_chats(w, sid):
    """The card of the session, with the Chats tab in front."""
    w.click(*centre(w.ui()["sidebar"]["chats_tab_rect"]))
    return card_of(w, sid, "red")


def test_a_conversation_over_the_persons_limit_has_a_red_square_and_asks_what_to_do_once():
    """The case the owner showed: 301k of a window of 1.05M are 29 percent, and over the limit of 300k."""
    def check(w, conn, sid, _):
        import time
        w.click(*centre(tab_rect(w, sid)))
        wait_for(lambda: w.ui()["selected"] == sid)
        w.click(*centre(w.ui()["sidebar"]["chats_tab_rect"]))
        fill(conn, sid, 250000, "f1")
        square = card_of(w, sid, "orange")
        assert square["memory"] == "ok" and square["context_rect"][2] <= square["glyph_rect"][0] and square["folder_rect"][2] <= square["context_rect"][0], square
        assert w.ui()["panel"] is None, "near the limit asks nothing"
        fill(conn, sid, 301000, "f2")
        text = str(asked(w))                                  # it comes by itself for the session in front
        assert "This conversation holds 301k tokens; your limit is 300k." in text, text
        for line in ("C  Compact", "E  Exit and Continue   (recommended)", "X  Exit", "N  Not now"):
            assert line in text, text
        assert any("token usage reported" in row for row in w.ui()["screen"]), "the conversation stays in sight behind the question"
        wait_for(lambda: (t := w.ui()["telemetry"]) and (t["context_text"], t["context_level"]) == ("Ctx:29% (301k/1.05M)", "critical"), timeout=30)
        settle(w)
        shot(w, "2_context_question.png")
        w.key("n")
        wait_for(lambda: w.ui()["panel"] is None, timeout=30)
        card = card_of(w, sid, "red")
        time.sleep(1.2)
        assert w.ui()["panel"] is None, "once each time it goes over"
        settle(w)
        shot(w, "3_red_square.png")
        w.click(*centre(card["context_rect"]))                # the square asks again whenever the person wants
        asked(w)
        w.key("c")
        wait_for(lambda: any(row.startswith("[compacted]") for row in w.ui()["screen"]), timeout=30)
        assert status_of(conn, sid)["context"]["used"] == 9000 and status_of(conn, sid)["generation"] == 1, "nothing was ended"
        card_of(w, sid, "ok")
    run(0, check)


def test_a_compaction_asked_for_during_a_turn_is_said_to_wait_and_nothing_is_asked_again_until_it_is_done():
    """M31-P07x, the owner's words of 2026-12-26: `/compact` went in, was not carried out, and the question came again and again."""
    def check(w, conn, sid, _):
        import time
        w.click(*centre(tab_rect(w, sid)))
        wait_for(lambda: w.ui()["selected"] == sid)
        fill(conn, sid, 301000, "f1")
        asked(w)
        w.key("n")
        generation = status_of(conn, sid)["generation"]
        begin(conn, sid, generation, "stall", rid="t1")
        wait_for(lambda: status_of(conn, sid)["activity"] == "working")
        w.click(*centre(card_after_chats(w, sid)["context_rect"]))
        asked(w)
        w.key("c")
        wait_for(lambda: status_of(conn, sid).get("compaction") == "waits")
        wait_for(lambda: "compacts after this turn" in w.ui()["telemetry"]["status_text"], timeout=30)
        time.sleep(2.2)
        assert w.ui()["panel"] is None, "it was asked for: nothing is asked again while it waits"
        w.click(*centre(card_after_chats(w, sid)["context_rect"]))
        text = str(asked(w))
        assert "It is compacted when this turn ends: you asked for it." in text and "C  Compact" not in text, text
        w.key("n")
        Path(f"{RECEIVED[0]}.end").touch()
        wait_for(lambda: (s := status_of(conn, sid))["context"]["used"] == 9000 and "compaction" not in s, timeout=30)
        assert status_of(conn, sid)["generation"] == generation
        time.sleep(1.2)
        assert w.ui()["panel"] is None
    run(0, check)


def test_a_program_that_compacts_by_itself_says_where_and_nothing_is_asked():
    def check(w, conn, sid, _):
        import time
        w.click(*centre(tab_rect(w, sid)))
        wait_for(lambda: w.ui()["selected"] == sid)
        w.click(*centre(w.ui()["sidebar"]["chats_tab_rect"]))
        fill(conn, sid, 230000, "f1")
        wait_for(lambda: status_of(conn, sid)["context"].get("compacts_at") == 267000)
        card_of(w, sid, "orange")
        wait_for(lambda: "compacts itself at 267k" in w.ui()["telemetry"]["context_text"], timeout=30)
        fill(conn, sid, 301000, "f2")
        card_of(w, sid, "red")
        time.sleep(1.2)
        assert w.ui()["panel"] is None, "the program makes it shorter with its next turn: there is nothing to decide"
        settle(w)
        shot(w, "6_compacts_itself.png")
    run(0, check, own_settings={"autoCompactEnabled": True, "autoCompactWindow": 300000})


def test_exit_and_continue_goes_on_in_an_empty_context_and_exit_ends_the_session_and_keeps_the_conversation():
    def check(w, conn, sid, _):
        w.click(*centre(tab_rect(w, sid)))
        wait_for(lambda: w.ui()["selected"] == sid)
        fill(conn, sid, 301000, "f1")
        asked(w)
        before = status_of(conn, sid)
        w.click(*line_of(w, "The program starts again with an empty context"))     # the line under the choice is part of it
        wait_for(lambda: w.ui()["panel"] is None, timeout=30)
        after = wait_for(lambda: (s := status_of(conn, sid)) and s["state"] == "running" and s["generation"] > before["generation"] and s, timeout=30)
        assert after["name"] == before["name"] and (after.get("context") or {}).get("used", 0) != 301000, after
        wait_for(lambda: any(row.startswith("[new context]") for row in w.ui()["screen"]), timeout=30)
        settle(w)
        shot(w, "4_after_exit_and_continue.png")
        fill(conn, sid, 350000, "f2")
        asked(w)
        w.key("x")
        wait_for(lambda: status_of(conn, sid)["state"] == "disconnected", timeout=30)
        wait_for(lambda: all(t["session"] != sid for t in w.ui()["tabs"]["items"]), timeout=30)
    run(0, check)


def test_a_conversation_near_its_limit_goes_on_by_itself_in_the_open_window_and_nothing_is_asked():
    """The owner's card 7: no compaction, and the person notices next to nothing."""
    def check(w, conn, sid, _):
        w.click(*centre(tab_rect(w, sid)))
        wait_for(lambda: w.ui()["selected"] == sid)
        before = status_of(conn, sid)["generation"]
        fill(conn, sid, 230000, "f1")
        begin(conn, sid, before, "tokens:301000:10:0:1050000", rid="f2")
        wait_for(lambda: any(row.startswith("[new context]") for row in w.ui()["screen"]), timeout=30)
        assert w.ui()["panel"] is None and any("token usage reported" in row for row in w.ui()["screen"]), "the conversation stands as it was"
        assert status_of(conn, sid)["generation"] == before + 1 and w.ui()["selected"] == sid
        settle(w)
        shot(w, "7_went_on_by_itself.png")
        w.type_text("what is next")
        w.key("Return")
        wait_for(lambda: any(row.strip() == "what is next" for row in w.ui()["screen"]), timeout=30)      # the simulator says back all it was told: the hand-over, and last the words
        wait_for(lambda: not status_of(conn, sid).get("busy"), timeout=30)
        assert w.ui()["panel"] is None and status_of(conn, sid)["state"] == "running"
    run(0, check, goes_on=True)


def test_with_the_owners_switch_on_an_idle_red_session_is_closed_and_resumed_by_the_guard_and_nothing_else_is_touched():
    def check(w, conn, sid, figure):
        first = figure["started_generation"]
        # the guard acts when something looks at the status: the polls of this test are those looks (and the window's own)
        after = wait_for(lambda: (s := status_of(conn, sid)) and s["state"] == "running" and s["generation"] > first and s.get("memory") and s["memory"]["max_rss_kb"] < 40 * 1024 and s, timeout=20)
        assert "closed_by" not in after, "resumed: nobody closed it now"
        settle(w)
        shot(w, "5_auto_closed_and_resumed.png")
    run(70, check, auto_close=True, env_extra={"LICO_GUARD_TYPING_QUIET_MS": "1000"})     # the guard leaves a session alone for 30 s after the person's last input: a second here, the test's input being its own
