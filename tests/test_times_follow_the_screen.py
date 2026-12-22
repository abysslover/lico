"""M25-P33 (the owner's report of 2026-11-28: the times on the right of a conversation of agy come late, though the lines are already there). The window asks the host for the times of the lines on
the screen first, and at once (a frame that shows lines whose times are not known wakes the loop about 30 ms later), not from the edge of what it knows at the next tick of a second, 2,000 lines at a
time. Tried through the real host and the real window on a private display, with a store of 400 questions made with the SQLite library and the simulator of `agy acp`: the wheel is flung through the
store, and once the screen has stopped the times are in the column within a fraction of a second (the old order needed two ticks: 1.4 s after the screen had stopped, measured)."""

import time

from lico_measure.rig import Xvfb, private_dir

from tests.test_agy_scroll_rows_window import open_long, settled
from tests.gui_helpers import start_client, ui, window_id, xdo

FLING_NOTCHES = 150   # three rows each: about 450 rows, far past the first 2,000 lines the first request covers
LIMIT = 0.8           # seconds after the screen stopped; the old order needed 1.4, one request needs a few hundredths


def fling(display):
    xdo(display, "mousemove", "--window", window_id(display), "600", "300", "click", "--repeat", str(FLING_NOTCHES), "--delay", "2", "4")


def fling_far(display, client, upto=10.0):
    """The wheel is flung until the first line held is far above what the first request of the times covered. How far one fling goes is how many pages above arrive while the wheel turns,
    which is the speed of the build and not what is tried here: 17 pages in the product build and 5 in the gate build (measured 2026-12-22, M29-P17), where one fling ended at line -1920,
    the window asks for no page by itself above 1,200 lines held, and the test failed every time."""
    end = time.monotonic() + upto
    while True:
        fling(display)
        if ui(client)["first_seq"] < -3000 or time.monotonic() >= end:
            return


def test_the_times_of_a_screen_that_the_wheel_flung_far_from_what_was_known_are_asked_for_at_once_and_are_in_the_column_within_a_fraction_of_a_second():
    with private_dir() as directory:
        xvfb = Xvfb()
        host = client = None
        try:
            host, sid = open_long(directory, 400)
            client = start_client(host, xvfb.display)
            client.send(f"show {sid}")
            client.expect("state", "subscribed")
            first = settled(client, sid, lambda s: not s["unfilled"] and s["scroll"] == 0 and len(s["times"]["drawn"]) > 0)
            assert first["times"]["gutter"] > 0, "the window is wide enough for the column of times"

            fling_far(xvfb.display, client)
            top, stopped, shown = None, time.monotonic(), None
            end = time.monotonic() + 20
            while time.monotonic() < end:
                client.send("ui")
                state = client.expect("ui")
                now = time.monotonic()
                if state["screen"] and state["screen"][0] != top:
                    top, stopped, shown = state["screen"][0], now, None   # the screen moved: the clock of "stopped" starts again
                if top is not None and shown is None and state["first_seq"] < -3000 and len(state["times"]["drawn"]) > 0:
                    shown = now
                if top is not None and now - stopped > LIMIT + 0.7 and (shown is not None or state["first_seq"] < -3000):
                    break
                time.sleep(0.04)
            moved = ui(client)
            assert moved["first_seq"] < -3000 and moved["screen"][0] != first["screen"][0], ("the wheel took the screen far above what the first request covered", moved["first_seq"], moved["screen"][0])
            assert shown is not None, ("the times of the screen never came", moved["times"])
            waited = shown - stopped
            assert waited < LIMIT, (f"the times came {waited:.2f} s after the screen stopped", moved["times"])
            assert moved["times"]["fast"] >= 1, ("the request was made by the frame, not by the tick of a second", moved["times"])
            assert moved["times"]["lo"] <= moved["times"]["screen"][0] and moved["times"]["screen"][1] <= moved["times"]["hi"], ("what was asked covers the screen", moved["times"])
        finally:
            if client and client.proc.poll() is None:
                client.kill()
            if host:
                host.stop()
            xvfb.stop()
