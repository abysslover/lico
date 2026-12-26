"""M25-P26 (the owner's report of 2026-11-28): the window scrolls by what it shows. An answer is one folded row (`▸ the first words  / 16 lines`), and a step of the wheel or a page key moves the
screen by whole rows of that, so the rows that were in sight stay, a block is never cut short, the screen never goes blank below the last line, and the page above is read from the program's own
store before it is needed. The store is made with the real SQLite library, the program is the simulator, and what the window shows is read from its own state dump (`screen`), not from the pixels."""

import json
import os
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import Client, Xvfb, private_dir

from tests import agy_store_db as db
from tests.test_agy_resume import CONVERSATION, EARLIER, opened as resumes
from tests.test_agy_session import agy_host, folder_in, simulator_args
from tests.test_agy_store_resume import put_store
from tests.adapter_helpers import usual_umask, wait_for
from tests.domain_helpers import program_args
from tests.gui_helpers import click, last_in, start_client, ui, xdo

FOLDED = "▸"
ANSWER_LINES = 16


def long_turns(count):
    """`count` questions, each answered with 16 lines: the answer is one folded row in the window."""
    rows, idx, now = [], 0, 1_764_000_000
    for n in range(count):
        rows.append((idx, db.USER, db.payload(db.USER, now, text=f"question {n}")))
        idx += 1
        rows.append((idx, db.AGENT, db.payload(db.AGENT, now + 1, text="\n".join(f"answer {n} line {j}" for j in range(ANSWER_LINES)))))
        idx += 1
        now += 10
    return rows


def open_long(directory, count):
    folder = folder_in(directory)
    put_store(directory, long_turns(count))
    Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: EARLIER}), encoding="utf-8")
    host, log, received = agy_host(directory)
    assert Conn(host.socket).call(op="settings.set", fold_answers=True)["ok"] == 1
    made = Conn(host.socket).call(op="session.create", kind="agy", cwd=str(folder), resume_id=CONVERSATION)
    assert made["ok"] == 1, made
    wait_for(lambda: resumes(received) == [("session/resume", CONVERSATION)])
    return host, made["session"]


def settled(client, sid, until=lambda s: True, timeout=20.0):
    """The state once the window holds lines, is not waiting for a page and satisfies `until`."""
    end = time.monotonic() + timeout
    while True:
        state = ui(client, lambda u: u["lines_buffered"] > 0)
        if not state["history_pending"] and until(state):
            return state
        assert time.monotonic() < end, (state["scroll"], state["fill"], state["unfilled"], state["history_requests"], state["screen"][-4:])
        time.sleep(0.1)


def bottom_shifted(paged, moved, k, want=30, least=20):
    """Whether the bottom of `paged` is the rows of `moved` that lie `k` rows higher, compared over `want` rows. The lines of the page above may have arrived in front of `paged` while `moved` holds only what had
    arrived when it was read (on a loaded machine one page of it: 54 rows, where a page key moves 27 and `want` + 27 rows are needed), so the comparison is over the rows `moved` has above the shift, at least
    `least` of them: what is compared is still the rows that stayed in sight, never fewer than `least`."""
    rows = min(want, len(moved) - k)
    return rows >= least and paged[-rows:] == moved[-rows - k:-k]


def test_wheel_and_page_keys_move_by_rows_as_shown_keep_what_is_in_sight_and_the_screen_stays_full():
    with private_dir() as directory:
        xvfb = Xvfb()
        host = client = None
        try:
            host, sid = open_long(directory, 40)
            client = start_client(host, xvfb.display)
            client.send(f"show {sid}")
            client.expect("state", "subscribed")
            state = settled(client, sid, lambda s: not s["unfilled"] and s["scroll"] == 0)
            rows_avail, _cols = state["fill"]
            assert rows_avail >= 10, state["fill"]
            before = state["screen"]
            assert before[-1].startswith(FOLDED) and before[-1].endswith(f"/ {ANSWER_LINES} lines"), before[-3:]   # the last answer is one folded row
            assert state["unfilled"] is False and state["history_requests"] >= 1 and state["first_seq"] < 0, ("the tail is 24 rows and the screen is taller: the page above was read at once, from the store", state["history_requests"], state["first_seq"])
            assert len(before) >= rows_avail, (len(before), rows_avail)

            # one notch of the wheel (the X rig delivers it as two events, 3 rows each): whole rows as shown, the rows above them are where they were, no block cut short
            click(xvfb.display, 600, 300, 4, repeat=1)
            moved = settled(client, sid, lambda s: s["scroll"] > 0)["screen"]
            taken = [k for k in range(1, 13) if moved[-40:] == before[-40 - k:-k]]
            assert taken and taken[0] % 3 == 0, ("whole steps of three rows, the rows above them unchanged", taken, before[-7:], moved[-5:])
            assert all(row.endswith(f"/ {ANSWER_LINES} lines") for row in moved if row.startswith(FOLDED)), "no folded block was cut short"

            # a page key: a screen less one row at most, never past the point where the screen is still full
            xdo(xvfb.display, "key", "Prior")
            paged = settled(client, sid, lambda s: s["screen"][-30:] != moved[-30:])["screen"]
            dropped = [k for k in range(1, rows_avail) if bottom_shifted(paged, moved, k)]
            assert dropped, ("the rows in sight stay, only fewer at the bottom", len(moved), len(paged), rows_avail, paged[-2:], moved[-4:])

            # page keys up through the store to the first saying: the screen is full at every stop (never blank rows below the last line), and at the top it is the first question and what follows
            for _ in range(60):
                state = settled(client, sid)
                if state["screen"][0] == ">> question 0" and len(state["screen"]) == state["fill"][0]:       # (while older words are shown a line says so and takes one row)
                    break
                assert not state["unfilled"], ("a screen with blank rows while the person was looking up", state["fill"], len(state["screen"]), state["first_seq"])
                before_press = state["screen"][-30:]
                xdo(xvfb.display, "key", "Prior")
                settled(client, sid, lambda s: s["screen"][-30:] != before_press)
            else:
                raise AssertionError(("never reached the first saying", state["scroll"], state["first_seq"], state["history_requests"], state["screen"][:2], len(state["screen"])))
            top = settled(client, sid)
            rows_avail = top["fill"][0]                                                              # the rows while older words are shown
            assert top["history_requests"] >= 3 and top["first_seq"] < 0, (top["history_requests"], top["first_seq"])   # the page above the tail, and the next, read from the store
            asked = top["history_requests"]
            xdo(xvfb.display, "key", "Prior")
            time.sleep(0.6)
            again = settled(client, sid)
            assert (again["screen"], again["history_requests"]) == (top["screen"], asked), "one more page key at the very top moves nothing and asks nothing"

            # and back down: a page key brings the rows below, the rows that were in sight stay; End is the bottom again
            xdo(xvfb.display, "key", "Next")
            down = settled(client, sid, lambda s: len(s["screen"]) > rows_avail)["screen"]
            assert down[:rows_avail] == top["screen"] and len(down) == rows_avail + rows_avail - 1, (len(down), rows_avail)
            xdo(xvfb.display, "key", "End")
            end = settled(client, sid, lambda s: s["scroll"] == 0)
            assert end["screen"][-1] == before[-1], (end["screen"][-1], before[-1])

            # shown again, only the tail comes and the screen is filled again from the store (what was asked for the last view is not held against the new one)
            client.send(f"show {sid}")
            client.expect("state", "subscribed")
            again = settled(client, sid, lambda s: s["first_seq"] is not None and s["first_seq"] < 0 and not s["unfilled"] and s["scroll"] == 0)
            assert len(again["screen"]) >= rows_avail and again["screen"][-1] == before[-1], (len(again["screen"]), rows_avail)
        finally:
            if client and client.proc.poll() is None:
                client.kill()
            if host:
                host.stop()
            xvfb.stop()


def test_a_conversation_at_work_is_opened_with_its_last_sayings_the_box_at_the_bottom_and_a_bar_that_can_be_dragged():
    """M31-P07n (the owner's words and picture of 2026-12-25): a session that had worked for long was opened with nothing but the line that it works, and the box stood right under that line."""
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory), before_window=last_in(lambda w: Path(w.directory))) as w:
            conn, work = Conn(w.socket), str(Path(w.directory))
            made = [conn.call(op="session.create", kind="claude", cwd=work, name=name) for name in ("short", "long")]
            short, long = (m["session"] for m in made)

            def tell(m, text, n):
                assert conn.call(op="input", session=m["session"], generation=m["generation"], request_id=f"r{n}", text=text)["ok"] == 1

            idle = lambda sid: next(s for s in conn.call(op="status")["sessions"] if s["session"] == sid).get("activity") == "idle"
            tell(made[0], "say:" + json.dumps(["just one answer"]), 0)
            for n in range(1, 4):
                tell(made[1], "say:" + json.dumps([f"earlier answer {n}.{k}" for k in range(20)]), n)
                wait_for(lambda: idle(long))
            for n in range(4, 7):
                tell(made[1], "steps:300", n)     # what the tools did: about 1,800 lines the chat does not show
                wait_for(lambda: idle(long))
            tell(made[1], "quiet:600", 7)

            box = lambda: w.ui()["editor"]["rect"]
            w.click(*w.tab_body(short))
            u = wait_for(lambda: (u := w.ui())["selected"] == short and "just one answer" in u["shown_lines"] and u)
            at = box()
            assert at[1] > u["layout"]["window_size"][1] * 0.8 and u["chat_bar"]["track"] is None, (at, u["chat_bar"], "a short conversation has the box at the bottom as well, and no bar")
            if os.environ.get("LICO_M25_SCREENS"):
                w.png(Path(os.environ["LICO_M25_SCREENS"]) / "chat_1_short.png")

            w.click(*w.tab_body(long))
            u = wait_for(lambda: (u := w.ui())["selected"] == long and not u["unfilled"] and not u["history_pending"] and u)
            assert "earlier answer 3.19" in u["screen"] and len(u["screen"]) >= u["fill"][0] - 1, u["screen"][-5:]
            assert box() == at, "the box is where it was"
            bar = u["chat_bar"]
            assert bar["track"] and bar["thumb"][3] >= bar["track"][3] - 2, bar
            if os.environ.get("LICO_M25_SCREENS"):
                w.png(Path(os.environ["LICO_M25_SCREENS"]) / "chat_2_long.png")

            x = (bar["track"][0] + bar["track"][2]) / 2
            w.click(x, bar["track"][1] + 2)
            wait_for(lambda: (u := w.ui())["screen"][0].startswith(">> say:") and "earlier answer 3.19" not in u["screen"] and not u["history_pending"])     # the first saying, which had not been read when the bar was pressed
            assert box() == at, "the lines moved and the box did not"
            w.key(*"hello")
            assert wait_for(lambda: w.ui()["input"] == "hello") and w.ui()["scroll"] > 0, "a word can be written wherever the person looks"
            if os.environ.get("LICO_M25_SCREENS"):
                w.png(Path(os.environ["LICO_M25_SCREENS"]) / "chat_3_up.png")


def put_helpers(directory, members, subs):
    """The files the real program keeps of its helpers (their shape as agy 1.6.4 wrote it): `members` is name -> (conversation, wake_mode), `subs` is conversation -> (role, store rows)."""
    kept = Path(directory) / "home" / ".gemini" / "antigravity-cli" / "brain" / CONVERSATION / ".system_generated"
    (kept / "swarm").mkdir(parents=True, exist_ok=True)
    (kept / "subagents").mkdir(exist_ok=True)
    one = lambda conversation, role, wake: {"conversation_id": conversation, "role": role, "phase": "RUNNING", "wake_mode": wake, "killed": False}
    listed = {"coordinator": one(CONVERSATION, "coordinator", "working"), **{name: one(c, "worker", wake) for name, (c, wake) in members.items()}}
    (kept / "swarm" / "members.json").write_text(json.dumps({"members": listed}), encoding="utf-8")
    (kept / "swarm" / "board.jsonl").write_text("".join(json.dumps({"seq": n, "agent": "coordinator", "kind": "brief", "text": f"@{name} the work of {name}"}) + "\n" for n, name in enumerate(members, 1)), encoding="utf-8")
    for conversation, _wake in members.values():
        put_store(directory, long_turns(1), conversation=conversation)
    for conversation, (role, rows) in subs.items():
        put_store(directory, rows, conversation=conversation)
        (kept / "subagents" / f"{conversation}.json").write_text(json.dumps({"conversationId": conversation, "subagentDescriptor": {"typeName": "self", "role": role}, "state": "SUBAGENT_STATE_ALIVE"}), encoding="utf-8")


def test_the_sub_agents_and_the_swarm_of_a_conversation_are_told_under_it_and_listed_with_a_click():
    """M31-P07z: the program tells nothing of its helpers over its connection; the host reads the files it keeps of them, and the window says how many work and lists them."""
    working = long_turns(1) + [(2, db.TOOL, db.payload(db.TOOL, 1_764_000_100), 2)]
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=simulator_args(Path(directory) / "agy_received.txt"), before_window=last_in(lambda w: Path(w.directory)), env_extra={"LICO_FOLLOW_EVERY_MS": "250"}) as w:
            home, conn = Path(w.directory), Conn(w.socket)
            put_store(home, long_turns(2))
            Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: EARLIER}), encoding="utf-8")
            put_helpers(home, {"left-over": ("l-1", "working")}, {})                     # of an earlier start of the program
            for name in home.glob("home/.gemini/antigravity-cli/conversations/l-1.db"):
                os.utime(name, (1_764_000_000, 1_764_000_000))
            made = conn.call(op="session.create", kind="agy", cwd=str(home), resume_id=CONVERSATION)
            assert made["ok"] == 1, made
            sid = made["session"]
            told = lambda: next(s for s in conn.call(op="status")["sessions"] if s["session"] == sid)
            wait_for(lambda: resumes(Path(directory) / "agy_received.txt") == [("session/resume", CONVERSATION)])
            time.sleep(0.8)                                                                       # three looks of the host
            assert "helpers" not in told() and "background" not in told(), told()

            put_helpers(home, {"busy": ("b-1", "working"), "waiter": ("w-1", "mentions")}, {"s-1": ("Code Reader", working), "s-2": ("Quick Look", long_turns(1))})
            row = wait_for(lambda: (r := told()).get("background") == 2 and len(r["helpers"]) == 4 and r)
            assert {(h["name"], h["state"]) for h in row["helpers"]} == {("busy", "works"), ("Code Reader", "works"), ("waiter", "waits"), ("Quick Look", "done")}, row["helpers"]
            assert next(h["text"] for h in row["helpers"] if h["name"] == "busy") == "the work of busy"

            w.click(*w.tab_body(sid))
            u = wait_for(lambda: (u := w.ui())["selected"] == sid and u["helpers"]["button"] and u)
            assert u["activity_line"] == "2 helpers at work, 1 waits" and u["helpers"]["rows"] == [], (u["activity_line"], u["helpers"])
            middle = lambda r: ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
            w.click(*middle(u["helpers"]["button"]))
            u = wait_for(lambda: (u := w.ui())["helpers"]["open"] and u["helpers"]["rect"] and u)
            assert len(u["helpers"]["rows"]) == 4 and all("at work" in r for r in u["helpers"]["rows"][:2]), u["helpers"]
            if os.environ.get("LICO_M25_SCREENS"):
                w.png(Path(os.environ["LICO_M25_SCREENS"]) / "helpers.png")
            xdo(w.xvfb.display, "key", "Escape")
            wait_for(lambda: not w.ui()["helpers"]["open"])

            put_helpers(home, {}, {"s-1": ("Code Reader", long_turns(1))})                     # the swarm has ended and the last one has answered
            wait_for(lambda: "background" not in told())
            wait_for(lambda: w.ui()["activity_line"] == "")
