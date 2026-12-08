"""M25-P28d: the directory of a pinned Bot is moved with its Bot, the host's part. `bot.move` (`lico bot move ADDRESS NEWDIR`) says where the directory of the Bot is now: the address, the note, the session
and the program stay, the folder is the new one, the program is brought back there with the same conversation, the folder it left is kept as a former folder (the librarian still reads the conversations held
there) and the index of the files is made again. What cannot be moved is refused and nothing is changed. Tried with the doubles of the programs through the real host, in a private HOME; a conversation that
goes on after its old folder is gone is measured with the real programs by hand and written in the report."""

import json
import os
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_bot_index import a_world as files_world, fresh, index_host, paths
from tests.test_bot_librarian import DEEP_ID, IN_ID, OUT_ID, a_world, call_tool, find, record, session
from tests.test_codex_adapter import wait_for
from tests.test_continue import lines, three_programs
from tests.test_pin_session import settled, start_after, starts
from tests.test_pinned_bot import bot_host, entry, folders, lose_program, pin, say
from tests.test_tool_connection import config_of

NEW_ID = "7c1d2e3f-0000-4000-8000-0000000000e1"
NOTE = "2026-12-08 decided: the ferry timetable is in the blue binder.\n"


def move(conn, bot, folder, **more):
    request = {"op": "bot.move", "bot": bot, "dir": str(folder), **more}
    assert v1.validate_request("bot.move", request) == [], request
    reply = conn.call(**request)
    if reply["ok"] == 1:
        assert v1.validate_response("bot.move", reply) == [], reply
    return reply


def listed(conn, bot):
    reply = conn.call(op="bot.list")
    assert v1.validate_response("bot.list", reply) == [], reply
    return [x for x in reply["bots"] if x["bot"] == bot][0]


def test_a_move_keeps_the_address_the_note_the_session_and_the_conversation_and_brings_the_program_back_in_the_new_folder():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            made = pin(conn, a)
            sid, address = made["session"], made["address"]
            say(conn, log, sid, "hello")
            call = config_of(directory, sid)
            assert call_tool(call, action="remember", text=NOTE)[0] is False
            note = Path(directory) / "bot_memory" / f"{made['bot']}.txt"
            kept = note.read_bytes()
            first, count = starts(directory)[-1], settled(directory)
            done = move(conn, address, b)
            assert (done["ok"], done["bot"], done["address"], done["session"], done["moved"]) == (1, made["bot"], address, sid, True), done
            assert (done["from"], done["dir"]) == (str(a.resolve()), str(b.resolve())) and done["generation"] > made["generation"], done
            seen = entry(conn, sid)
            assert (seen["bot"], seen["cwd"], seen["state"]) == (made["bot"], str(b.resolve()), "running"), seen
            assert (listed(conn, made["bot"])["dir"], listed(conn, made["bot"])["former"], listed(conn, made["bot"])["dir_missing"]) == (str(b.resolve()), [str(a.resolve())], False)
            moved = start_after(directory, count)
            assert (moved["cwd"], moved["conversation"], "--resume" in moved["argv"]) == (str(b.resolve()), first["conversation"], True), (first, moved)
            told = moved["argv"][moved["argv"].index("--append-system-prompt") + 1]
            assert str(b.resolve()) in told and address in told and str(a.resolve()) not in told, told
            say(conn, log, sid, "again")
            assert f"[moved to {b.resolve()}]" in lines(log, sid)
            assert note.read_bytes() == kept and conn.call(op="bot.memory", bot=address)["text"] == NOTE, "the note goes with the Bot, as it was"
            assert (sorted(os.listdir(a)), sorted(os.listdir(b))) == ([], []), "nothing is written in either folder"
            # the folder it left is free for another Bot, and a move back is a move like any other
            other = pin(conn, a)
            assert other["ok"] == 1 and other["bot"] != made["bot"], other
            assert move(conn, address, a)["error"] == "bot_exists"
            assert conn.call(op="bot.unpin", bot=other["bot"])["ok"] == 1
            back = move(conn, address, a)
            assert (back["ok"], back["from"], back["dir"]) == (1, str(b.resolve()), str(a.resolve())), back
            assert listed(conn, made["bot"])["former"] == [str(b.resolve())], "the folder it moved back to is no former folder"
            printed = cli(host, "bot", "move", address, str(b))
            assert printed.returncode == 0 and json.loads(printed.stdout)["moved"] is True, (printed.stdout, printed.stderr)
        finally:
            host.stop()


def test_what_cannot_be_moved_is_refused_and_nothing_is_changed_the_record_the_session_and_the_program():
    with private_dir() as directory:
        a, b, c = folders(directory, "alpha", "beta", "gamma")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            first, second = pin(conn, a), pin(conn, b)
            sid = first["session"]
            say(conn, log, sid, "hello")
            record_file = Path(directory) / "bots.json"
            count, before = settled(directory), record_file.read_bytes()
            refused = [({"bot": "lico://bot/000000000000", "dir": str(c)}, "unknown_bot"), ({"bot": first["address"], "dir": "relative"}, "folder_not_absolute"),
                       ({"bot": first["address"], "dir": str(c / "nope")}, "folder_missing"), ({"bot": first["address"], "dir": str(b)}, "bot_exists"),
                       ({"bot": "xyz", "dir": str(c)}, "bad_request"), ({"bot": first["address"]}, "bad_request"), ({"dir": str(c)}, "bad_request"),
                       ({"bot": first["address"], "dir": str(c), "stray": 1}, "bad_request"), ({"bot": first["address"], "dir": ""}, "bad_request")]
            for fields, error in refused:
                reply = conn.call(op="bot.move", **fields)
                assert (reply["ok"], reply["error"]) == (0, error), (fields, reply)
            for bad in ({"op": "bot.move", "bot": first["address"], "dir": str(c), "stray": 1}, {"op": "bot.move", "bot": first["address"]}):
                assert v1.validate_request("bot.move", bad) != [], bad
            assert (record_file.read_bytes(), len(starts(directory)), entry(conn, sid)["cwd"]) == (before, count, str(a.resolve())), "a refusal changes nothing"
            # the Bot's own folder named again is no move
            same = move(conn, first["address"], a)
            assert (same["ok"], same["moved"], same["already"], same["dir"], same["from"]) == (1, False, True, str(a.resolve()), str(a.resolve())), same
            assert (record_file.read_bytes(), len(starts(directory))) == (before, count), "no program was stopped or started"
            # a turn that runs: nothing stops for a move, nothing is recorded
            assert conn.call(op="input", session=sid, generation=entry(conn, sid)["generation"], request_id="r-slow", text="slow:25")["ok"] == 1
            wait_for(lambda: any("tick 1" in line for line in lines(log, sid)), timeout=20)
            count = settled(directory)
            assert move(conn, first["address"], c)["error"] == "busy"
            assert (record_file.read_bytes(), len(starts(directory)), entry(conn, sid)["cwd"]) == (before, count, str(a.resolve()))
            wait_for(lambda: any("tick 24" in line for line in lines(log, sid)), timeout=20)
            wait_for(lambda: entry(conn, sid).get("activity") == "idle", timeout=20)
            done = move(conn, first["address"], c)
            assert (done["ok"], done["moved"], done["dir"]) == (1, True, str(c.resolve())), done
            assert [x["dir"] for x in conn.call(op="bot.list")["bots"]] == [str(c.resolve()), str(b.resolve())] and second["ok"] == 1
        finally:
            host.stop()


def test_a_bot_whose_folder_is_gone_is_not_brought_back_and_a_move_says_where_it_is_now_and_brings_it_back():
    with private_dir() as directory:
        (a,) = folders(directory, "alpha")
        host, log = bot_host(directory, retry_ms=10000)
        try:
            conn = Conn(host.socket)
            made = pin(conn, a)
            sid = made["session"]
            say(conn, log, sid, "hello")
            conn.call(op="session.close", session=sid, generation=entry(conn, sid)["generation"])
            assert conn.call(op="session.resume", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            first = starts(directory)[-1]
            there = Path(directory) / "moved"
            a.rename(there)  # the person moves the directory
            lose_program(conn, sid)
            wait_for(lambda: entry(conn, sid)["state"] == "disconnected", timeout=15)
            assert (entry(conn, sid)["bot_dir_missing"], listed(conn, made["bot"])["dir_missing"], find(conn, made["address"], "ferry")["error"]) == (True, True, "folder_missing")
            time.sleep(3)
            assert entry(conn, sid)["state"] == "disconnected", "its program would run in nothing: the host does not try"
            count = len(starts(directory))
            done = move(conn, made["address"], there)
            assert (done["ok"], done["from"], done["dir"]) == (1, str(a), str(there.resolve())), done
            back = wait_for(lambda: (s := entry(conn, sid)) and s["state"] == "running" and s, timeout=15)
            assert (back["cwd"], back["bot"], "bot_dir_missing" in back) == (str(there.resolve()), made["bot"], False), back
            moved = start_after(directory, count)
            assert (moved["cwd"], moved["conversation"], "--resume" in moved["argv"]) == (str(there.resolve()), first["conversation"], True), (first, moved)
            assert (listed(conn, made["bot"])["dir_missing"], listed(conn, made["bot"])["former"]) == (False, [str(a)])
            assert find(conn, made["address"], "ferry")["ok"] == 1
        finally:
            host.stop()


def test_a_bot_the_person_closed_stays_closed_by_a_move_and_the_tool_of_a_bot_has_no_move():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = bot_host(directory)
        try:
            conn = Conn(host.socket)
            made = pin(conn, a)
            sid = made["session"]
            say(conn, log, sid, "hello")
            asked = call_tool(config_of(directory, sid), action="move", dir=str(b))
            assert asked[0] is True and "move" not in asked[1], "the Bot only reads: it cannot move itself or another Bot"
            assert listed(conn, made["bot"])["dir"] == str(a.resolve())
            assert conn.call(op="session.close", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert move(conn, made["address"], b)["ok"] == 1
            time.sleep(3)  # the host looks every second here
            assert (entry(conn, sid)["state"], listed(conn, made["bot"])["paused"], entry(conn, sid)["cwd"]) == ("disconnected", True, str(b.resolve())), entry(conn, sid)
            assert conn.call(op="session.resume", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert wait_for(lambda: entry(conn, sid)["state"] == "running", timeout=15)
        finally:
            host.stop()


def test_a_moved_bot_reads_the_conversations_of_the_folder_it_left_and_of_the_new_one_until_another_bot_takes_the_old_folder():
    with private_dir() as directory:
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            a, other = a_world(directory)
            (gamma,) = folders(directory, "gamma")
            record(directory, gamma, NEW_ID, ("user", "the ferry now leaves from the new pier"), ("assistant", "Noted."))
            (gamma / "pier.txt").write_text("The ferry leaves from the new pier.\n")
            made = pin(conn, a)
            address = made["address"]
            assert move(conn, address, gamma)["ok"] == 1

            def held(reply):
                return {line.split()[0] for line in reply["text"].splitlines() if line.startswith("  claude:")}

            chats = find(conn, address, "ferry", kind="chats")
            assert held(chats) == {f"claude:{IN_ID}", f"claude:{NEW_ID}"}, f"the new folder and the one it left, not the one next to it ({OUT_ID}): {chats['text']}"
            assert held(find(conn, address, "binder", kind="chats")) == {f"claude:{IN_ID}", f"claude:{DEEP_ID}"}, "and what was held below the folder it left"
            files = find(conn, address, "ferry", kind="files")
            assert files["dir"] == str(gamma.resolve()) and "pier.txt" in files["text"] and "plan.txt" not in files["text"], "the files are the new folder's"
            assert session(conn, address, f"claude:{IN_ID}")["ok"] == 1 and session(conn, address, f"claude:{NEW_ID}")["ok"] == 1
            assert session(conn, address, f"claude:{OUT_ID}")["error"] == "not_in_folder"
            # a project of its own is pinned in the folder it left: its conversations are that Bot's from then on
            taker = pin(conn, a)
            assert taker["ok"] == 1, taker
            assert held(find(conn, address, "ferry", kind="chats")) == {f"claude:{NEW_ID}"}
            assert session(conn, address, f"claude:{IN_ID}")["error"] == "not_in_folder"
            assert session(conn, taker["address"], f"claude:{IN_ID}")["ok"] == 1
        finally:
            host.stop()


def test_the_index_of_the_files_of_a_bot_is_forgotten_at_a_move_and_made_again_for_the_new_folder():
    with private_dir() as directory:
        host, _ = index_host(directory)
        try:
            conn = Conn(host.socket)
            a = files_world(directory)
            (b,) = folders(directory, "beta")
            (b / "pier.txt").write_text("The ferry leaves from the new pier.\n")
            made = pin(conn, a)
            fresh(conn, made["address"])
            kept = Path(directory) / "bot_index" / made["bot"]
            assert (kept / "manifest").is_file(), kept
            assert move(conn, made["address"], b)["ok"] == 1
            assert not kept.exists(), "made for the paths of the old folder"
            again = fresh(conn, made["address"])
            assert paths(again) == ["pier.txt"] and (kept / "manifest").is_file(), (paths(again), again["index"])
        finally:
            host.stop()
