"""015.1: a turn that is open shows that it is alive. The host says since when it works, when the provider last spoke, and whether it has been silent
for too long; the window shows a clock in the header, in the session list and as the last line, which changes while nothing arrives. M31-P07r: the person ends a turn that runs and the session goes on, and the background tasks
of a session are counted; the Claude simulator says what the real program (2.1.358) said when it was measured with a stand-in for its model."""
import os
import re
import subprocess
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import Xvfb, private_dir
from lico_protocol import v1

from tests.adapter_helpers import claude_host, new_claude, records, status_of
from tests.adapter_helpers import wait_for
from tests.gui_helpers import ui
from tests.gui_helpers import centre, click_at, client_on, differing_rows, pixels, show, xdo

SCREENS = Path(os.environ["LICO_P07R_SCREENS"]) if os.environ.get("LICO_P07R_SCREENS") else None


def begin(conn, sid, generation, text, rid="t"):
    assert conn.call(op="input", session=sid, generation=generation, request_id=rid, text=text)["ok"] == 1


def completed(log, sid):
    return records(log, sid).count("[turn completed]")


def test_a_working_turn_says_since_when_it_works_and_when_the_provider_last_spoke():
    with private_dir() as directory:
        host, log, _ = claude_host(directory)
        try:
            conn = Conn(host.socket)
            sid, generation = new_claude(conn)
            idle = status_of(conn, sid)
            assert idle["activity"] == "idle" and "busy_since" not in idle and "last_event_at" not in idle and "stalled" not in idle
            before = int(time.time())
            begin(conn, sid, generation, "quiet:12")
            working = wait_for(lambda: (lambda e: e if e.get("activity") == "working" else None)(status_of(conn, sid)))
            assert before <= working["busy_since"] <= int(time.time()) and working["busy_since"] <= working["last_event_at"]
            assert working["stalled"] is False                                    # a second of quiet is thinking
            assert v1.validate_response("status", conn.call(op="status")) == []   # the three fields of an open turn are in the schema (a status taken while a session works did not conform)
            wait_for(lambda: completed(log, sid) == 1, timeout=15)
            done = status_of(conn, sid)
            assert done["activity"] == "idle" and "busy_since" not in done and "stalled" not in done
        finally:
            host.stop()


def test_a_provider_that_says_nothing_for_the_stall_time_is_reported_as_stalled_and_one_that_speaks_is_not():
    with private_dir() as directory:
        # the host stamps whole seconds, so a limit of 1 reads "stalled" up to a second early (a line at 10.95 and a status at 11.05 differ
        # by 1); with 2 it takes more than a second of real silence, and a provider that writes every 100 ms never has that
        host, log, _ = claude_host(directory, env_overrides={"LICO_STALL_S": "2"})
        try:
            conn = Conn(host.socket)
            sid, generation = new_claude(conn)
            begin(conn, sid, generation, "slow:32")                                # a line every 100 ms for 3.2 seconds
            wait_for(lambda: status_of(conn, sid).get("activity") == "working")
            end = time.monotonic() + 2.2
            while time.monotonic() < end:
                assert status_of(conn, sid).get("stalled") is False, "a provider that keeps writing is not stalled"
                time.sleep(0.08)
            wait_for(lambda: completed(log, sid) == 1, timeout=15)
            begin(conn, sid, generation, "quiet:30", "u")                          # three seconds of silence
            stalled = wait_for(lambda: (lambda e: e if e.get("stalled") else None)(status_of(conn, sid)), timeout=4)
            assert stalled["activity"] == "working" and stalled["last_event_at"] < int(time.time())
            wait_for(lambda: completed(log, sid) == 2, timeout=15)
            assert "stalled" not in status_of(conn, sid)
        finally:
            host.stop()


def test_a_session_that_waits_for_a_person_is_not_stalled():
    with private_dir() as directory:
        host, log, _ = claude_host(directory, env_overrides={"LICO_STALL_S": "1"})
        try:
            conn = Conn(host.socket)
            sid, generation = new_claude(conn, mode="default")
            begin(conn, sid, generation, "fixture")
            wait_for(lambda: status_of(conn, sid).get("approvals"))
            time.sleep(1.6)
            waiting = status_of(conn, sid)
            assert waiting["approvals"] and waiting["stalled"] is False            # the provider waits for an answer; that is not a hang
        finally:
            host.stop()


def changed_below_header(a, b, width=1200, list_w=340, header_rows=40):
    """The pixel rows under the header, right of the session list, that differ between two screens: the transcript's last line is there."""
    stride = width * 3
    return [y for y in range(header_rows, len(a) // stride) if a[y * stride + list_w * 3:(y + 1) * stride] != b[y * stride + list_w * 3:(y + 1) * stride]]


def settle(client, quiet=0.4, limit=5.0):
    """Return when the window has drawn no frame for `quiet` seconds (its own frame counter, not a guess)."""
    end, last, since = time.monotonic() + limit, None, time.monotonic()
    while time.monotonic() < end:
        client.send("ui")
        frames = client.expect("ui")["frame"]["frames"]
        if frames != last:
            last, since = frames, time.monotonic()
        elif time.monotonic() - since >= quiet:
            return
        time.sleep(0.05)


def clock(text):
    found = re.search(r"working (?:(\d+) m )?(\d+) s", text)
    return int(found.group(1) or 0) * 60 + int(found.group(2)) if found else None


def test_the_window_shows_a_clock_that_runs_while_nothing_arrives_and_it_goes_with_the_turn():
    with private_dir() as directory:
        xvfb = Xvfb()
        host = client = None
        try:
            host, log, _ = claude_host(directory)
            conn = Conn(host.socket)
            sid, generation = new_claude(conn)
            begin(conn, sid, generation, "hello")
            wait_for(lambda: completed(log, sid) == 1)
            client = client_on(host, xvfb.display)
            show(client, sid, 3)
            state = ui(client)
            assert clock(state["header"]) is None and state["activity_line"] == ""     # nothing runs: no clock
            begin(conn, sid, generation, "quiet:42", "q")                           # 4.2 seconds without a word: long enough to see the clock run for two
            first = ui(client, lambda u: clock(u["header"]) is not None)
            settle(client, quiet=0.12)
            shot_a = pixels(xvfb.display)
            frames_a = first["frame"]["frames"]
            second = ui(client, lambda u: (clock(u["header"]) or 0) >= clock(first["header"]) + 2)
            settle(client, quiet=0.12)
            shot_b = pixels(xvfb.display)
            second = ui(client)
            assert clock(second["header"]) >= clock(first["header"]) + 2, (first["header"], second["header"])
            assert second["activity_line"].startswith("… working") and re.search(r"\(\d+ s\)", second["activity_line"]), second["activity_line"]
            assert re.search(r"working \d+s", second["list_text"]), second["list_text"]               # the session list entry too
            client.send("lines")
            shown = client.expect("lines")["lines"]
            assert not any("working" in line for line in shown), "the indicator is not a record of the transcript"
            assert differing_rows(shot_a, shot_b), "the screen did not change between two samples, with no new line"
            assert changed_below_header(shot_a, shot_b), "the last line of the transcript did not change: only the header did"
            frames = second["frame"]["frames"] - frames_a
            assert 1 <= frames <= 4 * 4, f"{frames} frames in about three seconds: an idle turn redraws at most four times a second"
            wait_for(lambda: completed(log, sid) == 2, timeout=15)
            gone = ui(client, lambda u: u["activity_line"] == "" and clock(u["header"]) is None)
            assert "idle" in gone["header"] and "working" not in gone["list_text"]
            ui(client, lambda u: u["times"]["pending"] is False and u["times"]["hi"] == u["first_seq"] + u["lines_buffered"])   # (M24-P11b: the times of the last lines come from the host a moment after them and are drawn then)
            settle(client, quiet=0.15)                                            # the frame that removes the line has been drawn
            still_a = pixels(xvfb.display)
            time.sleep(1.15)                                                      # longer than the second a clock would need to tick
            assert not differing_rows(still_a, pixels(xvfb.display)), "nothing works and nothing arrives, yet the screen moves"
        finally:
            if client and client.proc.poll() is None:
                client.kill()
            if host:
                host.stop()
            xvfb.stop()


def test_the_window_says_that_a_working_session_has_been_silent():
    with private_dir() as directory:
        xvfb = Xvfb()
        host = client = None
        try:
            host, log, _ = claude_host(directory, env_overrides={"LICO_STALL_S": "2"})
            conn = Conn(host.socket)
            sid, generation = new_claude(conn)
            client = client_on(host, xvfb.display)
            show(client, sid, 0)
            begin(conn, sid, generation, "quiet:35")
            quiet = ui(client, lambda u: "no output for" in u["header"], timeout=15)
            assert re.search(r"no output for \d+ s", quiet["header"]) and "no output for" in quiet["activity_line"]
            assert re.search(r"silent \d+s", quiet["list_text"]), quiet["list_text"]
            speaking = ui(client, lambda u: "no output for" not in u["header"] and "idle" in u["header"], timeout=15)    # the turn ends with a line
            assert speaking["activity_line"] == ""
        finally:
            if client and client.proc.poll() is None:
                client.kill()
            if host:
                host.stop()
            xvfb.stop()


def stop(conn, sid, generation):
    reply = conn.call(op="session.interrupt", session=sid, generation=generation)
    assert reply.get("error") or v1.validate_response("session.interrupt", reply) == [], reply
    return reply.get("state") or reply.get("error")


def works(conn, sid):
    return status_of(conn, sid).get("activity") == "working"


def test_a_claude_turn_is_stopped_what_was_written_meanwhile_goes_on_and_a_permission_it_waited_for_is_gone():
    with private_dir() as directory:
        host, log, _ = claude_host(directory)
        try:
            conn = Conn(host.socket)
            sid, generation = new_claude(conn)
            assert stop(conn, sid, generation) == "idle", "nothing runs: no error, and nothing is sent"
            assert stop(conn, sid, generation + 1) == "stale_generation" and stop(conn, "nobody", 1) == "unknown_session"
            begin(conn, sid, generation, "hang", "a")
            wait_for(lambda: "at work" in records(log, sid))
            begin(conn, sid, generation, "slow:12", "b")                                   # it waits behind the turn that runs
            assert stop(conn, sid, generation) == "stopping"
            wait_for(lambda: "tick 2" in records(log, sid))
            assert works(conn, sid), "the text that waited is being answered: the session is at work, not idle"
            wait_for(lambda: "[turn completed]" in records(log, sid))
            said = records(log, sid)
            assert said.count("[turn stopped]") == 1 and said.index("[turn stopped]") < said.index("tick 0") and not any(l.startswith(("[turn failed]", "[error]", "[account issue]")) for l in said), said
            assert not works(conn, sid) and "account_issue" not in status_of(conn, sid)
            sid, generation = new_claude(conn, mode="default")                             # a session that asks: in `auto` the host answers by itself
            begin(conn, sid, generation, "askuser", "c")
            wait_for(lambda: status_of(conn, sid).get("approvals"))
            assert stop(conn, sid, generation) == "stopping"
            wait_for(lambda: records(log, sid).count("[turn stopped]") == 1)
            assert not status_of(conn, sid).get("approvals") and not works(conn, sid)
        finally:
            host.stop()


def test_what_the_person_writes_reaches_a_claude_turn_whose_command_runs_and_the_command_goes_on_in_the_background():
    """M31-P07u, the owner's words: an agent that waits for its work must not keep the person's words from it."""
    with private_dir() as directory:
        host, log, received = claude_host(directory)
        asked = lambda: Path(received).read_text(encoding="utf-8").count('"subtype":"background_tasks"')
        try:
            conn = Conn(host.socket)
            sid, generation = new_claude(conn)
            begin(conn, sid, generation, "hello", "h")
            wait_for(lambda: completed(log, sid) == 1)
            assert asked() == 0, "nothing ran when the words were sent"
            for mode, requests in (("foreground", 1), ("foreground:late", 3)):
                before = records(log, sid).count("at work")
                begin(conn, sid, generation, mode, mode.replace(":", "-"))
                wait_for(lambda: records(log, sid).count("at work") == before + 1)
                begin(conn, sid, generation, "are you there " + mode, "w" + str(before))
                wait_for(lambda: "echo: are you there " + mode in records(log, sid))
                assert asked() == requests, "once when the words are sent, and once more when a command begins while they wait"
                assert status_of(conn, sid).get("background") == 1, "the command goes on"
        finally:
            host.stop()


def test_the_background_tasks_of_a_session_are_in_its_status_until_the_program_says_that_they_ended_or_ends_itself():
    with private_dir() as directory:
        host, log, _ = claude_host(directory)
        try:
            conn = Conn(host.socket)
            sid, generation = new_claude(conn)
            assert "background" not in status_of(conn, sid)
            begin(conn, sid, generation, "bg:3", "a")
            wait_for(lambda: status_of(conn, sid).get("background") == 3 and not works(conn, sid))    # the one the program keeps for itself is not counted
            assert [t["what"] for t in status_of(conn, sid)["background_tasks"]] == ["wait"] * 3                # M31-P16: what they are, for the list of the window
            assert v1.validate_response("status", conn.call(op="status")) == []
            begin(conn, sid, generation, "bg:0", "b")
            wait_for(lambda: "background" not in status_of(conn, sid))
            begin(conn, sid, generation, "bg:1", "c")
            wait_for(lambda: status_of(conn, sid).get("background") == 1)
            assert conn.call(op="session.close", session=sid, generation=generation)["ok"] == 1
            assert "background" not in status_of(conn, sid) and "background_tasks" not in status_of(conn, sid)
            assert stop(conn, sid, status_of(conn, sid)["generation"]) == "session_disconnected"
        finally:
            host.stop()


def test_the_button_and_the_escape_key_stop_the_turn_in_the_window_and_the_strip_counts_the_background_tasks():
    with private_dir() as directory:
        xvfb = Xvfb()
        host = client = None
        try:
            host, log, received = claude_host(directory)
            conn = Conn(host.socket)
            sid, generation = new_claude(conn)
            begin(conn, sid, generation, "bg:2", "a")
            wait_for(lambda: status_of(conn, sid).get("background") == 2)
            client = client_on(host, xvfb.display)
            show(client, sid, 2)
            idle = ui(client, lambda u: "waiting | BG: 2" in u["header"])
            assert idle["turn_stop"] == {"runs": False, "rect": None}
            assert idle["activity_line"].startswith("… waiting for 2 tasks that it started"), idle["activity_line"]   # M33-P03: its turn has ended, and the line over the input says what it waits for
            for n, press in enumerate(("button", "key"), 1):
                begin(conn, sid, generation, "hang", f"h{n}")
                state = ui(client, lambda u: u["turn_stop"]["rect"] and u["activity_line"])
                if SCREENS and n == 1:
                    SCREENS.mkdir(parents=True, exist_ok=True)
                    subprocess.run(["import", "-window", "root", str(SCREENS / "stop.png")], env=dict(os.environ, DISPLAY=xvfb.display), check=True)
                if press == "button":
                    click_at(xvfb.display, *centre(state["turn_stop"]["rect"]))
                else:
                    xdo(xvfb.display, "key", "Escape")
                wait_for(lambda: records(log, sid).count("[turn stopped]") == n)
                after = ui(client, lambda u: u["turn_stop"] == {"runs": False, "rect": None})           # the button goes with the frame that has no working line
                assert after["selected"] == sid, "the conversation stays open"
            assert Path(received).read_text(encoding="utf-8").count('"subtype":"interrupt"') == 2
            xdo(xvfb.display, "key", "Escape")                                               # nothing runs: Esc goes to the start screen, as before
            ui(client, lambda u: u["selected"] == "")
        finally:
            if client and client.proc.poll() is None:
                client.kill()
            if host:
                host.stop()
            xvfb.stop()
