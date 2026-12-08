"""M27-P01: `lico project ...` and `lico board ...` through the real executables (a real host with its own state folder, the real command). What the Rust tests prove inside the store (the
triggers, the versions, the search, the project map) is not repeated; here the doors are: the command line builds what the socket takes, the socket answers it, `POST /v1` refuses every board
operation, no command answers a card, a purge is asked for at a terminal only, and what was written survives the end of the host (also when it is killed)."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir

from tests.test_host_control import _http
from tests.test_terminal_cli import host_in

ENV = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": "/CANARY-no-home"}


def lico(host, *args, cwd=None, timeout=30):
    """`lico ...` against the host: (exit code, standard output, standard error); standard input is closed, as for a script."""
    done = subprocess.run([str(LICO), "--socket", host.socket, *args], env=ENV, capture_output=True, text=True, timeout=timeout, cwd=cwd, stdin=subprocess.DEVNULL)
    return done.returncode, done.stdout, done.stderr


def ok(host, *args, cwd=None):
    code, out, err = lico(host, *args, cwd=cwd)
    assert code == 0, (args, code, out, err)
    return json.loads(out)


def repo_named(directory: str, name: str) -> Path:
    work = Path(directory) / "work" / name
    (work / ".git").mkdir(parents=True)
    return work


def repo(directory: str) -> Path:
    return repo_named(directory, "repo")


def test_a_card_is_made_read_searched_and_refused_when_stale_through_the_command_line():
    with private_dir() as directory:
        host, _ = host_in(directory)
        try:
            work = repo(directory)
            (work / "src").mkdir()
            before = sorted(p.name for p in work.iterdir())
            shown = ok(host, "project", "show", cwd=work / "src")
            assert shown["ok"] == 1 and shown["dir"] == str(work.resolve()) and shown["dir_missing"] is False, "the project is the git root, found from a folder below it"
            project = shown["project"]
            assert ok(host, "project", "show", cwd=work)["project"] == project, "the same project from the root"
            made = ok(host, "board", "card", "put", "Deploy the staging build?", "--body", "결정을 기다립니다", "--options", '["yes","no"]', "--asker", "s1", cwd=work)
            assert (made["card"], made["ver"], made["state"], made["options"]) == (1, 1, "open", ["yes", "no"]), made
            changed = ok(host, "board", "card", "put", "Deploy the staging build now?", "--body", "결정을 기다립니다", "--card", "1", "--ver", "1", cwd=work)
            assert changed["ver"] == 2
            code, out, _ = lico(host, "board", "card", "put", "late", "--card", "1", "--ver", "1", cwd=work)
            assert code == 2 and json.loads(out)["error"] == "stale", "a change at an older version is refused"
            assert ok(host, "board", "card", "1", cwd=work)["title"] == "Deploy the staging build now?"
            first = ok(host, "board", "search", "staging", cwd=work)["hits"][0]
            assert (first["kind"], first["reference"]) == ("card", "1"), first
            assert len(ok(host, "board", "search", "결정", cwd=work)["hits"]) == 1, "a Korean word is found with an ending joined to it"
            assert ok(host, "board", "note", "put", "plan", "first", cwd=work)["ver"] == 1
            assert ok(host, "board", "note", "plan", "--project", project)["text"] == "first", "a project can be named instead of a folder"
            assert ok(host, "board", "check", cwd=work)["result"] == ["ok"]
            counts = ok(host, "board", "show", cwd=work)
            assert (counts["cards"], counts["open"], counts["answers"], counts["notes"]) == (1, 1, 0, 1), counts
            assert sorted(p.name for p in work.iterdir() if p.name != "src") == [n for n in before if n != "src"], "nothing of the board is written in the project folder"
        finally:
            host.stop()


def test_no_command_answers_a_card_and_a_usage_error_is_one_and_a_refusal_is_two():
    with private_dir() as directory:
        host, _ = host_in(directory)
        try:
            work = repo(directory)
            ok(host, "board", "card", "put", "Which?", cwd=work)
            for bad in (["board", "answer", "1", "A"], ["board", "decide", "1"], ["board", "card", "answer", "1"], ["board"], ["board", "cards", "--limit", "x"], ["project", "move", "x"], ["project"]):
                code, out, err = lico(host, *bad, cwd=work)
                assert code == 1 and out == "" and "board" in err + "project", (bad, code, out, err)
            code, out, _ = lico(host, "board", "card", "9", cwd=work)
            assert code == 2 and json.loads(out)["error"] == "unknown_project_or_card"
            assert ok(host, "board", "show", cwd=work)["answers"] == 0
            caps = Conn(host.socket).call(op="capabilities")
            assert not [op for op in caps["ops"] if op.startswith(("board.", "project.")) and ("answer" in op or "decide" in op)]
        finally:
            host.stop()


def test_the_http_door_refuses_every_board_operation_and_the_socket_takes_them():
    with private_dir() as directory:
        host, token = host_in(directory)
        try:
            auth = {"Authorization": f"Bearer {token}", "Content-Type": "application/json"}
            work = repo(directory)
            project = ok(host, "project", "show", cwd=work)["project"]
            caps = Conn(host.socket).call(op="capabilities")
            valid = {
                "project.show": {"dir": str(work)},
                "project.move": {"project": project, "dir": str(work)},
                "board.show": {"project": project},
                "board.cards": {"project": project},
                "board.card.get": {"project": project, "card": 1},
                "board.card.put": {"project": project, "title": "t"},
                "board.card.withdraw": {"project": project, "card": 1, "ver": 1},
                "board.note.get": {"project": project, "key": "k"},
                "board.note.put": {"project": project, "key": "k", "text": "t"},
                "board.search": {"project": project, "query": "t"},
                "board.check": {"project": project},
                "board.aside": {"project": project, "confirm": project},
                "board.purge": {"project": project, "confirm": project},
            }
            for op, fields in valid.items():
                assert op in caps["ops"] and op in caps["socket_only_ops"], op
                status, body = _http(host.http_port, "POST", "/v1", auth, json.dumps({"op": op, **fields}).encode())
                assert body.get("ok") != 1 and body.get("error") == "bad_request", (op, status, body)
            assert ok(host, "board", "show", cwd=work)["cards"] == 0, "the refused door changed nothing, and the board is still there"
        finally:
            host.stop()


def test_a_purge_or_an_aside_is_asked_for_at_a_terminal_by_typing_the_id_and_a_script_cannot_do_it():
    with private_dir() as directory:
        host, _ = host_in(directory)
        try:
            work = repo(directory)
            project = ok(host, "project", "show", cwd=work)["project"]
            ok(host, "board", "card", "put", "kept", cwd=work)
            for verb in ("purge", "aside"):
                code, out, err = lico(host, "board", verb, "--project", project, cwd=work)
                assert code == 1 and out == "" and "terminal" in err, (verb, code, out, err)
            assert ok(host, "board", "show", cwd=work)["cards"] == 1, "nothing was purged by a command with no terminal"
            conn = Conn(host.socket)
            assert conn.call(op="board.purge", project=project, confirm="ba9876543210").get("ok") != 1, "the id must be named twice, the same"
            assert conn.call(op="board.purge", project=project, confirm=project)["purged"] is True
            code, out, _ = lico(host, "board", "show", "--project", project, cwd=work)
            assert code == 2 and json.loads(out)["error"] == "unknown_project_or_card"
        finally:
            host.stop()


def test_what_was_written_survives_the_end_of_the_host_also_when_it_is_killed_and_a_moved_folder_is_the_same_project():
    with private_dir() as directory:
        host, _ = host_in(directory)
        work = repo(directory)
        try:
            shown = ok(host, "project", "show", cwd=work)
            project, left = shown["project"], shown["dir"]
            for n in range(25):
                ok(host, "board", "card", "put", f"card number {n}", cwd=work)
            ok(host, "board", "note", "put", "plan", "kept", cwd=work)
        finally:
            host.stop()                               # killed: no goodbye, no flush the host could do
        host, _ = host_in(directory)
        try:
            assert ok(host, "board", "check", cwd=work)["result"] == ["ok"]
            counts = ok(host, "board", "show", cwd=work)
            assert counts["cards"] == 25 and counts["events"] == 25, f"every card the host acknowledged is there with its event: {counts}"
            assert len(ok(host, "board", "search", "number", "--limit", "100", cwd=work)["hits"]) == 25
            moved = work.parent / "renamed"
            work.rename(moved)
            same = ok(host, "project", "move", project, str(moved), cwd=moved)
            assert same["project"] == project and same["from"] == left and same["already"] is False, same
            assert ok(host, "project", "show", cwd=moved)["former"] == [same["from"]]
            assert ok(host, "board", "show", cwd=moved)["cards"] == 25, "the board follows the project to its new folder"
            other = repo_named(directory, "other")
            ok(host, "project", "show", cwd=other)
            code, out, _ = lico(host, "project", "move", project, str(other), cwd=moved)
            assert code == 2 and json.loads(out)["error"] == "project_exists", "a folder that is another project's is refused and nothing changes"
            assert ok(host, "project", "show", cwd=moved)["project"] == project
        finally:
            host.stop()
