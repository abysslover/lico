import time

import pytest

from lico_measure.rig import (
    Client, Host, HostConn, Xvfb, private_dir, session_rgb,
)
from lico_measure.xpixel import PixelReader

CANDIDATES = ["a2"]


@pytest.fixture
def rig():
    with private_dir() as directory:
        xvfb, host = Xvfb(), None
        try:
            host = Host(directory, sessions=3, producing=1)
            yield xvfb, host
        finally:
            if host:
                host.stop()
            xvfb.stop()


def _wait_pixel(reader, x, y, want, timeout=5.0, equal=True):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if (reader.pixel(x, y) == want) == equal:
            return True
        time.sleep(0.02)
    return False


@pytest.mark.parametrize("name", CANDIDATES)
def test_hidden_view_releases_presentation(rig, name):
    xvfb, host = rig
    producer = host.sessions[0]
    client = Client(name, host.socket, xvfb.display)
    reader = PixelReader(xvfb.display)
    conn = HostConn(host.socket)
    try:
        client.send(f"show {producer}")
        client.expect("state", "subscribed")
        assert _wait_pixel(reader, 8, 8, session_rgb(producer)), "view never shown on screen"
        deadline = time.monotonic() + 10
        while client.state()["line_buffer_lines"] < 40 and time.monotonic() < deadline:
            time.sleep(0.1)
        visible = client.state()
        assert visible["view_resident"] and visible["subscribed"] and visible["line_buffer_lines"] == 40

        client.send("hide")
        hidden = client.expect("state", "hidden")
        assert not hidden["view_resident"] and not hidden["subscribed"]
        assert hidden["line_buffer_lines"] == 0
        assert hidden["cursor"] >= visible["cursor"]          # metadata and cursor survive
        assert _wait_pixel(reader, 8, 8, session_rgb(producer), equal=False), "stale view still shown"
        # the host no longer feeds the hidden view, yet keeps producing
        before = {s["session"]: s for s in conn.call(op="status")["sessions"]}[producer]
        time.sleep(1.0)
        after = {s["session"]: s for s in conn.call(op="status")["sessions"]}[producer]
        assert after["subscribers"] == 0
        assert after["seq"] > before["seq"]
        assert client.state()["cursor"] == hidden["cursor"]    # nothing delivered while hidden
    finally:
        client.quit()
        reader.close()
        conn.close()


def _dump(client, kept):
    """The window's own model, and every line the window wrote before it (kept, not thrown away as `expect` does)."""
    client.send("ui")
    while True:
        message = client.lines.get(timeout=20)
        if message.get("ev") == "ui":
            return message
        kept.append(message)


def _after_answers(client, kept, more):
    """Wait until the window formed `more` further state lines (one follows each answer of the host, once a second)."""
    start = _dump(client, kept)["state_line"]["formed"]
    deadline = time.monotonic() + 20
    while True:
        dump = _dump(client, kept)
        if dump["state_line"]["formed"] >= start + more:
            return dump
        assert time.monotonic() < deadline, "the window stopped asking the host for its state"
        time.sleep(0.1)


def test_the_state_line_is_written_when_it_says_something_new_or_was_asked_for_and_not_after_every_answer_of_the_host(rig):
    """The window of a person asks the host for its state once a second, and a state line followed every answer: the terminal
    `lico gui` was started from filled with one line again and again while nothing changed (the owner's report of 2026-12-23)."""
    xvfb, host = rig
    quiet = host.sessions[1]
    client = Client("a2", host.socket, xvfb.display, extra_args=["--ui"], extra_env={"LICO_NO_AUTO_OPEN": "1"})
    try:
        client.send(f"show {quiet}")
        client.expect("state", "subscribed")
        kept = []
        deadline = time.monotonic() + 20
        while (first := _dump(client, kept)["state_line"])["formed"] == first["written"]:
            assert time.monotonic() < deadline, "no state line was held back: every answer of the host still writes one"
            time.sleep(0.1)
        kept.clear()

        still = _after_answers(client, kept, 3)["state_line"]
        assert [m for m in kept if m.get("ev") == "state"] == [], "three more answers of the host with nothing new: no line"
        assert still["written"] == first["written"] and still["formed"] >= first["formed"] + 3

        client.send("load")  # a command on the input asks for it: the line comes, though it says what the last one said
        asked = client.expect("state", "loaded")
        assert asked["session"] == quiet and asked["subscribed"]

        client.send("hide")
        hidden = client.expect("state", "hidden")
        assert not hidden["subscribed"]
        kept.clear()
        _after_answers(client, kept, 3)
        told = [m for m in kept if m.get("ev") == "state"]
        assert [(m["why"], m["subscribed"]) for m in told] == [("loaded", False)], "the change is told once, and not again"
    finally:
        client.quit()
