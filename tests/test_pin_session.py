"""M25-P37a: a session that is there is pinned (the host's part of the slide switch). The session is moved into the folder, its program comes back there with the same conversation and is told it is
a Bot, and `unpin` puts it back where it was. Tried with the doubles of the programs through the real host: the move and the way back, a session that is in its folder already, what is refused (a
turn that runs, a folder that is gone), the place left behind that is gone, and the tool `bot` that a program in the Bots place calls in its own turn (the move is made when
the turn is over). Whether a real Claude resumes in another folder was measured by hand on 2026-12-01 (the plan, step S2); the tests here pin what the host does about it."""

import json
import shutil
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_codex_adapter import wait_for
from tests.test_continue import lines, three_programs
from tests.test_pinned_bot import entry, folders, say
from tests.test_tool_connection import World, rpc


def starts(directory):
    """Each start of the Claude double, from the file it writes: its arguments, the conversation it took and the folder it ran in."""
    out = []
    received = Path(directory) / "claude_received.txt"
    for line in received.read_text().splitlines() if received.exists() else []:  # the double has not written a first line yet
        if line.startswith("ARGV "):
            out.append({"argv": json.loads(line[5:])})
        elif line.startswith("SESSION "):
            out[-1]["conversation"] = line[8:]
        elif line.startswith("CWD "):
            out[-1]["cwd"] = line[4:]
    return out


def settled(directory):
    """The number of starts once the double has made all it is making: the host answers before the double has run, so the same number twice, half a second apart, with the last one complete."""
    def stable():
        before = starts(directory)
        time.sleep(0.5)
        after = starts(directory)
        return len(after) if before and len(before) == len(after) and "cwd" in after[-1] else None
    return wait_for(stable)


def start_after(directory, count):
    """The newest start, once the program has made one more than `count` and written all it writes (the host answers before the double has run)."""
    def made():
        found = starts(directory)
        return found[-1] if len(found) > count and "cwd" in found[-1] else None
    return wait_for(made)


def note_of(start):
    argv = start["argv"]
    return argv[argv.index("--append-system-prompt") + 1] if "--append-system-prompt" in argv else ""


def pin_session(conn, sid, **extra):
    request = {"op": "bot.pin", "session": sid, **extra}
    assert v1.validate_request("bot.pin", request) == [], request
    reply = conn.call(**request)
    if reply["ok"] == 1:
        assert v1.validate_response("bot.pin", reply) == [], reply
    return reply


def unpin(conn, address):
    reply = conn.call(op="bot.unpin", bot=address)
    if reply["ok"] == 1:
        assert v1.validate_response("bot.unpin", reply) == [], reply
    return reply


def new(conn, kind="claude", **extra):
    made = conn.call(op="session.create", kind=kind, **extra)
    assert made["ok"] == 1, made
    return made["session"]


def test_a_session_in_the_bots_place_is_moved_into_the_folder_by_a_pin_and_back_by_an_unpin_with_the_same_conversation():
    with private_dir() as directory:
        (a,) = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, name="from the Bots")
            before = entry(conn, sid)
            assert before["scratch"] is True and "cwd" not in before and "bot" not in before, before
            say(conn, log, sid, "hello")
            first = starts(directory)[-1]
            assert "Bots place" in note_of(first) and "mcp__lico__bot" in note_of(first), "a program in the Bots place is told so"
            assert "slide switch" in note_of(first) and "first tab" in note_of(first), "and told that the person can pin it with the switch on its tab, which makes it the first tab"
            # the pin moves it into the folder
            count = settled(directory)
            done = pin_session(conn, sid, generation=before["generation"], dir=str(a))
            assert (done["ok"], done["moved"], done["origin"], done["session"], done["dir"]) == (1, True, "", sid, str(a.resolve())), done
            assert done["generation"] > before["generation"], "a new program: every older target is stale"
            seen = entry(conn, sid)
            assert (seen["cwd"], seen["scratch"], seen["bot"], seen["state"]) == (str(a.resolve()), False, done["bot"], "running"), seen
            assert seen["bot_pinned_at"] > 0
            moved = start_after(directory, count)
            assert (moved["cwd"], moved["conversation"], "--resume" in moved["argv"]) == (str(a.resolve()), first["conversation"], True), (first, moved)
            assert "pinned Bot" in note_of(moved) and str(a.resolve()) in note_of(moved) and done["address"] in note_of(moved), "the new program knows it is a Bot, where and under which address"
            assert "slide switch" in note_of(moved) and "first tabs" in note_of(moved), "and that the same switch lets go of it"
            say(conn, log, sid, "again")
            assert f"[moved to {a.resolve()}]" in lines(log, sid)
            listed = conn.call(op="bot.list")
            assert v1.validate_response("bot.list", listed) == [], listed
            assert [(x["bot"], x["dir"], x["origin"], x["pinned_at"] > 0) for x in listed["bots"]] == [(done["bot"], str(a.resolve()), "", True)], listed
            # the same session again is its own Bot; a second session cannot take the folder
            again = pin_session(conn, sid)
            assert (again["ok"], again["already"], again["bot"], again["moved"]) == (1, True, done["bot"], False), again
            other = new(conn)
            count = settled(directory)
            assert pin_session(conn, other, dir=str(a))["error"] == "bot_exists"
            assert (entry(conn, other)["scratch"], len(starts(directory))) == (True, count), "the refused session did not move"
            # the unpin puts it back in the Bots place, in its scratch workspace, with the same conversation
            count = settled(directory)
            gone = unpin(conn, done["address"])
            assert (gone["ok"], gone["moved"], gone["dir"], gone["session"]) == (1, True, "", sid), gone
            seen = entry(conn, sid)
            assert (seen["scratch"], "cwd" in seen, "bot" in seen, seen["state"]) == (True, False, False, "running"), seen
            back = start_after(directory, count)
            assert (back["cwd"], back["conversation"], "--resume" in back["argv"], "Bots place" in note_of(back)) == (first["cwd"], first["conversation"], True, True), back
            assert conn.call(op="bot.list")["bots"] == []
            say(conn, log, sid, "and back")
            assert "[moved to the Bots place]" in lines(log, sid)
        finally:
            host.stop()


def test_a_session_that_is_in_its_folder_already_is_pinned_where_it_is_and_nothing_restarts_and_the_unpin_leaves_it_there():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            claude, codex = new(conn, cwd=str(a)), new(conn, "codex", cwd=str(b))
            count = settled(directory)
            first = pin_session(conn, claude)
            assert (first["ok"], first["moved"], first["origin"], first["dir"]) == (1, False, None, str(a.resolve())), first
            second = pin_session(conn, codex, dir=str(b))
            assert (second["ok"], second["moved"], second["dir"]) == (1, False, str(b.resolve())), second
            assert len(starts(directory)) == count, "no program was stopped or started for a pin in the folder it is in"
            assert entry(conn, claude)["bot"] == first["bot"] and entry(conn, codex)["bot"] == second["bot"]
            for address, sid, folder in ((first["address"], claude, a), (second["address"], codex, b)):
                gone = unpin(conn, address)
                assert (gone["ok"], gone["moved"], gone["dir"]) == (1, False, None), gone
                assert entry(conn, sid)["cwd"] == str(folder.resolve())
            assert len(starts(directory)) == count
        finally:
            host.stop()


def test_what_cannot_be_moved_now_is_refused_and_nothing_is_written_a_turn_that_runs_a_folder_that_is_not_there():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            assert pin_session(conn, new(conn))["error"] == "folder_missing", "no folder named, none the session is in, none used last"
            sid = new(conn)
            say(conn, log, sid, "hello")
            assert pin_session(conn, sid, dir=str(a / "nope"))["error"] == "folder_missing"
            assert pin_session(conn, sid, dir="relative")["error"] == "folder_not_absolute"
            assert pin_session(conn, sid, generation=entry(conn, sid)["generation"] + 5, dir=str(a))["error"] == "stale_generation"
            assert pin_session(conn, "s0000000000000000", dir=str(a))["error"] == "unknown_session"
            for bad in ({"op": "bot.pin", "session": sid, "kind": "claude"}, {"op": "bot.pin", "dir": str(a), "kind": "claude", "generation": 1}):
                assert conn.call(**bad)["error"] == "bad_request", bad
            # a turn that runs: nothing stops for a move, nothing is recorded
            person_turn = entry(conn, sid)["generation"]
            assert conn.call(op="input", session=sid, generation=person_turn, request_id="r-slow", text="slow:25")["ok"] == 1
            wait_for(lambda: any("tick 1" in line for line in lines(log, sid)), timeout=20)
            count = settled(directory)
            assert pin_session(conn, sid, dir=str(a))["error"] == "busy"
            assert (conn.call(op="bot.list")["bots"], entry(conn, sid)["scratch"], len(starts(directory))) == ([], True, count)
            wait_for(lambda: any("tick 24" in line for line in lines(log, sid)), timeout=20)
            wait_for(lambda: entry(conn, sid).get("activity") == "idle", timeout=20)
            done = pin_session(conn, sid, dir=str(a))
            assert done["ok"] == 1 and done["moved"] is True, done
            # the default is the folder used last: a session made in `b` is the last
            new(conn, cwd=str(b))
            third = new(conn)
            assert pin_session(conn, third)["dir"] == str(b.resolve()), "no folder named: the folder used last"
        finally:
            host.stop()


def test_an_unpin_that_cannot_move_now_leaves_the_bot_and_a_place_that_is_gone_is_the_bots_place():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, cwd=str(a))
            say(conn, log, sid, "hello")
            done = pin_session(conn, sid, dir=str(b))
            assert (done["ok"], done["moved"], done["origin"]) == (1, True, str(a.resolve())), done
            assert conn.call(op="input", session=sid, generation=done["generation"], request_id="r-slow", text="slow:25")["ok"] == 1
            wait_for(lambda: any("tick 1" in line for line in lines(log, sid)), timeout=20)
            assert unpin(conn, done["address"])["error"] == "busy"
            assert [x["bot"] for x in conn.call(op="bot.list")["bots"]] == [done["bot"]] and entry(conn, sid)["cwd"] == str(b.resolve()), "the Bot is as it was"
            wait_for(lambda: any("tick 24" in line for line in lines(log, sid)), timeout=20)
            wait_for(lambda: entry(conn, sid).get("activity") == "idle", timeout=20)
            shutil.rmtree(a)  # the place it left is gone
            gone = unpin(conn, done["address"])
            assert (gone["ok"], gone["moved"], gone["dir"]) == (1, True, ""), gone
            seen = entry(conn, sid)
            assert (seen["scratch"], "bot" in seen) == (True, False), seen
            # a place that is still there is where it goes back to: from `b` into `c`, and out again to `b`
            c = Path(directory) / "gamma"
            c.mkdir()
            sid2 = new(conn, cwd=str(b))
            moved = pin_session(conn, sid2, dir=str(c))
            assert (moved["origin"], moved["dir"]) == (str(b.resolve()), str(c.resolve())), moved
            back = unpin(conn, moved["address"])
            assert (back["moved"], back["dir"], entry(conn, sid2)["cwd"]) == (True, str(b.resolve()), str(b.resolve())), back
        finally:
            host.stop()


def test_a_program_in_the_bots_place_has_the_tool_bot_and_a_program_in_a_folder_has_not_and_a_pin_asked_in_a_turn_is_made_when_the_turn_is_over():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = three_programs(directory)
        try:
            world = World(directory, host, log, Path(directory) / "claude_received.txt")
            conn = world.conn
            in_folder = new(conn, cwd=str(b))
            sid = new(conn, name="asks")
            for who, offered in ((sid, True), (in_folder, False)):
                status, body = rpc(world.config(who), "tools/list")
                names = [t["name"] for t in body["result"]["tools"]]
                assert ("bot" in names) is offered, (who, names)
                assert len(json.dumps(body["result"], separators=(",", ":"))) <= 5840 + (770 if offered else 980), "the list budget, and the allowance of the tool `bot` where it is offered (the Bots place), else the one of the tool `decision` (a folder has a project)"
            denied = rpc(world.config(in_folder), "tools/call", {"name": "bot", "arguments": {"action": "status"}})[1]
            assert "unknown tool" in json.dumps(denied), denied

            def call(**arguments):
                reply = rpc(world.config(sid), "tools/call", {"name": "bot", "arguments": arguments})[1]["result"]
                return reply["isError"], json.loads(reply["content"][0]["text"]) if not reply["isError"] else reply["content"][0]["text"]

            error, status = call(action="status")
            assert (error, status["place"], status["pinned"], status["pin_into"]) == (False, "bots", False, str(b.resolve())), status
            assert call(action="bogus")[0] is True and call(action="unpin")[0] is True, "not a Bot: nothing to let go"
            # asked in a turn: the move waits for the turn to be over
            say(conn, log, sid, "hello")
            count = settled(directory)
            assert conn.call(op="input", session=sid, generation=entry(conn, sid)["generation"], request_id="r-slow", text="slow:30")["ok"] == 1
            wait_for(lambda: any("tick 1" in line for line in lines(log, sid)), timeout=20)
            error, asked = call(action="pin", dir=str(a))
            assert (error, asked["pinned"], asked["after_this_turn"]) == (False, False, True), asked
            assert (conn.call(op="bot.list")["bots"], len(starts(directory))) == ([], count), "nothing moved while the turn ran"
            wait_for(lambda: bool(conn.call(op="bot.list")["bots"]), timeout=30)
            wait_for(lambda: entry(conn, sid)["state"] == "running", timeout=30)  # the Bot is recorded before its program is brought back in the folder: between the two the session is `disconnected`
            seen = entry(conn, sid)
            assert (seen["cwd"], seen["state"], "bot" in seen) == (str(a.resolve()), "running", True), seen
            assert "pinned Bot" in note_of(start_after(directory, count))
            # as a Bot it says so, and it lets itself go from a turn that is not busy
            error, status = call(action="status")
            assert (error, status["place"], status["pinned"], status["dir"]) == (False, "bot", True, str(a.resolve())), status
            error, letting = call(action="unpin")
            assert (error, letting["unpinned"], letting["moved"], letting["dir"]) == (False, True, True, ""), letting
            assert (conn.call(op="bot.list")["bots"], entry(conn, sid)["scratch"]) == ([], True)
        finally:
            host.stop()


def test_a_session_that_came_from_the_bots_place_and_is_deleted_takes_its_scratch_workspace_with_it_and_its_bot_is_gone():
    with private_dir() as directory:
        (a,) = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn)
            say(conn, log, sid, "hello")
            scratch = Path(starts(directory)[-1]["cwd"])
            assert scratch.is_dir()
            done = pin_session(conn, sid, dir=str(a))
            assert done["ok"] == 1 and done["origin"] == "", done
            assert scratch.is_dir(), "the place it left stays while the Bot lives: the unpin goes back there"
            assert conn.call(op="session.close", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert conn.call(op="session.purge", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert (conn.call(op="bot.list")["bots"], scratch.exists(), a.is_dir()) == ([], False, True), "nothing of the session is left, and the person's folder is untouched"
        finally:
            host.stop()
