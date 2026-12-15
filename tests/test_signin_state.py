"""M25-P23 (D7): the account has a sign-in state, asked of the provider's own program (the double of the login answers `status` the way Claude and Codex do) and remembered by the host;
a sign-in that ends well clears the issue of the account's sessions, a turn that fails because of the login says signed out at once."""
import os
import sys
from pathlib import Path

from lico_measure.p02 import HOSTD_DIR, ProtoConn as Conn, start
from lico_measure.rig import private_dir

from tests.account_helpers import account
from tests.adapter_helpers import CLAUDE_FIXTURE as FIXTURE, CLAUDE_SIM as SIM, new_claude, records, status_of
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import FAKE, login_status


def both_host(directory, extra=()):
    """One host with the double of the login (code mode) and the double of Claude (more arguments of the host in `extra`)."""
    extra = [*extra, "--login-bin", sys.executable, "--login-arg", "-I", "--login-arg", str(FAKE), "--login-arg", "code",
             "--claude", sys.executable, "--claude-arg", "-I", "--claude-arg", str(SIM), "--claude-arg", "--fixture", "--claude-arg", str(FIXTURE),
             "--cred-bin", str(HOSTD_DIR / "lico-cred"), "--cred-dir", str(directory + "/credentials")]
    with usual_umask():
        return start(directory, extra=extra, sessions=0, producing=0, history=0, retain=100000)


def listed(conn, who):
    return {e["account"]: e for e in conn.call(op="account.list")["accounts"]}[who]


def test_the_state_is_the_programs_answer_for_claude_and_codex_and_a_sign_in_that_ends_well_makes_it_true():
    with private_dir() as directory:
        host, log = both_host(directory)
        try:
            conn = Conn(host.socket)
            claude, codex = account(conn, "Left", "claude"), account(conn, "Right", "codex")
            # the list never waits for the program: the first answer may be null, and the state comes in the background
            assert "signed_in" in listed(conn, claude)
            wait_for(lambda: listed(conn, claude)["signed_in"] is False and listed(conn, codex)["signed_in"] is False)
            # with `check` the program is asked now, for each provider in its own way
            assert login_status(conn, claude, check=True)["signed_in"] is False and login_status(conn, codex, check=True)["signed_in"] is False
            assert "signed_in" in login_status(conn, claude) and login_status(conn, claude)["signed_in"] is False      # what is remembered, with no ask
            # sign the Claude account in: the state is true at once, and the other account is not touched
            assert conn.call(op="account.login.start", account=claude)["ok"] == 1
            wait_for(lambda: login_status(conn, claude).get("needs_code"))
            assert conn.call(op="account.login.input", account=claude, code="CANARYCODE9")["ok"] == 1
            wait_for(lambda: login_status(conn, claude)["state"] == "succeeded")
            wait_for(lambda: listed(conn, claude)["signed_in"] is True)
            assert listed(conn, codex)["signed_in"] is False
            assert login_status(conn, claude, check=True)["signed_in"] is True            # the program says so too: its folder now holds the file
        finally:
            host.stop()


def test_a_failed_login_says_signed_out_a_good_turn_signed_in_and_a_sign_in_clears_the_issue_of_every_session_of_the_account():
    with private_dir() as directory:
        host, log = both_host(directory)
        try:
            conn = Conn(host.socket)
            claude = account(conn, "Left", "claude")
            first, generation1 = new_claude(conn, account=claude)
            second, generation2 = new_claude(conn, account=claude)
            third, generation3 = new_claude(conn, account=claude)
            assert login_status(conn, claude, check=True)["signed_in"] is False        # nothing was signed in (the double's folder is empty)
            # a good turn: signed in at once, whatever the program said
            conn.call(op="input", session=first, generation=generation1, request_id="a", text="hello")
            wait_for(lambda: "echo: hello" in records(log, first))
            assert listed(conn, claude)["signed_in"] is True
            # a turn cut after the assistant message (the program ends before its result) has already said it: signed out at once, and that session keeps its issue
            conn.call(op="input", session=third, generation=generation3, request_id="c", text="loggedoutcut")
            wait_for(lambda: status_of(conn, third).get("account_issue") == "authentication_failed")
            assert listed(conn, claude)["signed_in"] is False
            conn.call(op="input", session=first, generation=generation1, request_id="b", text="hello again")
            wait_for(lambda: listed(conn, claude)["signed_in"] is True)
            # a turn of the measured shape: the state is false at once and the issue stands on the other sessions after they fail as well
            for sid, generation in ((first, generation1), (second, generation2)):
                conn.call(op="input", session=sid, generation=generation, request_id="o", text="loggedout")
                wait_for(lambda: status_of(conn, sid).get("account_issue") == "authentication_failed")
            assert listed(conn, claude)["signed_in"] is False and listed(conn, claude)["issue"] == "authentication_failed"
            assert sorted(listed(conn, claude)["issue_sessions"]) == sorted([first, second, third])
            # the sign-in of the account ends well: the issue goes from every session of it and the state is true
            assert conn.call(op="account.login.start", account=claude)["ok"] == 1
            wait_for(lambda: login_status(conn, claude).get("needs_code"))
            assert conn.call(op="account.login.input", account=claude, code="CANARYCODE9")["ok"] == 1
            wait_for(lambda: login_status(conn, claude)["state"] == "succeeded")
            wait_for(lambda: "issue" not in listed(conn, claude))
            assert all("account_issue" not in status_of(conn, sid) for sid in (first, second, third)), "also the session whose program has ended"
            assert listed(conn, claude)["signed_in"] is True
        finally:
            host.stop()


def test_an_account_on_another_machine_is_never_asked_in_the_background_only_when_it_is_checked():
    # the window opens a host's list with no ssh call at all until the person chooses that host (tests/test_ssh_sessions_and_files.py): the asking of the state keeps to that
    with private_dir() as directory:
        calls = Path(directory) / "ssh_calls.log"
        mock = Path(directory) / "mock_ssh.py"
        mock.write_text(f"#!{sys.executable}\nimport sys\nopen({str(calls)!r}, 'a').write(sys.argv[sys.argv.index('--') + 1] + '\\n')\nsys.exit(255)\n", encoding="utf-8")
        os.chmod(mock, 0o700)
        cfg = Path(directory) / "ssh_config"
        cfg.write_text("Host gpu-box\n    HostName 10.20.0.7\n", encoding="utf-8")
        host, log = both_host(directory, extra=["--ssh", str(mock), "--ssh-config", str(cfg)])
        try:
            conn = Conn(host.socket)
            near = account(conn, "Near", "claude")
            made = conn.call(op="account.create", provider="claude", label="Far", ssh_host="gpu-box")
            assert made["ok"] == 1, made
            far = made["account"]
            wait_for(lambda: listed(conn, near)["signed_in"] is False)          # the local account is asked in the background
            for _ in range(3):
                assert listed(conn, far)["signed_in"] is None                  # the far one is not: unknown, not signed out
            assert not calls.exists(), calls.read_text()
            assert login_status(conn, far, check=True)["signed_in"] is None   # asked on purpose: the host is reached (the double cannot answer), and an answer that does not come says unknown
            assert calls.exists() and calls.read_text().split() == ["gpu-box"]
        finally:
            host.stop()
