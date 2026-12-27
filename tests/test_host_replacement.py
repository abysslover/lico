"""The window brings the host to its own build and keeps the sessions (M02-P01-S04): an older host is stopped and replaced by itself, the sessions that
were alive are resumed under a new generation, and a disconnected session can be resumed from the window. The provider is the codex simulator behind a
`codex` script on the PATH of host and window, so the new host that the window starts uses it too."""

import json
import os
import sys
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn, start
from lico_measure.rig import private_dir

from tests.gui_helpers import menu_reveal, open_form
from tests.adapter_helpers import CLAUDE_FIXTURE, CLAUDE_SIM, CODEX_FIXTURE as FIXTURE, CODEX_SIM as SIM, new_claude, sent_users, user_text, wait_for
from tests.test_agy_session import new_agy, simulator_args
from tests.test_stale_host import alive, fnv, older_build, status as status_now

STOPPED = ["--no-renew"]    # a host that is stopped and started anew, as every one was before M31-P12 (and as one is that cannot become another build in place)


def restarted(old, n=None):
    """The notice of a restart: both builds by the first eight digits of their ids (the old one is "an older build" when that host had no id); `n` adds the count."""
    head = f"Restarted the host (new build {fnv(LICO)[:8]}, was {old[:8] if old else 'an older build'})"
    return head if n is None else f"{head}; resumed {n} sessions."


def fake_codex(directory):
    """A directory with a `codex` that is the simulator."""
    folder = Path(directory) / "bin"
    folder.mkdir()
    script = folder / "codex"
    script.write_text(f'#!/bin/sh\nexec {sys.executable} -I {SIM} --received {directory}/received.jsonl --fixture {FIXTURE} "$@"\n')
    script.chmod(0o755)
    return str(folder)


def fake_claude(directory):
    """A directory with a `claude` that is the simulator, and the file it writes what it received into."""
    folder, received = Path(directory) / "bin", Path(directory) / "claude_received.txt"
    folder.mkdir()
    script = folder / "claude"
    script.write_text(f'#!/bin/sh\nexec {sys.executable} -I {CLAUDE_SIM} --received {received} --fixture {CLAUDE_FIXTURE} "$@"\n')
    script.chmod(0o755)
    return str(folder), received


def status(w):
    """The host's status; empty while no host answers (between the old host's end and the new one's start)."""
    try:
        return status_now(w)
    except ValueError:
        return {}


def sessions_of(w):
    return {s["session"]: s for s in status(w)["sessions"]}


def registered(w):
    try:
        return {e["session"]: e for e in json.loads((Path(w.directory) / "state" / "lico" / "registry" / "sessions.json").read_text())["sessions"]}
    except (OSError, ValueError, KeyError):
        return {}


def make_sessions(count, crashed=0, **extra):
    """Before the window starts: `count` running codex sessions on the first host, and then `crashed` more whose provider has gone."""
    def hook(w):
        conn = Conn(w.socket)
        w.made = [conn.call(op="session.create", kind="codex", **extra) for _ in range(count)]
        w.crashed = [conn.call(op="session.create", kind="codex", **extra) for _ in range(crashed)]
        for m in w.crashed:
            conn.call(op="input", session=m["session"], generation=m["generation"], request_id="c-1", text="crash")
        wait_for(lambda: all(registered(w).get(m["session"], {}).get("provider_session") for m in w.made + w.crashed), timeout=15)
        wait_for(lambda: all(sessions_of(w)[m["session"]]["state"] == "disconnected" for m in w.crashed), timeout=15)
    return hook


def test_a_window_of_a_newer_build_replaces_the_host_by_itself_and_resumes_the_sessions_that_were_alive():
    with private_dir() as directory:
        def hook(w):
            make_sessions(2, crashed=1)(w)
            w.providers_before = children_of(w.old_pid)                              # the old host's provider processes, by pid
            assert len(w.providers_before) >= 2
        with ProductWindow(host_binary=older_build(directory), host_args=STOPPED, path_prefix=fake_codex(directory), before_window=hook) as w:
            old = w.old_pid
            wait_for(lambda: (s := status(w)) and s.get("pid") != old and s.get("build") == fnv(LICO), timeout=30)
            assert not alive(old)                                                    # asked over its socket, not killed by name
            alive_ids = [m["session"] for m in w.made]
            wait_for(lambda: all(sessions_of(w).get(i, {}).get("state") == "running" for i in alive_ids), timeout=30)
            found = sessions_of(w)
            for m in w.made:
                assert found[m["session"]]["generation"] == m["generation"] + 1      # a new generation: everything aimed at the old run is stale
            gone = w.crashed[0]
            assert found[gone["session"]]["state"] == "disconnected" and found[gone["session"]]["generation"] == gone["generation"]   # it stays as it was
            wait_for(lambda: header_has(w, restarted(fnv(w.host_binary), 2)), timeout=15)
            # no provider of the old host is left; the new host's providers are exactly those of the two resumed sessions
            wait_for(lambda: not any(alive(pid) for pid in w.providers_before), timeout=10)
            assert len(children_of(status(w)["pid"])) == 2
            # the resumed sessions work, and their history carries on
            conn = Conn(w.socket)
            for m in w.made:
                conn.call(op="input", session=m["session"], generation=m["generation"] + 1, request_id="after", text="after the update")
            wait_for(lambda: all(any("echo: after the update" in line[1] for line in conn.call(op="snapshot", session=m["session"])["lines"]) for m in w.made), timeout=15)


def updated(old, n):
    """The notice of a host that became this build in place: `n` sessions never stopped."""
    return f"Updated the host (new build {fnv(LICO)[:8]}, was {old[:8]}); {n} session{'s go' if n != 1 else ' goes'} on."


def renew(conn, to=LICO, **over):
    return conn.call(**{"op": "host.renew", "build": conn.call(op="status")["build"], "exe": str(to), "to": fnv(to), **over})


def lines_of(conn, session):
    return [line[1] for line in conn.call(op="snapshot", session=session)["lines"]]


def test_a_host_becomes_the_newer_build_in_place_and_every_program_goes_on_with_its_turn_and_its_approval():
    with private_dir() as directory:
        def hook(w):
            make_sessions(3, mode="default")(w)
            conn = Conn(w.socket)
            slow, asks, _ = w.made
            conn.call(op="input", session=slow["session"], generation=slow["generation"], request_id="t-1", text="slow:40")
            conn.call(op="input", session=asks["session"], generation=asks["generation"], request_id="t-2", text="fixture")
            wait_for(lambda: sessions_of(w)[slow["session"]].get("activity") == "working" and sessions_of(w)[asks["session"]].get("approvals"), timeout=15)
            w.programs = sorted(children_of(w.old_pid))
            assert len(w.programs) == 3
        with ProductWindow(host_binary=older_build(directory), path_prefix=fake_codex(directory), before_window=hook) as w:
            wait_for(lambda: status(w).get("build") == fnv(LICO), timeout=30)
            wait_for(lambda: header_has(w, updated(fnv(w.host_binary), 3)), timeout=15)
            assert status(w)["pid"] == w.old_pid and sorted(children_of(w.old_pid)) == w.programs, "the same process and the same programs"
            found, conn = sessions_of(w), Conn(w.socket)
            slow, asks, idle = w.made
            assert all(found[m["session"]]["generation"] == m["generation"] and found[m["session"]]["state"] == "running" for m in w.made)
            assert found[slow["session"]]["activity"] == "working", "its turn runs on"
            for prompt in ("run: ls -la", "change files"):                              # the one that waited before the change, and the next one the turn comes to
                waits = wait_for(lambda: [a for a in sessions_of(w)[asks["session"]].get("approvals", []) if a["prompt"].startswith(prompt)], timeout=15)
                assert conn.call(op="approval.answer", session=asks["session"], generation=asks["generation"], approval_id=waits[0]["approval_id"], answer="allow")["ok"] == 1
            wait_for(lambda: all(sessions_of(w)[m["session"]].get("activity") == "idle" for m in w.made), timeout=20)
            again = conn.call(op="input", session=slow["session"], generation=slow["generation"], request_id="t-1", text="slow:40")
            assert again["duplicate"] is True, "an input that was taken before is not taken twice"
            conn.call(op="input", session=idle["session"], generation=idle["generation"], request_id="after", text="after the update")
            wait_for(lambda: any("echo: after the update" in line for line in lines_of(conn, idle["session"])), timeout=15)
            for m in w.made:
                assert not any("provider disconnected" in line or "| restart]" in line for line in lines_of(conn, m["session"]))


def test_a_program_that_stops_in_the_middle_of_a_line_is_started_again_and_the_others_go_on():
    with private_dir() as directory:
        folder, half = fake_codex(directory), Path(directory) / "half"
        script = Path(folder) / "codex"
        half.write_text("")
        # the first program to start waits for the word and then says half a line and nothing more
        script.write_text(script.read_text().replace("exec ", f'if rm {half} 2>/dev/null; then ( while [ ! -e {half}.now ]; do sleep 0.05; done; printf \'{{"half":\' ) & fi\nexec ', 1))

        def hook(w):
            make_sessions(2)(w)
            Path(f"{half}.now").write_text("")
            time.sleep(0.3)                                                             # the half line has no sign of its own that a client could wait for
        with ProductWindow(host_binary=older_build(directory), path_prefix=folder, before_window=hook) as w:
            wait_for(lambda: header_has(w, updated(fnv(w.host_binary), 1)[:-1] + "; 1 session started again."), timeout=30)
            found, (cut, kept) = sessions_of(w), w.made
            assert status(w)["pid"] == w.old_pid and all(found[m["session"]]["state"] == "running" for m in w.made)
            assert found[cut["session"]]["generation"] == cut["generation"] + 1 and found[kept["session"]]["generation"] == kept["generation"]
            assert len(children_of(w.old_pid)) == 2, "the one that was given up is gone"


def test_a_terminal_and_the_tool_connection_and_the_loopback_door_are_the_same_after_the_change():
    import http.client

    with private_dir() as directory:
        extra = [*simulator_args(Path(directory) / "agy_received.txt"), "--claude", sys.executable, "--claude-arg", "-I", "--claude-arg", str(CLAUDE_SIM), "--claude-arg", "--fixture", "--claude-arg", str(CLAUDE_FIXTURE),
                 "--http-port", "auto", "--http-token-file", f"{directory}/token"]
        other = older_build(directory)
        host, log = start(directory, extra=extra, sessions=1, producing=0, history=0)
        try:
            conn = Conn(host.socket)
            sid, generation = new_claude(conn, name="lead")
            (Path(directory) / "work").mkdir()
            agy, first = new_agy(conn, Path(directory) / "work")
            assert conn.call(op="input", session=agy, generation=first, request_id="a-0", text="alpha")["ok"] == 1
            wait_for(lambda: any("echo: alpha" in line for line in lines_of(conn, agy)), timeout=15)
            server = json.loads((Path(directory) / "tools" / f"{sid}.mcp.json").read_text())["mcpServers"]["lico"]      # the double never reads it, so it is still there
            tab = conn.call(op="terminal.open", cwd=directory, shell="/bin/sh")["tab"]
            shown = lambda: conn.call(op="terminal.text", tab=tab, **{"from": [0, 0], "to": [1000, 0]})["text"]
            conn.call(op="terminal.input", tab=tab, text="cd / && printf 'be%s\\n' fore && X=kept\r")
            wait_for(lambda: "before" in shown(), timeout=15)
            token, port = Path(f"{directory}/token").read_text(), host.http_port
            # the measuring session, claude, agy and the shell; a helper that the host starts for a moment is not one of them
            programs = wait_for(lambda: len(now := set(children_of(host.pid))) == 4 and now, timeout=15)
            assert renew(conn, to=other)["renewing"] is True
            conn = wait_for(lambda: answers(host.socket, fnv(other)), timeout=20)
            now = conn.call(op="status")
            assert now["pid"] == host.pid and sorted(s["session"] for s in now["sessions"]) == sorted([sid, agy]), "the measuring session is of no registry: it ended"
            assert len(programs - set(children_of(host.pid))) == 1
            conn.call(op="terminal.input", tab=tab, text="echo $X-$PWD\r")
            wait_for(lambda: "kept-/" in (text := shown()) and "before" in text, timeout=15)
            conn.call(op="input", session=sid, generation=generation, request_id="r-1", text="after")
            wait_for(lambda: any("echo: after" in line for line in lines_of(conn, sid)), timeout=15)
            conn.call(op="input", session=agy, generation=first, request_id="a-1", text="beta")
            wait_for(lambda: any("echo: beta" in line for line in lines_of(conn, agy)), timeout=15)
            tools = http.client.HTTPConnection("127.0.0.1", int(server["url"].split(":")[2].split("/")[0]), timeout=5)
            tools.request("POST", "/mcp", body=json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}), headers={**server["headers"], "Content-Type": "application/json", "Accept": "application/json, text/event-stream"})
            answer = tools.getresponse()
            assert answer.status == 200 and json.loads(answer.read())["result"]["tools"], "the address and the key that the program was started with"
            web = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
            web.request("GET", "/v1/capabilities", headers={"Authorization": f"Bearer {token}"})
            assert web.getresponse().status == 200
            # and once more, from the build that was itself handed the programs
            assert renew(conn, to=LICO)["renewing"] is True
            conn = wait_for(lambda: answers(host.socket, fnv(LICO)), timeout=20)
            wait_for(lambda: "before" in shown(), timeout=15)
            conn.call(op="input", session=sid, generation=generation, request_id="r-2", text="twice")
            wait_for(lambda: any("echo: twice" in line for line in lines_of(conn, sid)), timeout=15)
            assert conn.call(op="host.stop", force=True)["ok"] == 1
            wait_for(lambda: host.proc.poll() is not None and not any(alive(pid) for pid in programs), timeout=10)
        finally:
            host.stop()


def answers(socket, build):
    """A connection to a host of `build` that answers there now."""
    try:
        conn = Conn(socket)
        return conn if conn.call(op="status")["build"] == build else None
    except (OSError, ValueError, KeyError):
        return None


def test_a_renewal_that_cannot_be_done_is_refused_before_anything_is_touched():
    with private_dir() as directory:
        host, log = start(directory, sessions=1, producing=0, history=0)
        try:
            conn = Conn(host.socket)
            before = conn.call(op="status")
            assert before["renews"] == 1
            assert renew(conn, build="0000000000000000")["error"] == "build_changed"
            assert renew(conn, to="/bin/true")["error"] == "option_unavailable"                      # it does not read the words of this build
            assert conn.call(op="host.renew", build=before["build"], exe=str(LICO), to="0000000000000000")["error"] == "option_unavailable"      # another content than the one that was named
            assert conn.call(op="host.renew", build=before["build"], exe="lico", to=fnv(LICO))["error"] == "bad_request"
            after = conn.call(op="status")
            assert (after["pid"], after["build"], len(after["sessions"])) == (before["pid"], before["build"], 1) and after["sessions"][0]["state"] == "running"
        finally:
            host.stop()


def test_the_stop_that_names_a_build_only_stops_that_build():
    with private_dir() as directory:
        host, log = start(directory, sessions=0, producing=0, history=0)
        try:
            conn = Conn(host.socket)
            build = conn.call(op="status")["build"]
            refused = conn.call(op="host.stop", force=True, build="0000000000000000")
            assert refused["ok"] == 0 and refused["error"] == "build_changed"
            assert conn.call(op="status")["build"] == build                          # the host that was asked is the one that is there: it was not stopped
            assert conn.call(op="host.stop", force=True, build=build)["ok"] == 1
            wait_for(lambda: host.proc.poll() is not None, timeout=10)
        finally:
            host.stop()


def test_a_disconnected_session_is_resumed_from_the_window_by_the_menu_entry_and_by_ctrl_r():
    with private_dir() as directory:
        with ProductWindow(host_binary=LICO, path_prefix=fake_codex(directory), before_window=make_sessions(1, crashed=1)) as w:
            running, gone = w.made[0], w.crashed[0]
            wait_for(lambda: len(w.ui()["rows"]) == 2, timeout=15)
            w.key("alt+1")
            w.key("alt+s")
            entry = menu_reveal(w, 1, lambda label: "Resume session" in label)  # M22-P04a: in the group This session
            assert entry["key"] == "Ctrl+R" and entry["enabled"] is False and entry["reason"] == "the session is running"
            w.key("Escape")
            order = [r["session"] for r in w.ui()["rows"]]
            w.key(f"alt+{order.index(gone['session']) + 1}")
            w.key("alt+s")
            entry = menu_reveal(w, 1, lambda label: "Resume session" in label)  # M22-P04a: in the group This session
            assert entry["enabled"] is True and not entry.get("reason")
            w.key("Escape")
            w.key("ctrl+r")
            wait_for(lambda: sessions_of(w)[gone["session"]]["state"] == "running", timeout=15)
            assert sessions_of(w)[gone["session"]]["generation"] == gone["generation"] + 1
            assert sessions_of(w)[running["session"]]["generation"] == running["generation"]        # the other one was not touched
            w.key("alt+s")
            entry = menu_reveal(w, 1, lambda label: "Resume session" in label)  # M22-P04a: in the group This session
            assert entry["enabled"] is False and entry["reason"] == "the session is running"


def header_has(w, text):
    return text in w.ui()["header"]


def start_turn(count, seconds):
    """Before the window: `count` idle codex sessions and then a turn of about `seconds` seconds in the first one."""
    def hook(w):
        make_sessions(count)(w)
        first = w.made[0]
        Conn(w.socket).call(op="input", session=first["session"], generation=first["generation"], request_id="t-1", text=f"slow:{int(seconds * 10)}")
        wait_for(lambda: sessions_of(w)[first["session"]].get("activity") == "working", timeout=15)
    return hook


def test_a_running_turn_is_waited_for_and_then_the_host_is_replaced_without_cutting_it():
    with private_dir() as directory:
        env = {"LICO_UPDATE_TURN_WAIT_MS": "30000"}
        with ProductWindow(host_binary=older_build(directory), host_args=STOPPED, path_prefix=fake_codex(directory), before_window=start_turn(2, 1.5), env_extra=env) as w:
            old = w.old_pid
            wait_for(lambda: header_has(w, "after the running turn"), timeout=10)
            assert alive(old) and status(w)["pid"] == old                              # nothing is cut while the turn runs
            wait_for(lambda: status(w).get("pid") != old, timeout=30)
            wait_for(lambda: header_has(w, restarted(fnv(w.host_binary), 2)), timeout=30)
            assert "interrupted" not in w.ui()["header"]                                # the turn had ended by then: nothing was lost


def test_a_turn_that_does_not_end_is_cut_after_the_limit_and_the_session_is_told_to_go_on_and_the_line_counts_it():
    with private_dir() as directory:
        env = {"LICO_UPDATE_TURN_WAIT_MS": "600"}
        with ProductWindow(host_binary=older_build(directory), host_args=STOPPED, path_prefix=fake_codex(directory), before_window=start_turn(2, 120), env_extra=env) as w:
            old = w.old_pid
            wait_for(lambda: (s := status(w)) and s.get("pid") != old and s.get("build") == fnv(LICO), timeout=30)
            wait_for(lambda: header_has(w, f"{restarted(fnv(w.host_binary))}; resumed 2 sessions; 1 turn was interrupted and goes on by itself."), timeout=30)
            found = sessions_of(w)[w.made[0]["session"]]
            assert found["state"] == "running" and found["generation"] == w.made[0]["generation"] + 1
            conn = Conn(w.socket)
            told = lambda m: [line[1] for line in conn.call(op="snapshot", session=m["session"])["lines"] if "| restart]" in line[1]]
            wait_for(lambda: any("echo: [from lico |" in line for line in told(w.made[0])), timeout=15)       # the program was told, by the host, and answered with nobody typing
            assert not told(w.made[1]), "a session that was idle is left alone"


def test_what_waited_for_the_end_of_a_turn_is_sent_again_to_the_program_that_is_started_in_its_place():
    """M31-P07x: a `/compact` (and the person's own words) handed in during a turn were with the program only, and gone with it when a new version replaced the host."""
    with private_dir() as directory:
        programs, received = fake_claude(directory)

        def hook(w):
            conn = Conn(w.socket)
            w.sid, generation = new_claude(conn, name="lead")
            for n, words in enumerate(("hello", "stall", "/compact", "and my words")):
                assert conn.call(op="input", session=w.sid, generation=generation, request_id=f"w-{n}", text=words)["ok"] == 1
                if n == 0:
                    wait_for(lambda: sessions_of(w)[w.sid]["activity"] == "idle" and sessions_of(w)[w.sid].get("finished_seq"))
            assert wait_for(lambda: sessions_of(w)[w.sid].get("compaction")) == "waits"
            wait_for(lambda: len(registered(w)[w.sid].get("waiting", [])) == 2)
        with ProductWindow(host_binary=older_build(directory), host_args=STOPPED, path_prefix=programs, before_window=hook, env_extra={"LICO_UPDATE_TURN_WAIT_MS": "600"}) as w:
            old = w.old_pid
            wait_for(lambda: (s := status(w)) and s.get("pid") != old and s.get("build") == fnv(LICO), timeout=30)
            conn = Conn(w.socket)
            shown = lambda: [line[1] for line in conn.call(op="snapshot", session=w.sid)["lines"]]
            wait_for(lambda: any(line.startswith("[compacted]") for line in shown()), timeout=30)
            wait_for(lambda: any("echo: and my words" in line for line in shown()), timeout=15)
            assert sum(1 for line in shown() if line == "[sent again] the 2 inputs that waited when the program was started again") == 1, shown()
            assert sum(1 for line in shown() if line.startswith(">> /compact")) == 1, "the record shows it once"
            wait_for(lambda: "| restart]" in user_text(sent_users(received)[-1]), timeout=15)       # (the double writes down a message when it takes it up, after the answer to the one before)
            sent = [user_text(m) for m in sent_users(received)]
            assert sent[-3:-1] == ["/compact", "and my words"] and "| restart]" in sent[-1], "in their order, and then the word to go on"
            wait_for(lambda: not registered(w)[w.sid].get("waiting") and "compaction" not in sessions_of(w)[w.sid])


def test_an_approval_that_was_waiting_is_not_kept_and_the_line_says_so():
    with private_dir() as directory:
        def hook(w):
            make_sessions(1, mode="default")(w)
            first = w.made[0]
            Conn(w.socket).call(op="input", session=first["session"], generation=first["generation"], request_id="a-1", text="fixture")
            wait_for(lambda: sessions_of(w)[first["session"]].get("approvals"), timeout=15)
        env = {"LICO_UPDATE_TURN_WAIT_MS": "600"}
        with ProductWindow(host_binary=older_build(directory), host_args=STOPPED, path_prefix=fake_codex(directory), before_window=hook, env_extra=env) as w:
            old = w.old_pid
            wait_for(lambda: (s := status(w)) and s.get("pid") != old and s.get("build") == fnv(LICO), timeout=30)
            wait_for(lambda: header_has(w, f"{restarted(fnv(w.host_binary))}; resumed 1 session; 1 turn was interrupted and goes on by itself; 1 approval waiting for an answer was not kept."), timeout=30)
            assert not sessions_of(w)[w.made[0]["session"]].get("approvals")                       # the provider does not ask again after a resume (measured with codex and claude)


LOGIN = ["--login-bin", sys.executable, "--login-arg", "-I", "--login-arg", str(Path(__file__).parent / "fixtures" / "login" / "fake_login.py"), "--login-arg", "code"]


def sign_in_started(w):
    conn = Conn(w.socket)
    w.account = conn.call(op="account.create", provider="codex", label="Work")["account"]
    assert conn.call(op="account.login.start", account=w.account)["ok"] == 1
    wait_for(lambda: conn.call(op="account.login.status", account=w.account).get("needs_code"), timeout=15)


def test_a_sign_in_in_progress_keeps_the_host_and_the_line_says_why():
    with private_dir() as directory:
        env = {"LICO_UPDATE_LOGIN_WAIT_MS": "600"}
        with ProductWindow(host_binary=older_build(directory), host_args=[*LOGIN, *STOPPED], before_window=sign_in_started, env_extra=env) as w:
            old = w.old_pid
            wait_for(lambda: header_has(w, "a sign-in was still in progress"), timeout=15)
            header = w.ui()["header"]
            assert "was not replaced" in header and "lico host stop" in header           # 014: the stop line only when the replacement could not be done, and why
            assert alive(old) and status(w)["pid"] == old                                # the sign-in was never ended
            assert Conn(w.socket).call(op="account.login.status", account=w.account)["state"] == "code"


def test_a_sign_in_that_ends_during_the_wait_lets_the_replacement_go_on():
    with private_dir() as directory:
        env = {"LICO_UPDATE_LOGIN_WAIT_MS": "30000"}
        with ProductWindow(host_binary=older_build(directory), host_args=[*LOGIN, *STOPPED], before_window=sign_in_started, env_extra=env) as w:
            old = w.old_pid
            wait_for(lambda: header_has(w, "after the sign-in in progress"), timeout=15)
            assert alive(old)
            assert Conn(w.socket).call(op="account.login.input", account=w.account, code="CANARYCODE9")["ok"] == 1
            wait_for(lambda: (s := status(w)) and s.get("pid") != old and s.get("build") == fnv(LICO), timeout=30)
            wait_for(lambda: header_has(w, restarted(fnv(w.host_binary), 0)), timeout=15)


def fake_host(directory):
    folder = Path(directory) / "fake"
    folder.mkdir()
    script = folder / "host"
    script.write_text(f'#!/bin/sh\nexec {sys.executable} -I {Path(__file__).parent / "fixtures" / "old_host" / "fake_host.py"} "$@"\n')
    script.chmod(0o755)
    return script


import pytest


@pytest.mark.parametrize("how", ["host.stop", "sigterm"])
def test_the_helpers_of_a_provider_that_died_with_its_old_host_are_ended_too(how):
    """The real old build's providers die with their host (parent-death signal) before the window looks, so only the helpers in the dead leader's group are left."""
    with private_dir() as directory:
        note = Path(directory) / "provider.pids"
        env = {"FAKE_HOST_BUILD": "00000000000000aa", "FAKE_HOST_PROVIDER": str(note)}
        if how == "host.stop":
            env["FAKE_HOST_STOP"] = "exit"                                                                   # answers ok and exits at once; without it host.stop is an unknown op: SIGTERM by pid
        found = {}

        def note_pids(w):
            wait_for(lambda: note.exists() and len(note.read_text().split()) == 2, timeout=10)
            found["child"], found["helper"] = (int(n) for n in note.read_text().split())
            assert alive(found["child"]) and alive(found["helper"])
        try:
            with ProductWindow(host_binary=fake_host(directory), env_extra=env, before_window=note_pids) as w:
                old = w.old_pid
                wait_for(lambda: status(w).get("build") == fnv(LICO), timeout=30)
                wait_for(lambda: not alive(found["child"]) and not alive(found["helper"]), timeout=10)
                assert not alive(old) and alive(os.getpid()) and w.alive()                                       # only the old host's own processes are gone
                wait_for(lambda: header_has(w, restarted("00000000000000aa", 0)), timeout=15)
                assert "could not be ended" not in w.ui()["header"]
        finally:
            for pid in found.values():
                if alive(pid):
                    os.kill(pid, 9)


def test_a_host_too_old_for_host_stop_is_ended_by_the_pid_its_status_named_and_replaced():
    with private_dir() as directory:
        child = Path(directory) / "child.pid"
        env = {"FAKE_HOST_BUILD": "none", "FAKE_HOST_CHILD": str(child)}                                         # no build id, host.stop is an unknown op
        def note_child(w):                                                                                       # before the window starts and replaces the host
            w.leftover = int(child.read_text())
            assert alive(w.leftover)
        with ProductWindow(host_binary=fake_host(directory), env_extra=env, before_window=note_child) as w:
            old, leftover = w.old_pid, w.leftover
            wait_for(lambda: not alive(old), timeout=15)
            wait_for(lambda: status(w).get("build") == fnv(LICO), timeout=20)
            wait_for(lambda: header_has(w, restarted(None, 0)), timeout=15)                                    # no build id in the status: "an older build", not an empty id
            assert not alive(leftover)                                                                         # what the old host left running is ended too, by its pid


def children_of(pid):
    found = []
    for entry in Path("/proc").iterdir():
        try:
            if entry.name.isdigit() and (entry / "stat").read_text().split(") ")[1].split()[1] == str(pid):
                found.append(int(entry.name))
        except (OSError, IndexError):
            pass
    return found


def test_stopping_a_host_ends_its_providers_and_what_they_started_instead_of_leaving_them_to_finish_their_turn():
    with private_dir() as directory:
        tool = Path(directory) / "tool.pid"
        extra = ["--codex", sys.executable, "--codex-arg", "-I", "--codex-arg", str(SIM), "--codex-arg", "--received", "--codex-arg", f"{directory}/received.jsonl",
                 "--codex-arg", "--fixture", "--codex-arg", str(FIXTURE), "--codex-arg", "--survive-eof",         # a provider that stays up after its input ends
                 "--codex-arg", "--grandchild", "--codex-arg", str(tool)]                                         # and a process it started, which the parent-death signal does not reach
        host, log = start(directory, extra=extra, sessions=0, producing=0, history=0)
        started = None
        try:
            conn = Conn(host.socket)
            conn.call(op="session.create", kind="codex")
            wait_for(lambda: tool.exists() and tool.read_text(), timeout=10)
            started = int(tool.read_text())
            providers = children_of(host.pid)
            assert len(providers) == 1 and alive(providers[0]) and alive(started)
            assert conn.call(op="host.stop", force=True)["ok"] == 1
            wait_for(lambda: host.proc.poll() is not None, timeout=10)
            wait_for(lambda: not alive(providers[0]) and not alive(started), timeout=5)                        # not left behind to meet a resumed session
        finally:
            host.stop()
            for pid in children_of(host.pid) + ([started] if started and alive(started) else []):
                os.kill(pid, 9)


def test_a_host_that_ends_without_an_answer_is_not_called_replaced_by_another_window():
    with private_dir() as directory:
        env = {"FAKE_HOST_BUILD": "00000000000000aa", "FAKE_HOST_STOP": "die"}                                  # it ends when asked to stop, without a word
        with ProductWindow(host_binary=fake_host(directory), env_extra=env) as w:
            wait_for(lambda: status(w).get("build") == fnv(LICO), timeout=30)
            wait_for(lambda: header_has(w, "The host ended and a new one answers (new build)."), timeout=15)
            assert "another window" not in w.ui()["header"]                                                      # nobody else was seen to do it


def test_a_host_that_still_listens_for_a_moment_after_it_was_told_to_end_is_waited_for_and_replaced():
    """R5l: the host does not answer `host.stop`, but its socket takes connections for another second (the kernel has not closed it yet). Nothing can be asked of it by
    then, so the window waits for the end of the process before it looks for a pid to end; it does not call the host gone-and-unreplaceable."""
    with private_dir() as directory:
        env = {"FAKE_HOST_BUILD": "00000000000000aa", "FAKE_HOST_STOP": "linger"}
        with ProductWindow(host_binary=fake_host(directory), env_extra=env) as w:
            wait_for(lambda: status(w).get("build") == fnv(LICO), timeout=30)
            wait_for(lambda: header_has(w, "The host ended and a new one answers (new build)."), timeout=15)
            assert "could not be ended" not in w.ui()["header"], w.ui()["header"]


def test_a_host_that_another_window_replaced_at_once_is_still_a_host_this_window_ended():
    """The window that stopped the old host must not need to see the socket empty: a new host (another window's) can answer in the same instant."""
    with private_dir() as directory:
        env = {"FAKE_HOST_BUILD": "00000000000000aa", "FAKE_HOST_STOP": "handover", "FAKE_HOST_SUCCESSOR": fnv(LICO), "FAKE_HOST_LIFETIME": "60"}
        with ProductWindow(host_binary=fake_host(directory), env_extra=env) as w:
            old = w.old_pid
            try:
                wait_for(lambda: status(w).get("build") == fnv(LICO), timeout=30)
                try:
                    wait_for(lambda: header_has(w, restarted("00000000000000aa", 0)), timeout=15)                       # this window stopped the old host: it is the one that restarts
                except AssertionError:
                    raise AssertionError(f"the old host is gone and a new one answers, but this window did not take it as its own restart: header={w.ui()['header']!r}") from None
                assert status(w)["pid"] != old and not alive(old)
            finally:
                if status(w).get("pid") not in (None, old):
                    os.kill(status(w)["pid"], 9)


def test_a_bad_request_to_session_create_says_the_host_is_an_older_build():
    with private_dir() as directory:
        env = {"FAKE_HOST_BUILD": fnv(LICO), "FAKE_HOST_ERROR": "bad_request"}                                  # the same build, so the window leaves it alone
        with ProductWindow(host_binary=fake_host(directory), env_extra=env) as w:
            open_form(w)                                                                                       # the one-page form; the one account of the stand-in host is chosen
            w.key("Return")                                                                                    # Enter on the folder row starts
            panel = w.ui()["panel"]
            assert any("The session was not started. The host does not understand this request: it is an older build." in line for line in panel["body"]), panel
            assert not any("bad_request" in line for line in panel["body"])


def host_processes(w):
    """Hosts of this window's socket that are alive, found by their command line (our own socket path is unique to this test)."""
    found = []
    for entry in Path("/proc").iterdir():
        try:
            words = (entry / "cmdline").read_bytes().split(b"\0")
            state = (entry / "stat").read_text().split(") ")[1][0]
        except (OSError, IndexError):
            continue
        if entry.name.isdigit() and state != "Z" and b"host" in words and w.socket.encode() in words:
            found.append(int(entry.name))
    return found


class Second:
    """A second `lico gui` on the first window's display, host and state, with the same `ui` dump as the first one."""

    def __init__(self, w):
        import queue
        import subprocess
        import threading
        self.trace = Path(w.directory) / "second.trace"
        self.proc = subprocess.Popen([str(LICO), "gui"], env={**w.env, "LICO_UPDATE_TRACE": str(self.trace)}, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        self.events = queue.Queue()

        def read():
            for line in self.proc.stdout:
                try:
                    self.events.put(json.loads(line))
                except ValueError:
                    pass
        threading.Thread(target=read, daemon=True).start()

    def header(self):
        import queue
        try:
            self.proc.stdin.write("ui\n")
            self.proc.stdin.flush()
            end = time.monotonic() + 5
            while time.monotonic() < end:
                try:
                    event = self.events.get(timeout=0.5)
                except queue.Empty:
                    continue
                if event.get("ev") == "ui":
                    return event["header"]
        except (OSError, ValueError):
            return "(the window cannot be asked: it has ended)"
        return "(no ui dump within 5 s)"


def explain(w, second):
    """What the next failure needs to be understood without a rerun: the host, the sessions, both headers, the processes of this socket."""
    try:
        host = status(w)
        sessions = {k: (v.get("state"), v.get("generation"), v.get("activity")) for k, v in sessions_of(w).items()} if host else {}
        host = {key: host.get(key) for key in ("pid", "build", "logins_running")}
    except Exception as why:                                                                  # a diagnosis never hides the failure it describes
        host, sessions = f"(status failed: {why!r})", {}
    try:
        first = w.ui()["header"]
    except Exception as why:
        first = f"(no ui dump: {why!r})"
    def trace(path):
        try:
            return Path(path).read_text()
        except OSError:
            return "(no trace)\n"
    return (f"host={host}\nsessions={sessions}\nfirst window header={first!r}\nsecond window header={second.header()!r}\n"
            f"host processes of this socket={host_processes(w)} old host alive={alive(w.old_pid)} window build={fnv(LICO)}\n"
            f"--- first window trace\n{trace(second.first)}--- second window trace\n{trace(second.trace)}")


def reached(what, condition, timeout, w, second):
    try:
        wait_for(condition, timeout=timeout)
    except AssertionError:
        raise AssertionError(f"not reached within {timeout} s: {what}\n{explain(w, second)}") from None


@pytest.mark.parametrize("in_place", [False, True], ids=["stopped", "in_place"])
def test_two_windows_at_once_make_one_host_and_one_set_of_resumes(in_place):
    other = []

    def hook(w):
        start_turn(2, 1.2)(w)
        other.append(Second(w))                                                                 # started in the same instant as the first window
        other[0].first = Path(w.env["LICO_UPDATE_TRACE"])
    with private_dir() as directory:
        env = {"LICO_UPDATE_TURN_WAIT_MS": "30000", "LICO_UPDATE_TRACE": str(Path(directory) / "first.trace")}
        try:
            with ProductWindow(host_binary=older_build(directory), host_args=[] if in_place else STOPPED, path_prefix=fake_codex(directory), before_window=hook, env_extra=env) as w:
                old, second = w.old_pid, other[0]
                reached("the host is the new build", lambda: (s := status(w)) and (s.get("pid") == old) is in_place and s.get("build") == fnv(LICO), 40, w, second)
                alive_ids = [m["session"] for m in w.made]
                reached("every session is running again", lambda: all(sessions_of(w).get(i, {}).get("state") == "running" for i in alive_ids), 40, w, second)
                time.sleep(0.4)                                                                 # a second set of resumes would show by now
                found = sessions_of(w)
                for m in w.made:
                    assert found[m["session"]]["generation"] == m["generation"] + (not in_place), f"resumed more than once\n{explain(w, second)}"   # once, by the window that stopped the old host, or not at all
                assert alive(old) is in_place and len(host_processes(w)) == 1, f"the old host is alive or there is not one host\n{explain(w, second)}"
                kinds = {"done": (updated if in_place else restarted)(fnv(w.host_binary), 2), "replaced by another window": "replaced by another window", "host ended": "The host ended and a new one answers"}
                reached("a header says what happened", lambda: any(header_has(w, text) for text in kinds.values()), 20, w, second)
                print("FIRST_WINDOW_HEADER", [kind for kind, text in kinds.items() if header_has(w, text)], "second:", second.header())      # tallied by the loaded runs (pytest -s)
        finally:
            for p in other:
                p.proc.terminate()
                p.proc.wait(timeout=10)


@pytest.mark.parametrize("in_place", [False, True], ids=["stopped", "in_place"])
def test_a_window_that_is_already_open_follows_a_host_that_another_window_replaced_and_starts_nothing(in_place):
    import subprocess
    with private_dir() as directory:
        newer = older_build(directory)                                              # another build than window A: window B runs it and replaces A's host
        with ProductWindow(host_binary=LICO, host_args=[] if in_place else STOPPED, path_prefix=fake_codex(directory), before_window=make_sessions(2)) as a:
            h1 = a.old_pid
            wait_for(lambda: len(a.ui()["rows"]) == 2, timeout=15)
            assert status(a)["pid"] == h1 and "Restarted" not in a.ui()["header"]      # same build: window A did nothing at its start
            b = subprocess.Popen([str(newer), "gui"], env=a.env, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, text=True)
            try:
                wait_for(lambda: (s := status(a)) and s.get("build") == fnv(newer), timeout=40)
                h2 = status(a)["pid"]
                assert (h2 == h1) is in_place
                more = 0 if in_place else 1                                            # a program that goes on keeps its generation
                ids = [m["session"] for m in a.made]
                wait_for(lambda: all(sessions_of(a).get(i, {}).get("state") == "running" for i in ids), timeout=40)
                # A is attached to the new host: its own list shows the generations that H2 reports
                wait_for(lambda: sorted(r["generation"] for r in a.ui()["rows"]) == sorted(m["generation"] + more for m in a.made), timeout=20)
                wait_for(lambda: header_has(a, "The host was replaced; this window is attached to the new one."), timeout=20)
                time.sleep(0.6)                                                        # window A has a different build than H2 and must leave it alone
                assert status(a)["pid"] == h2 and alive(h1) is in_place and len(host_processes(a)) == 1
                assert a.alive() and a.proc.poll() is None
                for m in a.made:
                    found = sessions_of(a)[m["session"]]
                    assert found["generation"] == m["generation"] + more               # resumed once, by window B only
            finally:
                b.terminate()
                b.wait(timeout=10)
