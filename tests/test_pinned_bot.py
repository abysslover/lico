"""M25-P28a: a pinned Bot, the host's part. A Bot is the session of one work directory, with an address of its own (`lico://bot/<12 hex>`), kept alive by the host and never closed by the memory
guard. Tried with the doubles of the programs, never the real ones: the pin and its refusals, the record that survives a restart, the program that is brought back when it is lost and not when the
person closed the session, the guard that closes an ordinary session and leaves the Bot, and the command line. Whether a real program is a good librarian is the owner's hands-on check (G3)."""

import json
import os
import re
import signal
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli, start
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.test_activity import begin
from tests.account_helpers import registered
from tests.adapter_helpers import usual_umask, wait_for
from tests.domain_helpers import lines, person_says, program_args, three_programs

ADDRESS = re.compile(r"lico://bot/[0-9a-f]{12}")


def entry(conn, sid):
    return [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]


def pin(conn, folder, kind="claude", **extra):
    request = {"op": "bot.pin", "dir": str(folder), "kind": kind, **extra}
    assert v1.validate_request("bot.pin", request) == [], request
    reply = conn.call(**request)
    if reply["ok"] == 1:
        assert v1.validate_response("bot.pin", reply) == [], reply
        assert ADDRESS.fullmatch(reply["address"]) and reply["address"].endswith(reply["bot"]), reply
    return reply


def folders(directory, *names):
    out = []
    for name in names:
        folder = Path(directory) / name
        folder.mkdir()
        out.append(folder)
    return out


def say(conn, log, sid, text):
    """The person says `text` to the session and the double's echo is in its record."""
    person_says(conn, sid, entry(conn, sid)["generation"], text)
    wait_for(lambda: any(f"echo: {text}" in line for line in lines(log, sid)), timeout=20)


def test_a_pin_makes_one_bot_for_a_folder_with_an_address_of_its_own_and_a_second_pin_is_refused():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            first = pin(conn, a)
            assert first["ok"] == 1, first
            seen = entry(conn, first["session"])
            assert (seen["bot"], seen["cwd"], seen["mode"], seen["name"], seen["provider"], seen["state"]) == (first["bot"], str(a.resolve()), "default", "Bot", "claude", "running"), seen
            assert "bot_dir_missing" not in seen
            # one for each directory: the same folder again, by a link to it as well, is refused whatever the program
            (Path(directory) / "link").symlink_to(a)
            for again in (pin(conn, a, "claude"), pin(conn, a, "codex"), pin(conn, Path(directory) / "link", "codex")):
                assert (again["ok"], again["error"]) == (0, "bot_exists"), again
            other = pin(conn, b, "codex")
            assert other["ok"] == 1 and other["bot"] != first["bot"], other
            listed = conn.call(op="bot.list")
            assert v1.validate_response("bot.list", listed) == [], listed
            assert [(x["bot"], x["dir"], x["program"], x["state"], x["paused"], x["dir_missing"]) for x in listed["bots"]] == [
                (first["bot"], str(a.resolve()), "claude", "running", False, False), (other["bot"], str(b.resolve()), "codex", "running", False, False)], listed
            assert (Path(directory) / "bots.json").stat().st_mode & 0o777 == 0o600
            # what is refused, and why
            refused = [({"dir": "relative", "kind": "claude"}, "folder_not_absolute"), ({"dir": str(a / "nope"), "kind": "claude"}, "folder_missing"), ({"dir": str(a), "kind": "terminal"}, "bad_request"),
                       ({"dir": str(a), "kind": "claude", "stray": 1}, "bad_request")]
            for fields, error in refused:
                reply = conn.call(op="bot.pin", **fields)
                assert (reply["ok"], reply["error"]) == (0, error), (fields, reply)
            assert conn.call(op="bot.unpin", bot="lico://bot/000000000000")["error"] == "unknown_bot"
            for bad in ("", "lico://bot/xyz", "lico://bots/", "lico://bots/a/../b", first["bot"].upper()):
                assert conn.call(op="bot.unpin", bot=bad)["error"] == "bad_request", bad
            # the place is the address the person sees (M27-P04): a path nobody has is no Bot, and the Bot's own place names it
            assert conn.call(op="bot.unpin", bot="lico://bots/" + first["bot"])["error"] == "unknown_bot"
            listed_now = [x for x in conn.call(op="bot.list")["bots"] if x["bot"] == first["bot"]][0]
            assert listed_now["place"] == "lico://bots" + str(a.resolve()) and first["bot"] not in listed_now["place"], listed_now
            assert conn.call(op="bot.memory", bot=listed_now["place"])["error"] == "bad_request", "the note is still asked by its address"
            # unpin by the address and by the bare id; the session stays, an ordinary one; the folder may be pinned again and gets an address that was never used
            gone = conn.call(op="bot.unpin", bot=listed_now["place"])
            assert gone["ok"] == 1 and gone["session"] == first["session"] and v1.validate_response("bot.unpin", gone) == [], gone
            assert "bot" not in entry(conn, first["session"]) and entry(conn, first["session"])["state"] == "running"
            again = pin(conn, a, "agy")
            assert again["ok"] == 1 and again["bot"] not in (first["bot"], other["bot"]), again
            assert conn.call(op="bot.unpin", bot=other["bot"])["ok"] == 1
            assert [x["bot"] for x in conn.call(op="bot.list")["bots"]] == [again["bot"]]
            # a record that cannot be read is said, never written over, and no session is made for it
            record = Path(directory) / "bots.json"
            record.write_text("{not a record")
            before = len(conn.call(op="status")["sessions"])
            assert conn.call(op="bot.pin", dir=str(b), kind="claude")["error"] == "settings_failed"
            assert conn.call(op="bot.list")["error"] == "settings_failed"
            assert record.read_text() == "{not a record" and len(conn.call(op="status")["sessions"]) == before
        finally:
            host.stop()


def bot_host(directory, retry_ms=2500):
    """A host with the doubles as its programs and the pace of the keep-alive shortened: it looks every second and the first wait is `retry_ms` (5 seconds and 30 seconds as the host runs, and the numbers
    of the waits are pinned by the unit tests of `bots.rs`)."""
    with usual_umask():
        return start(directory, extra=program_args(directory), sessions=0, producing=0, history=0, retain=100000, env_overrides={"LICO_BOT_SCAN_MS": "1000", "LICO_BOT_RETRY_MS": str(retry_ms)})


def lose_program(conn, sid):
    os.kill([x["pid"] for x in conn.call(op="resources")["agents"] if x["session"] == sid][0], signal.SIGKILL)


def test_a_lost_program_is_brought_back_and_a_second_loss_waits_before_the_next_try():
    with private_dir() as directory:
        (a,) = folders(directory, "alpha")
        host, log = bot_host(directory)
        try:
            conn = Conn(host.socket)
            bot = pin(conn, a)
            sid = bot["session"]
            say(conn, log, sid, "hello")
            first = entry(conn, sid)["generation"]
            person_says(conn, sid, first, "stall")
            wait_for(lambda: entry(conn, sid)["activity"] == "working")
            person_says(conn, sid, first, "and this too")  # (it waits for the end of the turn, which does not come)
            lose_program(conn, sid)  # the host brings it back, a new generation, with nobody asking
            back = wait_for(lambda: (s := entry(conn, sid)) and s["state"] == "running" and s["generation"] > first and s, timeout=15)
            assert back["bot"] == bot["bot"]
            wait_for(lambda: any("echo: and this too" in line for line in lines(log, sid)), timeout=15)  # what waited for the program was not lost with it (M31-P07x)
            # lost again at once: the wait for the second try is 2.5 seconds here (30 as the host runs), so a program that cannot stay up is not tried in a loop, and it is tried when the wait is over
            lose_program(conn, sid)
            time.sleep(1.2)
            assert entry(conn, sid)["state"] == "disconnected", "a second loss within the wait is not made good at once"
            wait_for(lambda: (s := entry(conn, sid)) and s["state"] == "running" and s["generation"] > back["generation"] and s, timeout=15)
        finally:
            host.stop()


def test_a_restart_of_the_host_brings_a_bot_back_and_leaves_alone_what_the_person_closed():
    with private_dir() as directory:
        a, b, c = folders(directory, "alpha", "beta", "gamma")
        host, log = bot_host(directory)
        try:
            conn = Conn(host.socket)
            bots = {name: pin(conn, folder) for name, folder in (("a", a), ("b", b))}
            ordinary = conn.call(op="session.create", kind="claude", cwd=str(c))["session"]
            say(conn, log, bots["a"]["session"], "hello a")
            say(conn, log, bots["b"]["session"], "hello b")
            say(conn, log, ordinary, "hello c")  # a session nobody has spoken to cannot be closed (no_conversation_yet)
            for sid in (bots["b"]["session"], ordinary):  # the person closes B and the ordinary session
                closed = conn.call(op="session.close", session=sid, generation=entry(conn, sid)["generation"])
                assert closed["ok"] == 1, (sid, closed, entry(conn, sid))
            assert [x["paused"] for x in conn.call(op="bot.list")["bots"]] == [False, True]
            wait_for(lambda: all(registered(directory).get(s, {}).get("provider_session") for s in (bots["a"]["session"], bots["b"]["session"], ordinary)), timeout=10)  # the host writes its registry (the id of each conversation) within a second of a change
        finally:
            host.stop()
        # a new host on the same folder: the record is there, A runs again without being asked, B (closed by the person) and the ordinary session stay as they were
        host, log = bot_host(directory)
        try:
            conn = Conn(host.socket)
            wait_for(lambda: entry(conn, bots["a"]["session"])["state"] == "running", timeout=15)
            assert entry(conn, bots["a"]["session"])["bot"] == bots["a"]["bot"]
            time.sleep(1.2)  # the host looks every second here: long enough to see that it leaves B alone
            assert (entry(conn, bots["b"]["session"])["state"], entry(conn, ordinary)["state"]) == ("disconnected", "disconnected")
        finally:
            host.stop()


def test_a_bot_the_person_brought_back_is_kept_alive_again_and_a_deleted_one_is_gone():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        host, log = bot_host(directory)
        try:
            conn = Conn(host.socket)
            keep, made = pin(conn, a), pin(conn, b)
            sid = made["session"]
            say(conn, log, sid, "hello")
            assert conn.call(op="session.close", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert [x["paused"] for x in conn.call(op="bot.list")["bots"]] == [False, True]
            time.sleep(1.2)
            assert entry(conn, sid)["state"] == "disconnected", "closed by the person: the host leaves it"
            # the person brings it back: it is a Bot kept alive again, so the loss of its program is made good too
            back = conn.call(op="session.resume", session=sid, generation=entry(conn, sid)["generation"])
            assert back["ok"] == 1, back
            assert [x["paused"] for x in conn.call(op="bot.list")["bots"]] == [False, False]
            lose_program(conn, sid)
            wait_for(lambda: (s := entry(conn, sid)) and s["state"] == "running" and s["generation"] > back["generation"], timeout=15)
            # a session that is deleted takes its Bot with it
            assert conn.call(op="session.close", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert conn.call(op="session.purge", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert [x["bot"] for x in conn.call(op="bot.list")["bots"]] == [keep["bot"]]
        finally:
            host.stop()


def test_a_folder_that_is_gone_leaves_the_bot_and_its_address_and_says_so_and_the_host_does_not_resume_it():
    with private_dir() as directory:
        (a,) = folders(directory, "alpha")
        host, log = bot_host(directory, retry_ms=3000)
        try:
            conn = Conn(host.socket)
            made = pin(conn, a)
            say(conn, log, made["session"], "hello")
            assert conn.call(op="session.close", session=made["session"], generation=entry(conn, made["session"])["generation"])["ok"] == 1
            assert conn.call(op="session.resume", session=made["session"], generation=entry(conn, made["session"])["generation"])["ok"] == 1
            a.rename(Path(directory) / "moved")  # the folder is gone from where it was
            lose_program(conn, made["session"])
            wait_for(lambda: entry(conn, made["session"])["state"] == "disconnected", timeout=15)
            seen = entry(conn, made["session"])
            assert (seen["bot"], seen["bot_dir_missing"]) == (made["bot"], True), seen
            listed = conn.call(op="bot.list")["bots"][0]
            assert (listed["bot"], listed["dir"], listed["dir_missing"], listed["paused"]) == (made["bot"], str(a.resolve()), True, False), listed
            time.sleep(1.2)
            assert entry(conn, made["session"])["state"] == "disconnected", "its program would run in nothing: the host does not try"
            # the folder is back: no try was counted while it was gone, so the Bot is brought back at the next look (a try counted would make it wait 10 seconds, here; 30 as the host runs)
            (Path(directory) / "moved").rename(a)
            back = wait_for(lambda: (s := entry(conn, made["session"])) and s["state"] == "running" and s, timeout=5)
            assert "bot_dir_missing" not in back and back["bot"] == made["bot"], back
        finally:
            host.stop()


def test_the_guard_closes_an_ordinary_red_session_and_leaves_a_pinned_bot_alone():
    with private_dir() as directory:
        a, b = folders(directory, "alpha", "beta")
        setting = Path(directory) / "memory.json"  # the owner's file in the state folder: small limits so that the test holds little memory
        setting.write_text('{"warn_mb": 40, "limit_mb": 60, "auto_close": true}')
        setting.chmod(0o600)
        with usual_umask():
            host, log = start(directory, extra=program_args(directory), sessions=0, producing=0, history=0, retain=100000, env_overrides={"LICO_GUARD_TYPING_QUIET_MS": "1000", "LICO_MEMORY_EVERY_MS": "250"})
        try:
            conn = Conn(host.socket)
            bot = pin(conn, a)
            ordinary = conn.call(op="session.create", kind="claude", cwd=str(b))["session"]
            before = {sid: entry(conn, sid)["generation"] for sid in (bot["session"], ordinary)}
            for sid in (bot["session"], ordinary):
                begin(conn, sid, before[sid], "hold:70:0:0", rid="hold-" + sid[-4:])
            # the guard acts when something looks at the status: these polls are the looks; it closes the ordinary session and resumes it (a new generation)
            wait_for(lambda: entry(conn, ordinary)["generation"] > before[ordinary], timeout=60)
            # the Bot holds as much and is just as red, and is never closed: the same generation, running, for as long as the guard has had to act on it
            for _ in range(8):
                seen = entry(conn, bot["session"])
                assert (seen["state"], seen["generation"]) == ("running", before[bot["session"]]) and "closed_by" not in seen, seen
                time.sleep(0.25)
        finally:
            host.stop()


def test_the_command_line_pins_lists_and_unpins():
    with private_dir() as directory:
        (a,) = folders(directory, "alpha")
        host, log = three_programs(directory)
        try:
            made = cli(host, "bot", "pin", str(a), "--program", "claude")
            assert made.returncode == 0, made.stderr
            reply = json.loads(made.stdout.strip().splitlines()[-1])
            assert ADDRESS.fullmatch(reply["address"]) and reply["dir"] == str(a.resolve()), reply
            listed = json.loads(cli(host, "bot", "list").stdout.strip().splitlines()[-1])
            assert [x["address"] for x in listed["bots"]] == [reply["address"]], listed
            assert cli(host, "bot", "pin", str(a), "--program", "codex").returncode == 2
            assert cli(host, "bot", "pin", str(a)).returncode == 1, "a pin without the program is a usage error"
            assert cli(host, "bot", "unpin", reply["address"]).returncode == 0
            assert json.loads(cli(host, "bot", "list").stdout.strip().splitlines()[-1])["bots"] == []
        finally:
            host.stop()
