"""M25-P28c-4a: the index of the files of a pinned Bot, the host's part. A search of the Bot's folder (`bot.find`, `lico bot find`) reads fewer files once the host has made an index of their text in the
background: the index only rules out the files that cannot hold every word, so the answer is the one the plain search gives, and `index` in the reply says how it stood (`none`, `building`, `fresh`, `partial`).
A file written after the index is read as it is and the index is made again; unpinning the Bot removes its index. Tried through the real host in a private folder with the doubles of the programs; the
times that keep a build from starting too soon are shortened by the environment variables of the host that can only shorten them. How fast it is on a big folder is measured by hand and written in the report."""

import re
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli, start
from lico_measure.rig import private_dir

from tests.test_bot_librarian import find
from tests.test_codex_adapter import usual_umask
from tests.test_continue import program_args
from tests.test_pinned_bot import entry, folders, pin, say

PRIVATE_NOTE = "hunter2-is-not-for-a-reader"
BEGIN, END = "-" * 5 + "BEGIN RSA PRIVATE KEY" + "-" * 5, "-" * 5 + "END RSA PRIVATE KEY" + "-" * 5


def index_host(directory):
    """A host with the doubles as its programs and the index made as soon as it is wanted: a file is old enough at once, a build may follow a build at once, one new file or an index of any age asks for one."""
    env = {"LICO_BOT_INDEX_YOUNG_MS": "0", "LICO_BOT_INDEX_SPACING_MS": "0", "LICO_BOT_INDEX_MIN_NEW": "1", "LICO_BOT_INDEX_AGE_SECS": "0"}
    with usual_umask():
        return start(directory, extra=program_args(directory), sessions=0, producing=0, history=0, retain=100000, env_overrides=env)


def a_world(directory):
    """Sixty files in four folders (three of them with the ferry in them), a file that has the ferry in its name only, a value after a secret word, a binary file, a file with a key, a file with a secret's name."""
    (a,) = folders(directory, "alpha")
    for n in range(60):
        folder = a / f"d{n % 4}"
        folder.mkdir(exist_ok=True)
        (folder / f"f{n:02d}.txt").write_text(f"line one of file {n}\n" + ("The ferry timetable is in the blue binder.\n" if n % 20 == 0 else "nothing to see here\n"))
    (a / "ferry-notes.md").write_text("only the path says it\n")
    (a / "settings.txt").write_text(f"password: {PRIVATE_NOTE} ferry\n")
    (a / "blob.bin").write_bytes(b"ferry\x00\x01\x02")
    (a / "key.txt").write_text(f"ferry\n{BEGIN}\nMIIEowIBAAKCAQEA0123\n{END}\n")
    (a / "secrets.txt").write_text("ferry in a file with a secret's name\n")
    return a


def hits(reply):
    """The lines of a reply that name a file and a line: `  path:line: text`."""
    return [line for line in reply["text"].splitlines() if line.startswith("  ") and ":" in line]


def paths(reply):
    return sorted({line.split(":")[0].strip() for line in hits(reply)} | {line.split(" (in the path)")[0].strip() for line in reply["text"].splitlines() if line.endswith("(in the path)")})


def fresh(conn, address, query="ferry", timeout=30):
    """Search until the index says it covers every file (a search starts a build when one is wanted; it does not wait for it)."""
    end = time.monotonic() + timeout
    while True:
        reply = find(conn, address, query, kind="files")
        assert reply["ok"] == 1, reply
        if reply["index"]["state"] == "fresh":
            return reply
        assert time.monotonic() < end, f"the index did not become fresh: {reply['index']}"
        time.sleep(0.2)


def test_the_first_search_reads_all_and_starts_the_index_and_a_later_one_reads_only_what_can_hold_the_words():
    with private_dir() as directory:
        host, _ = index_host(directory)
        try:
            conn = Conn(host.socket)
            a = a_world(directory)
            made = pin(conn, a)
            assert made["ok"] == 1, made
            address = made["address"]
            first = find(conn, address, "ferry", kind="files")
            assert first["ok"] == 1 and first["index"]["state"] in ("none", "building") and first["index"]["covered"] == 0, first
            assert (first["files"], paths(first)) == (4, ["d0/f00.txt", "d0/f20.txt", "d0/f40.txt", "ferry-notes.md"]), first
            assert "index: " in first["text"], first["text"]
            assert find(conn, address, "ferry", kind="commits")["index"] is None, "a search that does not look at the files says nothing of the index"

            second = fresh(conn, address)
            index = second["index"]
            assert index["uncovered"] == 0 and index["unusable"] == 0 and index["failed"] is None and index["covered"] >= 64, index
            assert index["unread"] == index["covered"] - 4, f"only the four files that can hold `ferry` are read: {index}"
            assert (second["files"], paths(second), hits(second)) == (first["files"], paths(first), hits(first)), "the same answer"
            assert f"index: fresh ({index['covered']} files in it, {index['unread']} of them not read, 0 not in it)" in second["text"], second["text"]
            assert re.search(r"^files: 4 of 4 that hold every word \(4 read, \d+ passed over\)$", second["text"], re.M), second["text"]

            # what the search hides, the index does not hold; what it passes over is passed over; and the answer follows the words
            for query, count in (("ferry binder", 3), ("notes ferry", 1), ("nothing", 30), ("nothing see HERE", 30), (PRIVATE_NOTE, 0), ("hunter2", 0), ("nonexistentword", 0), ("blue binder timetable", 3)):
                said = find(conn, address, query, kind="files", limit=30)
                assert said["files"] == count and said["index"]["state"] == "fresh", (query, said)
                body = said["text"].split("\n", 1)[1]  # the first line repeats the query, which may be the very word that is hidden
                assert PRIVATE_NOTE not in body and "MIIE" not in said["text"] and "secrets.txt" not in said["text"] and "blob.bin" not in said["text"] and "key.txt" not in said["text"], said["text"]
            many = find(conn, address, "nothing", kind="files", limit=30)
            assert "files: 30 of 57 that hold every word" in many["text"], many["text"]
            password = find(conn, address, "password", kind="files")
            assert "  settings.txt:1: password: <hidden>" in password["text"], password["text"]

            via_cli = cli(host, "bot", "find", address, "ferry", "--kind", "files")
            assert via_cli.returncode == 0 and "index: fresh (" in via_cli.stdout and "d0/f20.txt:2: The ferry timetable is in the blue binder." in via_cli.stdout, (via_cli.stdout, via_cli.stderr)
        finally:
            host.stop()


def test_a_file_written_changed_or_deleted_after_the_index_is_found_as_it_is_and_the_index_is_made_again():
    with private_dir() as directory:
        host, _ = index_host(directory)
        try:
            conn = Conn(host.socket)
            a = a_world(directory)
            address = pin(conn, a)["address"]
            covered = fresh(conn, address)["index"]["covered"]

            (a / "d1" / "new.txt").write_text("a new file about the ferry\n")
            added = find(conn, address, "ferry", kind="files")
            assert added["files"] == 5 and "d1/new.txt" in paths(added), added
            assert added["index"]["state"] in ("building", "partial", "fresh") and added["index"]["uncovered"] in (0, 1), added["index"]
            assert fresh(conn, address)["index"]["covered"] == covered + 1, "a build that was asked for by the new file ends with it in"

            (a / "d0" / "f00.txt").write_text("this file is not about it any more, and longer than before\n")  # a new size
            changed = find(conn, address, "ferry", kind="files")
            assert changed["files"] == 4 and "d0/f00.txt" not in paths(changed), "the file is read as it is: the index does not say what it said"
            settled = fresh(conn, address)
            assert (settled["files"], "d0/f00.txt" in paths(settled)) == (4, False), settled

            (a / "d0" / "f40.txt").unlink()
            gone = find(conn, address, "ferry", kind="files")
            assert gone["files"] == 3 and "d0/f40.txt" not in paths(gone) and gone["index"]["uncovered"] == 0, gone
        finally:
            host.stop()


def test_an_unpinned_bot_loses_its_index_and_the_files_of_the_index_are_private_to_the_owner():
    with private_dir() as directory:
        host, _ = index_host(directory)
        try:
            conn = Conn(host.socket)
            a = a_world(directory)
            made = pin(conn, a)
            fresh(conn, made["address"])
            kept = Path(directory) / "bot_index" / made["bot"]
            assert kept.is_dir() and oct(kept.stat().st_mode & 0o777) == oct(0o700), kept
            names = sorted(p.name for p in kept.iterdir())
            assert "manifest" in names and any(n.endswith(".fm") for n in names) and not any(n.endswith(".tmp") for n in names), names
            for path in kept.iterdir():
                assert oct(path.stat().st_mode & 0o777) == oct(0o600), path
            # what is in the index is a copy of the folder's text, and the folder's secrets are not in it
            for path in kept.iterdir():
                assert PRIVATE_NOTE.encode() not in path.read_bytes() and b"MIIEow" not in path.read_bytes(), path
            gone = conn.call(op="bot.unpin", bot=made["address"])
            assert gone["ok"] == 1, gone
            assert not kept.exists(), "the index goes with the Bot"
            assert find(conn, made["address"], "ferry")["ok"] == 0, "an address that names no Bot"
        finally:
            host.stop()


def test_a_session_that_is_deleted_takes_the_index_of_its_bot_with_it():
    with private_dir() as directory:
        host, log = index_host(directory)
        try:
            conn = Conn(host.socket)
            a = a_world(directory)
            made = pin(conn, a)
            fresh(conn, made["address"])
            kept = Path(directory) / "bot_index" / made["bot"]
            assert (kept / "manifest").is_file(), kept
            sid = made["session"]
            say(conn, log, sid, "hello")  # a session that never took a word has no conversation of its own to resume, and the host does not close it
            assert conn.call(op="session.close", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert conn.call(op="session.purge", session=sid, generation=entry(conn, sid)["generation"])["ok"] == 1
            assert conn.call(op="bot.list")["bots"] == [], "a session that is deleted takes its Bot with it"
            assert not kept.exists(), "and the index of the Bot"
        finally:
            host.stop()
