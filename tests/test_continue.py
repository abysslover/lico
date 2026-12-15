"""M25-P19: a conversation goes on in a new session of another program from Lico's own record of it (`session.continue`), tried with the doubles of the three programs, never the real ones.

The doubles (`src/host/adapters/*/simulator.py`) open the file that the first input names and begin their answer with the code inside it; with `--reads no` they do not open it. What is
proved here is what the host can see: the file is where it is said, it holds the record, the input names the old session and the file, the new session has the same name and folder, and the
verdict is the line the host writes into the new session's record (`[continued yes]` / `[continued no]`). Whether a real program uses the file well is the owner's hands-on check (gate G3).
"""

import json
import os
import sys
from pathlib import Path

from lico_measure.p02 import HOSTD_DIR, ProtoConn as Conn, cli, read_log, start
from lico_measure.rig import REPO, private_dir

from tests.adapter_helpers import usual_umask, wait_for
from tests.domain_helpers import (
    ADAPTERS,
    PAIRS,
    lines,
    person_says,
    program_args,
    provider_of,
    session_with_a_turn,
    three_programs,
    verdict,
)
from tests.http_helpers import _http


def test_all_six_ordered_pairs_make_a_new_session_with_the_name_the_folder_the_file_and_a_yes():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sources = {kind: session_with_a_turn(conn, log, folder, kind, f"writer-{kind}") for kind in ("claude", "codex", "agy")}
            for source, target in PAIRS:
                sid = sources[source]
                reply = conn.call(op="session.continue", session=sid, kind=target)
                assert reply["ok"] == 1, (source, target, reply)
                new = reply["session"]
                assert new != sid and reply["from"] == sid and reply["kind"] == target and reply["pending"] is True and reply["again"] is False, reply
                assert reply["records"] >= 2 and reply["left_out"] == 0, reply
                path = Path(reply["path"])
                assert path.is_file() and oct(path.stat().st_mode & 0o777) == "0o600" and str(path).startswith(str(Path(directory))), path
                text = path.read_text()
                assert text.startswith("# Lico session record\n") and f"program: {source.capitalize() if source != 'agy' else 'agy'}\n" in text, text[:300]
                assert ">> fix the build" in text and "echo: fix the build" in text and f"\"writer-{source}\"" in text, text
                code = [l[6:] for l in text.splitlines() if l.startswith("code: ")][0]
                assert len(code) == 8
                assert [l for l in lines(log, new)][-1] != "", "the new session has a record of its own"
                assert verdict(log, new) == ["[continued yes]"], (source, target, lines(log, new))
                record = lines(log, new)
                assert any(l.startswith(">> This is a continuation of Lico session") for l in record) and not any(code in l for l in record if l.startswith(">>")), "the input names the file, not the code"
                assert any(l.startswith(code + " read ") for l in record), "the double's first answer begins with the code that was inside the file"
                listed = provider_of(conn, new)
                assert (listed["provider"], listed.get("name"), listed.get("cwd")) == (target, f"writer-{source}", str(folder.resolve())), listed
                assert provider_of(conn, sid).get("name") == f"writer-{source}", "the old session is as it was"
        finally:
            host.stop()


def test_a_program_that_does_not_open_the_file_is_a_no_and_the_person_can_send_again_with_a_new_file_and_a_new_code():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory, reads="no")
        try:
            conn = Conn(host.socket)
            source = session_with_a_turn(conn, log, folder, "claude", "writer")
            first = conn.call(op="session.continue", session=source, kind="codex")
            assert first["ok"] == 1, first
            new = first["session"]
            assert verdict(log, new) == ["[continued no]"]
            before = len(conn.call(op="session.list")["sessions"])
            again = conn.call(op="session.continue", session=source, kind="codex", again=new)
            assert again["ok"] == 1 and again["session"] == new and again["again"] is True and again["path"] != first["path"], again
            wait_for(lambda: len(verdict(log, new)) == 2, timeout=20)
            assert len(conn.call(op="session.list")["sessions"]) == before, "no session was made by the second"
            codes = [[l[6:] for l in Path(r["path"]).read_text().splitlines() if l.startswith("code: ")][0] for r in (first, again)]
            assert codes[0] != codes[1], "a new code each time"
        finally:
            host.stop()


def test_what_cannot_be_continued_is_refused_by_name_over_the_socket_the_http_door_and_the_command_line():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        token_file = os.path.join(directory, "http.token")
        host, log = three_programs(directory, extra=["--http-port", "auto", "--http-token-file", token_file])
        try:
            conn = Conn(host.socket)
            token = Path(token_file).read_text().strip()
            fresh = conn.call(op="session.create", kind="claude", cwd=str(folder))["session"]
            said = session_with_a_turn(conn, log, folder, "codex", "writer")
            made_before = len(conn.call(op="session.list")["sessions"])
            asked = [
                ({"session": "s0000000000000000", "kind": "codex"}, "unknown_session"),
                ({"session": said, "kind": "codex"}, "bad_request"),       # its own program
                ({"session": fresh, "kind": "codex"}, "no_conversation_yet"),
            ]
            for request, error in asked:
                over_socket = conn.call(op="session.continue", **request)
                assert over_socket.get("error") == error, (request, over_socket)
                status, over_http = _http(host.http_port, "POST", "/v1", token, {"op": "session.continue", **request})
                assert over_http is not None and over_http.get("error") == error, (request, status, over_http)
            terminal = conn.call(op="session.continue", session=said, kind="terminal")
            assert terminal.get("ok") != 1, "a program that is not one of the three is not a request"
            by_cli = cli(host, "session", "continue", fresh, "codex")
            assert by_cli.returncode == 2 and "no_conversation_yet" in by_cli.stdout, (by_cli.returncode, by_cli.stdout, by_cli.stderr)
            assert cli(host, "session", "continue", fresh).returncode == 1, "no program is a usage error"
            assert len(conn.call(op="session.list")["sessions"]) == made_before, "a refused request made no session"
            status, over_http = _http(host.http_port, "POST", "/v1", token, {"op": "session.continue", "session": said, "kind": "agy"})
            assert status == 200 and over_http["ok"] == 1 and over_http["from"] == said and over_http["kind"] == "agy", (status, over_http)
            assert json.loads(cli(host, "session", "continue", said, "claude").stdout)["kind"] == "claude"
        finally:
            host.stop()
