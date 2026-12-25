"""M11-P02, M31-P02, M31-P02a: a chat that another program is writing right now is listed as `running elsewhere` and cannot be resumed from Lico (SES-07: a running external process is
never adopted), `New` stays allowed, and an empty Resume says where the other chats of the folder are. Signals: a same-user `claude`/`codex` process that is not one of this
host's own names the session id (on its command line, or in the record Claude Code keeps of it) or runs in the chat's folder (any such process while the chat was written in
the last 180 s, later only one that started no later than the chat's last write, and never one whose own record names another conversation); and the write of the last 180 s
alone only while a writer cannot be ruled out. A chat whose writer has ended is free at once, and a conversation named with no account is continued in the home that keeps it.
M31-P02a: a `claude` process in the chat's folder that keeps its records in another home is asked which home, by two names of its environment.
Fake provider processes (a script named `claude`), synthetic homes and records, mocked providers: no real terminal or home of the owner is looked at. The first test expects
that every `claude` process of this user on the machine can be read (its folder and its command line), as the rule itself asks."""

from __future__ import annotations

import json
import os
import subprocess
import time
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli, start
from lico_measure.rig import private_dir
from lico_protocol import v1
from tests.account_helpers import account, environ_of
from tests.domain_helpers import _seed_claude_jsonl
from tests.adapter_helpers import argv_of
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import claude_args


def _fake_claude(root: Path, name: str = "claude") -> str:
    """A program that /proc names `claude`, or `name` (a script is named after its file), and that waits, a second at a time, for up to ten minutes; it ignores its arguments."""
    bindir = root / "fakebin"
    bindir.mkdir(exist_ok=True)
    target = bindir / name
    target.write_text("#!/bin/sh\ni=0\nwhile [ $i -lt 600 ]; do sleep 1; i=$((i+1)); done\n")
    target.chmod(0o755)
    return str(target)


def _here() -> str:
    """Where the pid numbers of this machine count, as Claude Code writes it into its records."""
    return f"linux:{Path('/etc/machine-id').read_text().strip()}:{os.readlink('/proc/self/ns/pid')}"


def _start_of(pid: int) -> str:
    return Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[19]


def _record(home: Path, pid: int, session: str, start: str, domain: str) -> None:
    """The record Claude Code keeps of one of its processes, `<home>/sessions/<pid>.json` (the fields this host reads, as 2.1.358 writes them)."""
    path = home / "sessions" / f"{pid}.json"
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    path.write_text(json.dumps({"pid": pid, "sessionId": session, "procStart": start, "pidDomain": domain, "kind": "interactive", "status": "idle"}))


def _host(directory: str, root: Path, env: dict | None = None):
    home = root / "synthetic-home"
    home.mkdir(mode=0o700, exist_ok=True)
    c_args, c_rec = claude_args(root)
    base = {"HOME": str(home), "CLAUDE_CONFIG_DIR": str(home / ".claude"), "CODEX_HOME": str(home / ".codex"), **(env or {})}
    host, log = start(directory, extra=["--text", "--state-dir", str(root / "state"), *c_args], sessions=0, producing=0, env_overrides=base)
    return host, log, home, c_rec


def _chat(root: Path, acc: str, sid: str, proj: Path, mtime: float, title: str = "task") -> None:
    path = _seed_claude_jsonl(root / "state" / "accounts" / acc / "claude", "p", sid, str(proj), f"{title} {sid}", "answer", int(mtime))
    os.utime(path, (mtime, mtime))


def _items(conn: Conn, proj: Path, acc: str, **extra) -> dict:
    reply = conn.call(op="session.chats", cwd=str(proj), account=acc, limit=100, **extra)
    assert reply["ok"] == 1 and v1.validate_response("session.chats", reply) == [], reply
    return {i["provider_session"]: i for i in reply["items"]}


def test_a_chat_written_a_moment_ago_is_free_once_its_writer_has_ended_and_refused_while_a_writer_cannot_be_ruled_out():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, _home, c_rec = _host(directory, root)
        try:
            conn = Conn(host.socket)
            acc = account(conn, "ClaudeWork", "claude")
            claude_home = root / "state" / "accounts" / acc / "claude"
            now = time.time()
            for sid in ("cl-fresh", "cl-far", "cl-left"):
                _chat(root, acc, sid, proj, now - 5)
            _chat(root, acc, "cl-old", proj, now - 3600)
            _record(claude_home, 4242, "cl-far", "777", "linux:another-machine:pid:[4026531836]")  # a program on a machine that shares this home holds it
            ended = subprocess.Popen(["true"])
            ended.wait()
            _record(claude_home, ended.pid, "cl-left", "1", _here())                              # a program that was killed left its record behind
            items = _items(conn, proj, acc)
            assert (items["cl-fresh"]["running_elsewhere"], items["cl-fresh"]["live_reason"]) == (False, None), "its writer has ended: no three minutes to wait"
            assert (items["cl-far"]["running_elsewhere"], items["cl-far"]["live_reason"]) == (True, "recent_write"), items["cl-far"]
            assert (items["cl-left"]["running_elsewhere"], items["cl-left"]["live_reason"]) == (False, None), "a record whose process has ended holds nothing"
            assert (items["cl-old"]["running_elsewhere"], items["cl-old"]["live_reason"]) == (False, None), items["cl-old"]

            # a tab of ours that holds the old chat is Lico's own: a write to its transcript is not "elsewhere"
            made = conn.call(op="session.create", kind="claude", account=acc, cwd=str(proj), mode="auto", resume_id="cl-old")
            assert made["ok"] == 1, made
            wait_for(lambda: any("cl-old" in av for av in argv_of(c_rec)))
            path = claude_home / "projects" / "p" / "cl-old.jsonl"
            os.utime(path, (time.time(), time.time()))
            again = _items(conn, proj, acc)["cl-old"]
            assert again["open_session"] == made["session"] and again["running_elsewhere"] is False, again
        finally:
            host.stop()


def test_a_provider_process_marks_the_chats_it_can_be_writing_by_id_or_by_folder_and_start_time():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        other = (root / "other").resolve()
        for d in (proj, other):
            d.mkdir(mode=0o700)
        host, _log, _home, _c = _host(directory, root, env={"LICO_LIVE_WRITE_SECS": "0"})  # the recent-write signal is off here: the process signal alone
        procs = []
        try:
            conn = Conn(host.socket)
            acc = account(conn, "ClaudeWork", "claude")
            base = time.time()
            _chat(root, acc, "cl-before", proj, base - 3600)   # older than any process: a closed chat
            _chat(root, acc, "cl-named", proj, base - 3600)    # a process is told to resume it
            assert {i["running_elsewhere"] for i in _items(conn, proj, acc).values()} == {False}, "no process yet: nothing is live"

            fake = _fake_claude(root)
            procs.append(subprocess.Popen([fake], cwd=proj))                                    # a terminal in the folder
            procs.append(subprocess.Popen([fake, "--resume", "cl-named"], cwd=other))           # a terminal that names a chat
            _chat(root, acc, "cl-after", proj, int(time.time()))  # written in the second the terminal started: after it, as a chat of that terminal is
            time.sleep(1.2)  # the write signal is off (window 0) and compares whole seconds: let this write be a second old
            live = wait_for(lambda: (i := _items(conn, proj, acc)) and i["cl-after"]["running_elsewhere"] and i["cl-named"]["running_elsewhere"] and i)  # the list of processes is kept for 2 s
            assert live["cl-after"]["live_reason"] == "process_in_folder", live["cl-after"]
            assert live["cl-named"]["live_reason"] == "process_has_session", live["cl-named"]
            assert (live["cl-before"]["running_elsewhere"], live["cl-before"]["live_reason"]) == (False, None), "a closed chat of the same folder stays free"

            # the program's own record says which conversation the terminal in the folder holds: that one is its chat, and the other chats of the folder are free of it
            _record(root / "state" / "accounts" / acc / "claude", procs[0].pid, "cl-before", _start_of(procs[0].pid), _here())
            told = _items(conn, proj, acc)
            assert (told["cl-before"]["running_elsewhere"], told["cl-before"]["live_reason"]) == (True, "process_has_session"), told["cl-before"]
            assert (told["cl-after"]["running_elsewhere"], told["cl-after"]["live_reason"]) == (False, None), "the terminal holds another conversation"
            assert told["cl-named"]["live_reason"] == "process_has_session", told["cl-named"]

            for p in procs:
                p.kill()
                p.wait()
            procs.clear()
            wait_for(lambda: {i["running_elsewhere"] for i in _items(conn, proj, acc).values()} == {False})
        finally:
            for p in procs:
                p.kill()
                p.wait()
            host.stop()


def test_a_live_chat_cannot_be_resumed_by_id_or_as_the_latest_and_it_resumes_at_once_when_its_writer_has_ended():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, _home, c_rec = _host(directory, root)
        terminal = None
        try:
            conn = Conn(host.socket)
            acc = account(conn, "ClaudeWork", "claude")
            written = time.time() - 2
            _chat(root, acc, "cl-live", proj, written)
            _chat(root, acc, "cl-closed", proj, written - 3600)
            terminal = subprocess.Popen([_fake_claude(root), "-c"], cwd=proj)  # "claude -c" in the folder, started after the write: it may hold the latest chat
            base = dict(op="session.create", kind="claude", account=acc, cwd=str(proj), mode="auto")
            by_id = wait_for(lambda: (r := conn.call(**base, resume_id="cl-live")) and r["ok"] == 0 and r)  # the list of processes is kept for 2 s
            assert by_id["error"] == "chat_running_elsewhere", by_id
            latest = conn.call(**base, resume_latest=True)
            assert latest["ok"] == 0 and latest["error"] == "chat_running_elsewhere", "the latest is live: not a silent pick of an older chat"
            assert len(argv_of(c_rec)) == 0, "nothing was started by the refusals"
            fresh = conn.call(**base)
            assert fresh["ok"] == 1, "New stays allowed"
            got = json.loads(cli(host, "chat", "latest", "--cwd", str(proj), "--account", acc).stdout)
            assert got["items"][0]["provider_session"] == "cl-live" and (got["items"][0]["running_elsewhere"], got["items"][0]["live_reason"]) == (True, "process_in_folder"), got
            closed = conn.call(**base, resume_id="cl-closed")
            assert closed["ok"] == 1, "a closed chat of the same folder resumes: it is older than the terminal"
            wait_for(lambda: any("cl-closed" in av for av in argv_of(c_rec)))

            terminal.kill()
            terminal.wait()
            resumed = wait_for(lambda: (r := conn.call(**base, resume_id="cl-live")) and r["ok"] == 1 and r)
            assert time.time() - written < 60, "it opened while its last write was seconds old: nothing waited the 180 s out"
            wait_for(lambda: any("cl-live" in av for av in argv_of(c_rec)))
            assert resumed["session"] != closed["session"]
        finally:
            if terminal is not None:
                terminal.kill()
                terminal.wait()
            host.stop()


def test_a_claude_process_that_keeps_its_records_in_another_home_is_told_by_the_home_its_environment_names():
    """M31-P02a (OD-243, A): a Claude Code of another program may use a home of its own that shares the conversations and keeps its records apart. Which home is written only in
    the environment it was started with; the host reads that of a `claude` process in the chat's folder, and from that home only the process's own record."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        profile = root / "profile-home"  # the home of the other program: its records are here, the conversations in the account's home
        host, log, _home, _c = _host(directory, root)
        holder = None
        try:
            conn = Conn(host.socket)
            acc = account(conn, "ClaudeWork", "claude")
            now = time.time()
            _chat(root, acc, "cl-held", proj, now - 5)
            _chat(root, acc, "cl-ended", proj, now - 4)      # of a session that ended a moment ago, in the same folder
            _chat(root, acc, "cl-resumed", proj, now - 3600)  # an old one, which the program may take up again with its own command
            canary = "a-value-of-another-name-that-is-read-by-nobody"
            holder = subprocess.Popen([_fake_claude(root)], cwd=proj, env={"PATH": "/usr/bin:/bin", "HOME": str(root / "no-home"), "CLAUDE_CONFIG_DIR": str(profile), "A_KEY_OF_THE_PROGRAM": canary}, start_new_session=True)  # a group of its own, so that the script goes with the `sleep` it waits in
            by_folder = wait_for(lambda: (i := _items(conn, proj, acc)) and i["cl-ended"]["running_elsewhere"] and i)  # the list of processes is kept for 2 s
            assert {by_folder[sid]["live_reason"] for sid in ("cl-held", "cl-ended")} == {"process_in_folder"}, "no record of it yet: its folder is all that is known"
            assert by_folder["cl-resumed"]["running_elsewhere"] is False, by_folder["cl-resumed"]

            _record(profile, holder.pid, "cl-held", _start_of(holder.pid), _here())
            told = _items(conn, proj, acc)
            assert (told["cl-held"]["running_elsewhere"], told["cl-held"]["live_reason"]) == (True, "process_has_session"), told["cl-held"]
            assert (told["cl-ended"]["running_elsewhere"], told["cl-ended"]["live_reason"]) == (False, None), "the program of the folder holds another conversation"
            again = conn.call(op="session.create", kind="claude", account=acc, cwd=str(proj), mode="auto", resume_id="cl-ended")
            assert again["ok"] == 1, again
            refused = conn.call(op="session.create", kind="claude", account=acc, cwd=str(proj), mode="auto", resume_id="cl-held")
            assert refused["ok"] == 0 and refused["error"] == "chat_running_elsewhere", refused

            _record(profile, holder.pid, "cl-resumed", _start_of(holder.pid), _here())  # the program took up the old conversation: no command line and no write says so
            moved = _items(conn, proj, acc)
            assert (moved["cl-resumed"]["running_elsewhere"], moved["cl-resumed"]["live_reason"]) == (True, "process_has_session"), moved["cl-resumed"]
            assert moved["cl-held"]["running_elsewhere"] is False, moved["cl-held"]

            _record(profile, holder.pid + 1, "cl-held", _start_of(holder.pid), _here())  # a record of another process says nothing of this one
            (profile / "sessions" / f"{holder.pid}.json").unlink()
            assert _items(conn, proj, acc)["cl-held"]["live_reason"] == "process_in_folder", "its own record is gone: the folder again"

            kept = [path for folder in (root / "state", log) for path in folder.rglob("*") if path.is_file()]
            assert kept and not any(word in path.read_bytes() for path in kept for word in (canary.encode(), b"profile-home", b"no-home")), "nothing of that environment is written by the host"
        finally:
            if holder:
                os.killpg(holder.pid, 9)  # the group this test made for its own child, above
                holder.wait()
            host.stop()


def test_a_conversation_named_with_no_account_is_continued_in_the_home_that_keeps_it():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, home, c_rec = _host(directory, root)
        try:
            conn = Conn(host.socket)
            acc = account(conn, "ClaudeWork", "claude")  # the first account of a provider is its default: where a session with no account named goes
            before = time.time() - 3600
            _chat(root, acc, "cl-of-the-account", proj, before)
            _seed_claude_jsonl(home / ".claude", "p", "cl-of-the-own-home", str(proj), "work from before Lico", "answer", int(before))
            base = dict(op="session.create", kind="claude", cwd=str(proj), mode="auto")

            own = conn.call(**base, resume_id="cl-of-the-own-home")
            assert own["ok"] == 1, own
            wait_for(lambda: any("cl-of-the-own-home" in av for av in argv_of(c_rec)))
            env = environ_of(None, conn, own["session"])
            assert (env["HOME"], env["CLAUDE_CONFIG_DIR"]) == (str(home), str(home / ".claude")), "it runs in the home that keeps it, with no account named"
            assert not any(acc in value for value in env.values()), "nothing of the default account"

            for sid in ("cl-of-the-account", "cl-of-no-home"):  # the default account's own conversation, and one no home of this machine keeps: the rule of a new session
                made = conn.call(**base, resume_id=sid)
                assert made["ok"] == 1, made
                wait_for(lambda: any(sid in av for av in argv_of(c_rec)))
                assert acc in environ_of(None, conn, made["session"])["CLAUDE_CONFIG_DIR"], sid
        finally:
            host.stop()


def _answers_of(path: Path, *models: str) -> None:
    """Adds an answer of each model to a record, as Claude Code writes them, and leaves the time of the record as it was."""
    mtime = path.stat().st_mtime
    with path.open("a") as record:
        for model in models:
            record.write(json.dumps({"type": "assistant", "message": {"role": "assistant", "model": model, "content": [{"type": "text", "text": "ok"}]}}) + "\n")
    os.utime(path, (mtime, mtime))


def test_a_conversation_that_is_taken_over_goes_on_with_the_model_it_last_ran_on_unless_one_is_chosen():
    """M31-P03."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, home, c_rec = _host(directory, root)
        try:
            conn = Conn(host.socket)
            acc = account(conn, "ClaudeWork", "claude")
            before, of_account = int(time.time() - 3600), root / "state" / "accounts" / acc / "claude"
            _answers_of(_seed_claude_jsonl(of_account, "p", "cl-switched", str(proj), "began on one model", "answer", before), "claude-first-1", "claude-second-2", "<synthetic>")
            _answers_of(_seed_claude_jsonl(of_account, "p", "cl-chosen", str(proj), "the person chooses", "answer", before), "claude-second-2")
            _seed_claude_jsonl(of_account, "p", "cl-names-none", str(proj), "a record that names no model", "answer", before)
            _answers_of(_seed_claude_jsonl(home / ".claude", "p", "cl-of-the-own-home", str(proj), "work from before Lico", "answer", before), "claude-third-3")
            base, shown = dict(op="session.create", kind="claude", cwd=str(proj), mode="auto"), {}

            def started(sid: str, **more) -> list:
                made = conn.call(**base, resume_id=sid, **more)
                assert made["ok"] == 1, made
                shown[sid] = conn.call(op="session.choices", session=made["session"])["model"]
                return wait_for(lambda: next((av for av in argv_of(c_rec) if sid in av), None))

            argv = started("cl-switched", account=acc)
            assert argv[argv.index("--model") + 1] == "claude-second-2", "the last answer of the conversation itself, not a line the program made up"
            assert "model" not in conn.call(op="session.options")["last"], "what the new-session form offers again is what the person chose, and he chose none"
            argv = started("cl-chosen", account=acc, model="opus")
            assert argv[argv.index("--model") + 1] == "opus" and conn.call(op="session.options")["last"]["model"] == "opus", "a model the person chose stays"
            assert "--model" not in started("cl-names-none", account=acc), "a record that names none: the program's own default"
            argv = started("cl-of-the-own-home")
            assert argv[argv.index("--model") + 1] == "claude-third-3", "a conversation of the person's own home, found with no account named"
            assert shown == {"cl-switched": "default", "cl-chosen": "opus", "cl-names-none": "default", "cl-of-the-own-home": "default"}, "the choice of the session is what the person chose"
        finally:
            host.stop()


def test_an_empty_resume_says_how_many_chats_of_the_folder_are_under_other_accounts_and_homes_and_names_no_title():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, home, c_rec = _host(directory, root)
        try:
            conn = Conn(host.socket)
            empty = account(conn, "Empty", "claude")
            busy = account(conn, "Busy", "claude")
            now = time.time()
            _chat(root, busy, "cl-b1", proj, now - 4000, "busy one")
            _chat(root, busy, "cl-b2", proj, now - 5000, "busy two")
            _seed_claude_jsonl(home / ".claude", "p", "cl-nat-1", str(proj), "native secret title", "answer", int(now - 6000))
            # the default home is not chosen: no chat of it is listed, but the hint may count it
            reply = conn.call(op="session.chats", cwd=str(proj), account=empty, others=True)
            assert reply["ok"] == 1 and reply["items"] == [] and v1.validate_response("session.chats", reply) == [], reply
            assert reply["others"]["total"] == 3, reply
            assert [(o["label"], o["chats"]) for o in reply["others"]["by_account"]] == [("Busy", 2), ("Native (~/.claude)", 1)], reply
            assert "title" not in json.dumps(reply["others"]) and "secret" not in json.dumps(reply), "counts only"
            # an account that has chats gets no hint, and it is only asked for when wanted
            assert "others" not in conn.call(op="session.chats", cwd=str(proj), account=busy, others=True)
            assert "others" not in conn.call(op="session.chats", cwd=str(proj), account=empty)

            # `--resume-latest` on the empty account says which case it was and where the others are
            made = conn.call(op="session.create", kind="claude", account=empty, cwd=str(proj), mode="auto", resume_latest=True)
            assert made["ok"] == 1 and made["resumed"] is False and made["others"]["total"] == 3, made
            assert "3 chats of this folder" in made["note"] and "other accounts" in made["note"], made["note"]
            assert v1.validate_response("session.create", made) == [], made
        finally:
            host.stop()
