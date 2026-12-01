"""M25-P37 step S2: a session of Codex or of agy is moved into the folder by a pin, and back by an unpin, as one of Claude is (`test_pin_session.py`). Measured with the real programs on 2026-12-01
(`python -m lico_measure move-measure`, the plan's report): Codex resumes its thread and agy loads its conversation from another folder with the conversation intact, so both are opened for the move.
Here the doubles of the programs show what the host does: it ends the program, brings it back in the new folder with the SAME thread or conversation (a resume, never a new one), says
`[moved to ...]`, refuses a turn that runs with `busy` and writes nothing for a kind of session that cannot move (one in a git worktree)."""

import json
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir

from tests.account_helpers import account
from tests.test_codex_adapter import wait_for
from tests.test_continue import lines, three_programs
from tests.test_everyday_comfort import init_git_repo
from tests.test_pin_session import new, pin_session, unpin
from tests.test_pinned_bot import entry, folders, say


def codex_starts(directory):
    """Each start of the Codex double and the requests it received, from the file it writes: the thread each start took up and the folder it was told."""
    starts = []
    for line in (Path(directory) / "codex_received.txt").read_text().splitlines():
        if line.startswith("ARGV "):
            starts.append({"requests": []})
        elif starts and line.startswith("{"):
            starts[-1]["requests"].append(json.loads(line))
    return starts


def resumes(start):
    return [r for r in start["requests"] if r.get("method") == "thread/resume"]


def agy_starts(directory):
    """Each start of the agy double (its first line: the folder it ran in) with the requests it received after it."""
    starts = []
    for line in (Path(directory) / "agy_received.txt").read_text().splitlines():
        message = json.loads(line)
        if "argv" in message:
            starts.append({"cwd": message["cwd"], "requests": []})
        elif starts:
            starts[-1]["requests"].append(message)
    return starts


def idle(conn, sid):
    return wait_for(lambda: (e := entry(conn, sid)) and e["state"] == "running" and e.get("activity") == "idle" and e, timeout=30)


def test_a_codex_session_moves_with_its_thread_into_the_folder_and_back():
    with private_dir() as directory:
        a, = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "codex")
            say(conn, log, sid, "hello")
            before = entry(conn, sid)
            assert len(codex_starts(directory)) == 1
            done = pin_session(conn, sid, dir=str(a))
            assert (done["ok"], done["moved"], done["origin"], done["dir"]) == (1, True, "", str(a.resolve())), done
            moved = idle(conn, sid)
            assert (moved["cwd"], moved["generation"] > before["generation"]) == (str(a.resolve()), True), moved
            starts = wait_for(lambda: len(codex_starts(directory)) == 2 and codex_starts(directory), timeout=20)  # the program was ended and started once; the double writes after the host has answered
            resumed = resumes(starts[1])
            assert len(resumed) == 1 and resumed[0]["params"]["threadId"] == "th-1", "the same thread is resumed, never a new one started"
            assert not [r for r in starts[1]["requests"] if r.get("method") == "thread/start"]
            assert any(line == f"[moved to {a.resolve()}]" for line in lines(log, sid)), lines(log, sid)
            assert conn.call(op="input", session=sid, generation=moved["generation"], request_id="r-env", text="env")["ok"] == 1
            wait_for(lambda: any(line == f"CWD {a.resolve()}" for line in lines(log, sid)), timeout=20)  # the program runs in the new folder
            gone = unpin(conn, done["address"])
            assert (gone["ok"], gone["moved"], gone["dir"]) == (1, True, ""), gone
            back = idle(conn, sid)
            assert back.get("cwd") in (None, "") and back["scratch"] is True, back
            third = wait_for(lambda: len(codex_starts(directory)) == 3 and resumes(codex_starts(directory)[2]) and codex_starts(directory)[2], timeout=20)
            assert resumes(third)[0]["params"]["threadId"] == "th-1"
            assert any(line == "[moved to the Bots place]" for line in lines(log, sid))
        finally:
            host.stop()


def test_an_agy_session_moves_with_its_conversation_into_the_folder_and_back():
    with private_dir() as directory:
        a, = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "agy")
            say(conn, log, sid, "hello")
            before = entry(conn, sid)
            first = agy_starts(directory)
            assert len(first) == 1
            made = [r for r in first[0]["requests"] if r.get("method") == "session/new"]
            assert len(made) == 1
            done = pin_session(conn, sid, dir=str(a))
            assert (done["ok"], done["moved"], done["origin"], done["dir"]) == (1, True, "", str(a.resolve())), done
            moved = idle(conn, sid)
            assert (moved["cwd"], moved["generation"] > before["generation"]) == (str(a.resolve()), True), moved
            wait_for(lambda: len(agy_starts(directory)) == 2 and [r for r in agy_starts(directory)[1]["requests"] if r.get("method") in ("session/load", "session/resume")], timeout=20)
            starts = agy_starts(directory)
            assert starts[1]["cwd"] == str(a.resolve()), "the program runs in the new folder"
            loaded = [r for r in starts[1]["requests"] if r.get("method") in ("session/load", "session/resume")]
            assert len(loaded) == 1 and not [r for r in starts[1]["requests"] if r.get("method") == "session/new"], "the conversation is loaded, never a new one made"
            assert any(line == f"[moved to {a.resolve()}]" for line in lines(log, sid)), lines(log, sid)
            say(conn, log, sid, "again")  # the conversation goes on
            gone = unpin(conn, done["address"])
            assert (gone["ok"], gone["moved"]) == (1, True), gone
            back = idle(conn, sid)
            assert back.get("cwd") in (None, "") and back["scratch"] is True, back
            wait_for(lambda: len(agy_starts(directory)) == 3, timeout=20)
            assert any(line == "[moved to the Bots place]" for line in lines(log, sid))
        finally:
            host.stop()


def test_a_codex_turn_that_runs_is_not_cut_for_a_move_and_a_session_in_a_worktree_is_not_moved():
    with private_dir() as directory:
        a, = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "codex")
            say(conn, log, sid, "hello")
            assert conn.call(op="input", session=sid, generation=entry(conn, sid)["generation"], request_id="r-stall", text="stall")["ok"] == 1
            wait_for(lambda: any("stalling" in line for line in lines(log, sid)), timeout=20)
            assert pin_session(conn, sid, dir=str(a))["error"] == "busy"
            assert len(codex_starts(directory)) == 1 and not conn.call(op="bot.list")["bots"], "nothing was stopped and nothing recorded"
            (Path(directory) / "codex_received.txt.end").write_text("")  # the turn ends
            idle(conn, sid)
            # a session in a git worktree is not moved: its folder is the worktree
            repo = init_git_repo(Path(directory).resolve() / "repo")
            acc = account(conn, "Work", "codex")
            made = conn.call(op="session.create", kind="codex", account=acc, cwd=str(repo), worktree_branch="feat/x")
            assert made["ok"] == 1, made
            count = len(codex_starts(directory))
            assert pin_session(conn, made["session"], dir=str(a))["error"] == "option_unavailable"
            assert len(codex_starts(directory)) == count and not conn.call(op="bot.list")["bots"]
        finally:
            host.stop()


def test_a_codex_session_whose_program_cannot_start_again_is_refused_a_move_and_stays_disconnected_and_an_agy_one_that_dies_after_it_is_disconnected_in_the_folder():
    """A move ends the program and starts it again in the folder. Codex answers the start (its thread is resumed or not), so a program that ends at once makes the pin `busy`: nothing is recorded
    and the session is NOT lost, it is `disconnected` in the folder it had with its thread, and the person's resume brings the same thread back. The agy program is started without waiting for
    it (as at any start), so a program that ends at once leaves the pin done and the session `disconnected` in the new folder, to be resumed as after any crash of that program."""
    with private_dir() as directory:
        a, = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = new(conn, "codex")
            say(conn, log, sid, "hello")
            before = entry(conn, sid)
            Path(directory, "codex_received.txt.die").write_text("")  # the program ends as soon as it is started again
            refused = pin_session(conn, sid, dir=str(a))
            assert refused.get("ok") != 1 and refused.get("error") == "busy", refused
            assert not conn.call(op="bot.list")["bots"], "nothing is recorded for a move that did not happen"
            row = wait_for(lambda: (e := entry(conn, sid)) and e["state"] == "disconnected" and e, timeout=30)
            assert row.get("cwd") in (None, "") and not row.get("bot"), ("the folder it had", row)
            Path(directory, "codex_received.txt.die").unlink()
            back = conn.call(op="session.resume", session=sid, generation=row["generation"])
            assert back["ok"] == 1, back
            idle(conn, sid)
            assert resumes(codex_starts(directory)[-1])[0]["params"]["threadId"] == "th-1", "the same thread comes back, not a new one"
            assert before["generation"] < entry(conn, sid)["generation"]
            # a program that is there but will not take the thread up again (the provider of the thread is gone): the same, the session is kept disconnected (never exited) to be resumed later
            Path(directory, "codex_received.txt.refuse_resume").write_text("")
            starts_before = len(codex_starts(directory))
            refused = pin_session(conn, sid, dir=str(a))
            assert refused.get("ok") != 1 and refused.get("error") == "busy", refused
            wait_for(lambda: len(codex_starts(directory)) >= starts_before + 1, timeout=20)
            kept = wait_for(lambda: (e := entry(conn, sid)) and e["state"] == "disconnected" and e, timeout=30)
            assert kept["state"] == "disconnected" and not conn.call(op="bot.list")["bots"], kept
            Path(directory, "codex_received.txt.refuse_resume").unlink()
            assert conn.call(op="session.resume", session=sid, generation=kept["generation"])["ok"] == 1
            idle(conn, sid)
            gid = new(conn, "agy")
            say(conn, log, gid, "hello")
            Path(directory, "agy_received.txt.die").write_text("")
            done = pin_session(conn, gid, dir=str(a))
            assert done["ok"] == 1 and done["moved"] is True, done
            lost = wait_for(lambda: (e := entry(conn, gid)) and e["state"] == "disconnected" and e, timeout=30)
            assert lost["cwd"] == str(a.resolve()) and lost.get("bot"), lost
            Path(directory, "agy_received.txt.die").unlink()
            assert conn.call(op="session.resume", session=gid, generation=lost["generation"])["ok"] == 1
            idle(conn, gid)
            assert not [r for r in agy_starts(directory)[-1]["requests"] if r.get("method") == "session/new"], "the conversation is loaded again, never a new one made"
        finally:
            host.stop()
