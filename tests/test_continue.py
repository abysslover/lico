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
from lico_protocol import v1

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


# ---- the same session in an empty context (`session.renew`, M31-P07v): "Exit and Continue" of `doc/runbooks/session_exit_and_restart.md`

def test_a_session_goes_on_in_an_empty_context_as_the_same_session_and_its_program_is_told_the_last_turns():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        (folder / "STATE.md").write_text("the parser is half done\n")
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            for kind in ("claude", "codex", "agy"):
                sid = session_with_a_turn(conn, log, folder, kind, f"writer-{kind}")
                before, count = provider_of(conn, sid), len(conn.call(op="status")["sessions"])
                assert conn.call(op="session.renew", session=sid, generation=before["generation"] + 5)["error"] == "stale_generation"
                reply = conn.call(op="session.renew", session=sid, generation=before["generation"])
                assert reply["ok"] == 1 and v1.validate_response("session.renew", reply) == [], (kind, reply)
                after = provider_of(conn, sid)
                assert reply["session"] == sid and after["generation"] == reply["generation"] == before["generation"] + 1, "the same session, a new execution"
                assert [after.get(k) for k in ("name", "cwd", "provider", "mode", "model")] == [before.get(k) for k in ("name", "cwd", "provider", "mode", "model")], (before, after)
                assert after["state"] == "running" and len(conn.call(op="status")["sessions"]) == count, "no session was made or left"
                wait_for(lambda: any("Then wait for the person." in line for line in lines(log, sid)), timeout=20)
                record = lines(log, sid)
                told = [l for l in record[next(i for i, l in enumerate(record) if l.startswith("[new context]")):] if l.startswith(">> ")]
                assert told[0].startswith(">> [from lico | ") and told[0].endswith("| new context]"), told[:2]
                answer = f"echo: {told[0][3:]}"                                 # the record shows the beginning of a long input; the double says back all it was told
                text = "\n".join(record[record.index(answer):])
                assert "  fix the build" in text and "  echo: fix the build" in text and "The person:" in text and "  the parser is half done" in text and str(folder.resolve()) in text and reply["path"] in text, text
                assert "echo: fix the build" in Path(reply["path"]).read_text() and oct(Path(reply["path"]).stat().st_mode & 0o777) == "0o600"
                assert any(l.startswith("[host notice]") for l in record), "the hand-over is a notice: the chat shows the line of the new context, not the text"
        finally:
            host.stop()


def test_a_renewal_of_a_turn_that_runs_says_go_on_and_what_cannot_be_renewed_is_refused_with_nothing_ended():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            fresh = conn.call(op="session.create", kind="claude", cwd=str(folder))
            refused = conn.call(op="session.renew", session=fresh["session"], generation=fresh["generation"])
            assert refused["error"] == "no_conversation_yet" and provider_of(conn, fresh["session"])["state"] == "running", refused
            assert conn.call(op="session.renew", session="s0000000000000000", generation=1)["error"] == "unknown_session"
            sid = session_with_a_turn(conn, log, folder, "agy", "writer")
            person_says(conn, sid, provider_of(conn, sid)["generation"], "stall")
            wait_for(lambda: any("stalling" in line for line in lines(log, sid)), timeout=20)
            assert cli(host, "session", "renew", sid).returncode == 0
            wait_for(lambda: any("Your turn was cut by this." in line for line in lines(log, sid)), timeout=20)
        finally:
            host.stop()


def test_compact_waits_for_the_end_of_the_turn_is_said_in_the_record_and_the_same_program_goes_on():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            fill = {"claude": "tokens:301000:10:0:1050000", "codex": "tokens:301000:10:301000:1050000", "agy": "fill:301000"}
            for kind in ("claude", "codex", "agy"):
                sid = session_with_a_turn(conn, log, folder, kind, f"writer-{kind}")
                generation = provider_of(conn, sid)["generation"]
                person_says(conn, sid, generation, fill[kind])
                wait_for(lambda: (provider_of(conn, sid).get("context") or {}).get("used") == 301000, timeout=20)
                person_says(conn, sid, generation, "/compact")
                wait_for(lambda: any(line.startswith("[compacted]") for line in lines(log, sid)), timeout=20)
                held = (provider_of(conn, sid).get("context") or {}).get("used")
                assert held == {"claude": 9000, "codex": 5600, "agy": None}[kind], "agy says it with its next answer"
                assert provider_of(conn, sid)["generation"] == generation and provider_of(conn, sid)["state"] == "running"
            person_says(conn, sid, generation, "stall")
            wait_for(lambda: any("stalling" in line for line in lines(log, sid)), timeout=20)
            reply = conn.call(op="input", session=sid, generation=generation, request_id="later", text="/compact")
            assert reply["ok"] == 1
            assert conn.call(op="input.status", session=sid, request_id="later")["state"] == "accepted", "it is no word into the turn that runs"
        finally:
            host.stop()
