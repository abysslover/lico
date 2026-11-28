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

from tests.test_codex_adapter import usual_umask, wait_for
from tests.test_control_parity import _http

ADAPTERS = REPO / "src" / "host" / "adapters"
PAIRS = [("claude", "codex"), ("claude", "agy"), ("codex", "claude"), ("codex", "agy"), ("agy", "claude"), ("agy", "codex")]


def program_args(directory, reads="yes"):
    """The arguments that make a host (the test host or the window's own) run the doubles as its `claude`, `codex` and `agy`; `reads` is what they do with a file a first input names."""
    arguments = []
    for name, fixture in (("claude", REPO / "tests" / "fixtures" / "claude_stream" / "turn_with_permission.json"), ("codex", None), ("agy", REPO / "tests" / "fixtures" / "agy_acp" / "turn_with_permission.json")):
        arguments += [f"--{name}", sys.executable, f"--{name}-arg", "-I", f"--{name}-arg", str(ADAPTERS / name / "simulator.py"), f"--{name}-arg", "--received", f"--{name}-arg", str(Path(directory) / f"{name}_received.txt")]
        if fixture:
            arguments += [f"--{name}-arg", "--fixture", f"--{name}-arg", str(fixture)]
        arguments += [f"--{name}-arg", "--reads", f"--{name}-arg", reads]
    return arguments + ["--cred-bin", str(HOSTD_DIR / "lico-cred"), "--cred-dir", str(Path(directory) / "credentials")]


def three_programs(directory, reads="yes", extra=()):
    """A host whose `claude`, `codex` and `agy` are the three doubles."""
    with usual_umask():
        host, log = start(directory, extra=program_args(directory, reads) + list(extra), sessions=0, producing=0, history=0, retain=100000)
    return host, log


def lines(log, sid):
    return [payload.decode(errors="replace") for _, payload in read_log(log, sid)]


def person_says(conn, sid, generation, text):
    reply = conn.call(op="input", session=sid, generation=generation, request_id="r-" + text[:8].replace(" ", "-"), text=text)
    assert reply["ok"] == 1, reply
    return reply


def session_with_a_turn(conn, log, folder, kind, name):
    """A session of `kind` that has had one turn: the person said `fix the build` and the double echoed it."""
    made = conn.call(op="session.create", kind=kind, cwd=str(folder), name=name)
    assert made["ok"] == 1, made
    sid = made["session"]
    person_says(conn, sid, made["generation"], "fix the build")
    wait_for(lambda: any("echo: fix the build" in line for line in lines(log, sid)), timeout=20)
    return sid


def provider_of(conn, sid):
    return [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]


def verdict(log, sid, timeout=20):
    """`yes` or `no`: the line the host wrote into the new session's record once it had seen the first answer."""
    wait_for(lambda: any(line.startswith("[continued ") for line in lines(log, sid)), timeout=timeout)
    return [line for line in lines(log, sid) if line.startswith("[continued ")]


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
