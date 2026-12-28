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
    config_of,
    lines,
    person_says,
    program_args,
    provider_of,
    rpc,
    session_with_a_turn,
    three_programs,
    verdict,
)
from tests.http_helpers import _http
from tests.ssh_rig_helpers import dual_chat_server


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


def kept_of(directory, sid):
    """What the registry holds of a session: the conversation it holds now and the ones it went on from (M33-P34)."""
    held = next(s for s in json.loads(next(Path(directory).rglob("registry/sessions.json")).read_text())["sessions"] if s["session"] == sid)
    return held["provider_session"], [(e["provider"], e["conversation"]) for e in held.get("earlier", [])]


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
                first = wait_for(lambda: kept_of(directory, sid)[0], timeout=20)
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
                if kind == "codex":
                    continue                                                                # a new process of the double gives its first thread the same number again
                wait_for(lambda: kept_of(directory, sid)[0] not in (None, first), timeout=20)
                assert kept_of(directory, sid)[1] == [(kind, first)], "the conversation before it is remembered as this session's"
                asked = conn.call(op="session.create", kind=kind, cwd=str(folder), resume_id=first)
                assert asked["ok"] == 1 and asked["session"] == sid and asked["already_open"] is True, ("no second program begins on it", asked)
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
            wait_for(lambda: any("The turn was cut by this." in line for line in lines(log, sid)), timeout=20)
        finally:
            host.stop()


FULL = {"claude": "tokens:301000:10:0:1050000", "codex": "tokens:301000:10:301000:1050000", "agy": "fill:301000"}


def test_near_its_limit_a_conversation_goes_on_by_itself_with_no_turn_and_the_next_message_carries_the_end_of_it_once():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            for kind in ("claude", "codex", "agy"):
                sid = session_with_a_turn(conn, log, folder, kind, f"writer-{kind}")
                before = provider_of(conn, sid)
                person_says(conn, sid, before["generation"], FULL[kind])
                wait_for(lambda: any(line.startswith("[new context]") for line in lines(log, sid)), timeout=20)
                after = provider_of(conn, sid)
                assert after["generation"] == before["generation"] + 1 and after["state"] == "running" and not after.get("busy"), (kind, after)
                assert [after.get(k) for k in ("name", "cwd", "provider", "mode", "model")] == [before.get(k) for k in ("name", "cwd", "provider", "mode", "model")], (before, after)
                assert not (after.get("context") or {}).get("used"), after
                assert not any("[from lico" in line for line in lines(log, sid)), "no turn is spent on it and the person sees no text of it"
                opening = next(Path(directory).rglob(f"openings/{sid}"))
                assert oct(opening.stat().st_mode & 0o777) == "0o600" and "fix the build" in opening.read_text()
                person_says(conn, sid, before["generation"], "what is next")               # as a window that has not heard of the change says it
                wait_for(lambda: not opening.exists(), timeout=20)
                if kind != "codex":                                                         # (a new process of the double gives its first thread the same number again)
                    wait_for(lambda: len(kept_of(directory, sid)[1]) == 1, timeout=20)
                assert (kind, kept_of(directory, sid)[0]) not in kept_of(directory, sid)[1], "the full conversation is remembered, and it is not the one that goes on"
                record = lines(log, sid)
                assert ">> what is next" in record and not any(line.startswith(">> [from lico") for line in record), record
                answer = "\n".join(record[record.index(">> what is next"):])                # the double says back all it was told
                assert "echo: [from lico" in answer and "fix the build" in answer and "what is next" in answer, answer
                person_says(conn, sid, after["generation"], "and then")
                wait_for(lambda: any(line == "echo: and then" for line in lines(log, sid)), timeout=20)
        finally:
            host.stop()


def test_with_background_work_the_program_stays_its_conversation_is_emptied_and_the_end_of_the_work_comes_to_the_new_one():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = session_with_a_turn(conn, log, folder, "claude", "writer")
            for runs, left in (("bg:2:end", 1), ("bg:2", 2)):                       # a task ends before the person writes again, or none does
                before = provider_of(conn, sid)
                seen = len(lines(log, sid))
                person_says(conn, sid, before["generation"], runs)
                wait_for(lambda: provider_of(conn, sid).get("background") == 2, timeout=20)
                person_says(conn, sid, before["generation"], FULL["claude"].replace("tokens:3", f"tokens:{3 + left}"))  # (another text, for another number of the request)
                wait_for(lambda: any(line.startswith("[new context]") for line in lines(log, sid)[seen:]), timeout=20)
                if left == 1:
                    wait_for(lambda: any("the task has ended" in line for line in lines(log, sid)[seen:]), timeout=20)
                else:
                    person_says(conn, sid, before["generation"], "what is next")
                    wait_for(lambda: any(line == "what is next" or line.endswith("what is next") and "echo" in line for line in lines(log, sid)[seen:]), timeout=20)
                wait_for(lambda: not list(Path(directory).rglob(f"openings/{sid}*")), timeout=20)
                after, record = provider_of(conn, sid), lines(log, sid)[seen:]
                assert after["generation"] == before["generation"] and after["state"] == "running" and after.get("background") == left, (before, after)
                new = record[record.index(next(line for line in record if line.startswith("[new context]"))):]
                answer = "\n".join(new)
                assert sum(line.startswith("echo: [from lico") for line in new) == 1 and "fix the build" in answer and "b1 (command, since " in answer and "goes on. The end of each of these comes to you as always" in answer, answer
                assert sum(line == "[turn completed]" for line in new) == 1 and not any(line.startswith(">> [from lico") for line in new), new
        finally:
            host.stop()


def test_codex_goes_on_in_a_new_thread_of_the_program_that_runs_and_the_end_of_its_command_brings_the_hand_over():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = session_with_a_turn(conn, log, folder, "codex", "writer")
            before = provider_of(conn, sid)
            person_says(conn, sid, before["generation"], "left")
            wait_for(lambda: provider_of(conn, sid).get("background") == 1, timeout=20)
            person_says(conn, sid, before["generation"], FULL["codex"])
            wait_for(lambda: any(line.startswith("[new context]") for line in lines(log, sid)), timeout=20)
            opening = next(Path(directory).rglob(f"openings/{sid}"))
            assert provider_of(conn, sid).get("background") == 1 and "(command, since " in opening.read_text(), "it goes on, and the new conversation is told of it"
            (Path(directory) / "codex_received.txt.end").touch()
            wait_for(lambda: not list(Path(directory).rglob(f"openings/{sid}*")), timeout=20)
            after, record = provider_of(conn, sid), lines(log, sid)
            assert after["generation"] == before["generation"] and after["state"] == "running" and not after.get("background"), (before, after)
            new = record[record.index(next(line for line in record if line.startswith("[new context]"))):]
            answer = "\n".join(new)
            assert "echo: [from lico" in answer and "fix the build" in answer and "make all" in answer and "all made" in answer and new.count("[turn completed]") == 1, answer
        finally:
            host.stop()


def test_when_no_new_program_starts_the_session_stays_on_its_earlier_conversation_and_is_not_tried_again():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        program = Path(directory) / "claude-program"
        program.symlink_to(os.path.realpath(sys.executable))
        host, log = three_programs(directory, extra=["--claude", str(program)])
        try:
            conn = Conn(host.socket)
            sid = session_with_a_turn(conn, log, folder, "claude", "writer")
            program.unlink()
            person_says(conn, sid, provider_of(conn, sid)["generation"], FULL["claude"])
            wait_for(lambda: provider_of(conn, sid)["state"] == "disconnected", timeout=20)
            wait_for(lambda: not list(Path(directory).rglob(f"openings/{sid}")), timeout=20)
            assert not any(line.startswith("[new context]") for line in lines(log, sid))
            program.symlink_to(os.path.realpath(sys.executable))
            again = conn.call(op="session.resume", session=sid, generation=provider_of(conn, sid)["generation"])
            assert again["ok"] == 1, again
            assert conn.call(op="input", session=sid, generation=again["generation"], request_id="r-full-again", text=FULL["claude"])["ok"] == 1
            wait_for(lambda: len([line for line in lines(log, sid) if "token usage reported" in line]) == 2, timeout=20)
            person_says(conn, sid, again["generation"], "still here")
            wait_for(lambda: any(line == "echo: still here" for line in lines(log, sid)), timeout=20)
            assert provider_of(conn, sid)["generation"] == again["generation"] and not any(line.startswith("[new context]") for line in lines(log, sid))
        finally:
            host.stop()


def test_compact_waits_for_the_end_of_the_turn_is_said_in_the_record_and_the_same_program_goes_on():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            assert conn.call(op="settings.set", goes_on=False)["ok"] == 1          # else the conversation goes on by itself instead (M33-P17)
            fill = FULL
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


# ---- the session goes on in another program, and ends (`session.renew` with `kind`, M33-P09)

def moved_to(conn, sid, kind, **more):
    """The reply for a session that went on in `kind`, checked for what is the same with every program: a new session with its name and folder in its place, and the earlier one closed."""
    before = conn.call(op="status")["sessions"]
    request = {"op": "session.renew", "session": sid, "generation": provider_of(conn, sid)["generation"], "kind": kind, **more}
    assert v1.validate_request("session.renew", request) == [], request
    reply = conn.call(**request)
    assert reply["ok"] == 1 and v1.validate_response("session.renew", reply) == [] and reply["kind"] == kind and reply["session"] != sid, reply
    old, new = [next(s for s in before if s["session"] == sid), provider_of(conn, reply["session"])]
    assert (new["provider"], new["state"], new["name"], new["cwd"]) == (kind, "running", old["name"], old["cwd"]) and reply["name"] == old["name"], (old, new)
    assert provider_of(conn, sid)["state"] == "disconnected", "it ends, and its conversation stays"
    return reply["session"]


def test_a_session_goes_on_in_every_other_program_with_its_name_and_its_folder_and_ends():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        words = {"claude": "Claude", "codex": "Codex", "agy": "agy"}
        try:
            conn = Conn(host.socket)
            for source, target in PAIRS:
                sid = session_with_a_turn(conn, log, folder, source, f"{source}-to-{target}")
                new = moved_to(conn, sid, target)
                wait_for(lambda: any("echo: [from lico |" in line for line in lines(log, new)), timeout=20)
                text = "\n".join(lines(log, new))
                begins = next(i for i, line in enumerate(lines(log, new)) if line.startswith("[new context]"))
                above = lines(log, new)[:begins]
                assert ">> fix the build" in above and any("echo: fix the build" in line for line in above), "what was said before stands above the line where it went on"
                (own, earlier), before = kept_of(directory, new), kept_of(directory, sid)[0]
                assert earlier == [(source, before)] and own != before, (own, earlier, before)
                assert f"in {words[target]}, as the person chose. It ran in {words[source]} until now" in text and "  fix the build" in text and "  echo: fix the build" in text, text
        finally:
            host.stop()


def test_the_answer_to_a_decision_reaches_the_session_that_goes_on_with_the_work():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)
            sid = session_with_a_turn(conn, log, folder, "claude", "writer")
            options = json.dumps([{"id": "A", "text": "ship it", "pro": "fast", "con": "unreviewed"}, {"id": "B", "text": "wait", "pro": "safe", "con": "slow"}])
            status, body = rpc(config_of(directory, sid), "tools/call", {"name": "decision", "arguments": {"action": "ask", "title": "Ship the build?", "options": options, "recommend": "A, it is small"}})
            assert status == 200 and not body["result"]["isError"], body
            card = json.loads(body["result"]["content"][0]["text"])["card"]
            new = moved_to(conn, sid, "codex")
            wait_for(lambda: provider_of(conn, new)["activity"] == "idle" and any("echo: [from lico |" in line for line in lines(log, new)), timeout=20)
            answered = conn.call(op="decision.answer", dir=str(folder), card=card, option="A", note="")
            assert answered["ok"] == 1, answered
            wait_for(lambda: any(f"| decision {card}]" in line for line in lines(log, new)), timeout=20)
            assert not any(f"| decision {card}]" in line for line in lines(log, sid)), "the one that ended hears nothing"
        finally:
            host.stop()


def test_a_local_model_takes_a_conversation_over_and_gives_it_back():
    with private_dir() as directory:
        folder = Path(directory) / "work"
        folder.mkdir()
        host, log = three_programs(directory)
        server = dual_chat_server(("tiny-llama",), "it is taken over")
        where = {"endpoint": f"127.0.0.1:{server.port}", "api": "openai", "model": "tiny-llama"}
        try:
            conn = Conn(host.socket)
            sid = session_with_a_turn(conn, log, folder, "claude", "writer")
            assert conn.call(op="session.renew", session=sid, generation=provider_of(conn, sid)["generation"], kind="local")["error"] == "bad_request", "which model is the person's to say"
            assert provider_of(conn, sid)["state"] == "running", "nothing ended"
            local = moved_to(conn, sid, "local", **where)
            wait_for(lambda: any("it is taken over" in line for line in lines(log, local)), timeout=20)
            told = json.dumps(server.bodies[0]["messages"])
            assert "fix the build" in told and str(Path(directory) / "state") not in told, "it opens no file: no path of the record is named"
            wait_for(lambda: provider_of(conn, local)["activity"] == "idle")
            same = conn.call(op="session.renew", session=local, generation=provider_of(conn, local)["generation"])
            assert same["ok"] == 1 and same["kind"] == "local", same
            wait_for(lambda: len(server.bodies) >= 2 and provider_of(conn, same["session"])["activity"] == "idle", timeout=20)
            back = moved_to(conn, same["session"], "codex")
            wait_for(lambda: any("It ran in a local model until now" in line for line in lines(log, back)), timeout=20)
        finally:
            host.stop()
            server.close()


def test_a_session_without_a_name_gets_one_in_the_way_the_person_names_the_others_and_a_pinned_bot_stays():
    with private_dir() as directory:
        projects = Path(directory) / "projects"
        host, log = three_programs(directory)
        try:
            conn = Conn(host.socket)

            def unnamed(folder):
                (projects / folder).mkdir(parents=True)
                made = conn.call(op="session.create", kind="claude", cwd=str(projects / folder))
                person_says(conn, made["session"], made["generation"], "fix the build")
                wait_for(lambda: any("echo: fix the build" in line for line in lines(log, made["session"])), timeout=20)
                return made
            made = unnamed("17_lico")
            assert conn.call(op="session.renew", session=made["session"], generation=made["generation"])["name"] == "Lico", "nothing to learn from: the project of its folder"
            for folder, name in (("03_word_list", "My-WordList-Review"), ("SEG_eyes", "My-SEG-Review")):
                (projects / folder).mkdir()
                assert conn.call(op="session.create", kind="claude", cwd=str(projects / folder), name=name)["ok"] == 1
            made = unnamed("21_garden")
            assert conn.call(op="session.renew", session=made["session"], generation=made["generation"], kind="agy")["name"] == "My-Garden-Review"
            (projects / "bot").mkdir()
            pinned = conn.call(op="bot.pin", dir=str(projects / "bot"), kind="claude")
            person_says(conn, pinned["session"], provider_of(conn, pinned["session"])["generation"], "fix the build")
            wait_for(lambda: any("echo: fix the build" in line for line in lines(log, pinned["session"])), timeout=20)
            refused = conn.call(op="session.renew", session=pinned["session"], generation=provider_of(conn, pinned["session"])["generation"], kind="codex")
            assert refused["error"] == "bot_pinned" and provider_of(conn, pinned["session"])["state"] == "running", refused
        finally:
            host.stop()
