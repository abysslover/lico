"""M25-P26 (stage 2): the window scrolls up in a conversation of agy that was opened from Chats, past the tail the session was opened with, into the lines of the program's own store (their
numbers are below zero), a page at a time, and stops at the first saying. The store is made with the real SQLite library; the program is the simulator. What the window holds and asked for is
read from its own state dump (`ui`, `lines`), not from the pixels."""

import time

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import Client, Xvfb, private_dir

from tests.test_agy_store_scroll import opened_session
from tests.test_first_view import click, start_client, ui, xdo
from tests.test_codex_adapter import wait_for


def test_the_wheel_takes_the_window_up_through_the_store_to_the_first_saying_with_the_times_of_those_lines_and_the_place_is_kept():
    with private_dir() as directory:
        xvfb = Xvfb()
        host = client = None
        try:
            host, log, conn, made, _ = opened_session(directory, 40)
            sid = made["session"]
            client = start_client(host, xvfb.display)
            client.send(f"show {sid}")
            client.expect("state", "subscribed")
            state = ui(client, lambda u: u["lines_buffered"] > 0 and not u["history_pending"])
            assert not state["unfilled"], "a screen that is full on opening: if the tail did not fill it, the page above was read at once (M25-P26, scrolling by rows)"
            seen_first = [state["first_seq"]]
            for _ in range(60):
                click(xvfb.display, 600, 300, 4, repeat=40)
                state = ui(client, lambda u: not u["times"]["pending"] or True)
                if state["first_seq"] < 0 and state["history_requests"] >= 2:
                    seen_first.append(state["first_seq"])
                if state["first_seq"] is not None and state["first_seq"] < 0 and state["lines_buffered"] > 0:
                    client.send("lines")
                    shown = client.expect("lines")["lines"]
                    if any(">> question 0" in str(line) for line in shown):
                        break
                time.sleep(0.05)
            else:
                raise AssertionError(("never reached the first saying", state["first_seq"], state["history_requests"]))
            assert state["history_requests"] >= 2 and state["first_seq"] < 0
            assert state["history_lines"] >= 96 and seen_first == sorted(seen_first, reverse=True), (state["history_lines"], seen_first)   # the page above, then the next, down to the first saying
            before = state["history_requests"]
            click(xvfb.display, 600, 300, 4, repeat=30)                                     # more wheel at the very top asks nothing more
            time.sleep(0.5)
            state = ui(client)
            assert state["history_requests"] == before, (before, state["history_requests"])
            times = state["times"]
            assert times["lo"] < 0 and times["first"] is not None and times["first"] > 1_764_000_000 - 1, times   # the lines of the store have their times
            assert times["approx_below"] is None or times["approx_below"] >= 0
            xdo(xvfb.display, "key", "End")
            state = ui(client, lambda u: u["scroll"] == 0)
            client.send("lines")
            assert any(">> question 39" in str(line) or "shown 39" in str(line) for line in client.expect("lines")["lines"]), "back at the bottom the live end is there again"
        finally:
            if client and client.proc.poll() is None:
                client.kill()
            if host:
                host.stop()
            xvfb.stop()
