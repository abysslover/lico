"""M25-P11: `agy` is a provider of accounts, tried with the simulator of `agy acp` and a double of its sign-in (`tests/fixtures/login/fake_agy_login.py`), never the real program.

An account of agy is a private home (the program keeps its own state under `$HOME/.gemini/`, so a home of its own is what tells two accounts apart); its sign-in is the program's own
(`agy acp --login`: an address, then a code pasted in) and only that; a session of agy takes the account it was asked for, else the default one, else (no account of agy at all) the person's own
home as before, and it keeps its account when it is resumed. What cannot be tried here is the real Google sign-in and where the real program keeps its token afterwards: the owner's hands-on check
(gate G3).
"""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

from lico_measure.keyring_rig import PrivateKeyring
from lico_measure.p02 import HOSTD_DIR, ProtoConn as Conn, cli, start
from lico_measure.rig import REPO, files_under, private_dir

from tests.account_helpers import account, environ_of
from lico_protocol import v1
from tests.test_agy_session import KEPT, folder_in, lines_of, new_agy, records, simulator_args, started_as, status_of
from tests.adapter_helpers import usual_umask, wait_for
from tests.account_helpers import hard_stop, registered

FAKE = REPO / "tests" / "fixtures" / "login" / "fake_agy_login.py"
URL = "https://accounts.example.invalid/o/oauth2/auth?state=CANARYURLSTATE7"
CONVERSATION = "3f2a9c1e-7b4d-4e55-9a60-1d2c3b4a5f66"


def host_with(directory, mode="code", *more):
    """A host whose `agy` is the simulator (which marks the home it was given) and whose sign-ins are the double's; its own home is `<directory>/home` and it has a variable of the XDG kind."""
    received = Path(directory) / "agy_received.txt"
    extra = [*simulator_args(received), "--agy-arg", "--mark-home", "--login-bin", sys.executable, "--login-arg", "-I", "--login-arg", str(FAKE), "--login-arg", mode, *more]
    with usual_umask():
        host, log = start(directory, extra=extra, sessions=0, producing=0, history=0, retain=100000, env_overrides={"XDG_CONFIG_HOME": str(Path(directory) / "xdg")})
    return host, log, received


def home_of(directory, who):
    return Path(directory) / "accounts" / who / "home"


def marks(place):
    """How many times the program was started in a home (`--mark-home`)."""
    mark = Path(place) / ".gemini" / "antigravity-cli" / "started"
    return len(mark.read_text().split()) if mark.exists() else 0


def login_status(conn, who):
    return conn.call(op="account.login.status", account=who)


def test_an_account_of_agy_is_a_private_home_with_no_ssh_and_signs_in_through_the_programs_own_login_and_nothing_of_it_is_kept():
    with private_dir() as directory:
        host, log, _received = host_with(directory)
        try:
            conn = Conn(host.socket)
            who = account(conn, "Google", provider="agy")
            listed = [a for a in conn.call(op="account.list")["accounts"] if a["account"] == who][0]
            assert listed["provider"] == "agy" and listed["ssh_host"] is None and listed["default"] is True, "the first account of agy is its default"
            assert (home_of(directory, who).stat().st_mode & 0o777) == 0o700
            refused = conn.call(op="account.create", provider="agy", label="Far", ssh_host="gpu-box")
            assert refused.get("error") == "bad_request", "the program is local, as an agy session is"
            assert conn.call(op="account.create", provider="other", label="No").get("error") == "bad_request"
            assert conn.call(op="account.login.start", account=who, method="device").get("error") == "bad_request", "one way only: the program's own sign-in"

            assert conn.call(op="account.login.start", account=who)["ok"] == 1
            shown = {}
            wait_for(lambda: shown.update(login_status(conn, who)) or shown.get("needs_code"))
            assert shown["url"] == URL and shown["state"] == "code", "the address above the prompt is the sign-in address and the prompt without a newline is a request for a code"
            assert conn.call(op="account.login.input", account=who, code="CANARYCODE9")["ok"] == 1
            wait_for(lambda: login_status(conn, who)["state"] == "succeeded")
            home = home_of(directory, who)
            seen = json.loads((home / "seen.json").read_text())
            assert seen["words"] == ["acp", "--login", "--disable-telemetry"] and seen["cwd"] == str(home)
            assert set(seen["env"]) <= {"HOME", "NO_COLOR", "BROWSER", "PATH", "LANG", "PWD", "SHLVL", "_", "LC_CTYPE"}, seen["env"]   # no display, no bus, no variable of another provider, none of the host's
            assert (home / ".gemini" / "antigravity-cli" / "signed_in").exists(), "what the program keeps lands in the account's home, not in the person's own"
            assert not (Path(directory) / "home" / ".gemini").exists()
            for path, data in files_under(Path(directory) / "log", Path(directory) / "registry", Path(directory) / "host.err"):
                assert b"CANARYCODE9" not in data and b"CANARYURLSTATE7" not in data, path
            assert b"CANARY" not in Path(f"/proc/{host.pid}/cmdline").read_bytes()
            assert conn.call(op="account.login.input", account=who, code="late")["error"] == "no_code_expected"
            # removing the account removes the home with what the program kept in it
            assert conn.call(op="account.remove", account=who, sessions="end")["ok"] == 1
            assert not home.exists()
        finally:
            host.stop()


def test_a_session_of_agy_takes_the_account_it_was_asked_for_else_the_default_one_else_the_persons_own_home_and_keeps_it_when_resumed():
    with private_dir() as directory:
        folder = folder_in(directory)
        own_home = Path(directory) / "home"
        Path(directory, "agy_received.txt.sessions").write_text(json.dumps({CONVERSATION: [{"role": "user", "text": "earlier"}, {"role": "agent", "text": "answer"}]}), encoding="utf-8")
        host, log, received = host_with(directory)
        try:
            conn = Conn(host.socket)
            # no account of agy at all: the person's own home, the names of the person's own environment, no account on the session (as before)
            alone, _ = new_agy(conn, folder)
            first = wait_for(lambda: started_as(received))[0]
            assert set(first["env"]) <= KEPT and "XDG_CONFIG_HOME" in first["env"], first["env"]
            assert marks(own_home) == 1 and "account" not in status_of(conn, alone)

            one, two = account(conn, "One", provider="agy"), account(conn, "Two", provider="agy")
            # none asked for: the default (the first), in its home and with no XDG name of the person's
            sid, generation = new_agy(conn, folder)
            assert status_of(conn, sid)["account"] == one
            wait_for(lambda: marks(home_of(directory, one)) == 1)
            env = started_as(received)[1]["env"]
            assert set(env) <= {"PATH", "LANG", "HOME", "LC_CTYPE", "LICO_SESSION", "TMPDIR"} and "XDG_CONFIG_HOME" not in env, env
            assert marks(own_home) == 1, "the person's own home was not used again"
            # the account asked for
            other, _ = new_agy(conn, folder, account=two)
            assert status_of(conn, other)["account"] == two
            wait_for(lambda: marks(home_of(directory, two)) == 1)
            # an account of another provider, or none that exists, is no account of agy
            claude = account(conn, "Not agy", provider="claude")
            for wrong in (claude, "someone"):
                refused = conn.call(op="session.create", kind="agy", cwd=str(folder), account=wrong)
                assert refused.get("error") == "unknown_account", (wrong, refused)
            # a conversation of the person's own (the Chats list reads only that home) is brought back there, with no account, unless an account is named
            own = conn.call(op="session.create", kind="agy", cwd=str(folder), resume_id=CONVERSATION)
            assert own["ok"] == 1 and "account" not in status_of(conn, own["session"]), own
            wait_for(lambda: marks(own_home) == 2)
            # the default may be moved, and a provider that has accounts and no default is never run unbound
            assert conn.call(op="account.default", account=two)["ok"] == 1
            third, _ = new_agy(conn, folder)
            assert status_of(conn, third)["account"] == two
            assert conn.call(op="account.remove", account=two, sessions="end")["ok"] == 1
            lost = conn.call(op="session.create", kind="agy", cwd=str(folder))
            assert lost.get("error") == "unknown_account", "accounts of agy exist and none is the default: no fall-back to the person's own home"
            # an account's session that was hard-stopped comes back in the same home
            wait_for(lambda: registered(directory).get(sid, {}).get("provider_session"))
            before = marks(home_of(directory, one))
        finally:
            hard_stop(host)
        host, log, received = host_with(directory)
        try:
            conn = Conn(host.socket)
            entry = status_of(conn, sid)
            assert entry["state"] == "disconnected" and entry["account"] == one
            # the account of a session is the one it started with: no switch (`session.rebind` is for Claude and Codex)
            moved = conn.call(op="session.rebind", session=sid, generation=generation, account=one)
            assert moved.get("error") == "unknown_account" and status_of(conn, sid)["generation"] == generation and status_of(conn, sid)["state"] == "disconnected", moved
            resumed = conn.call(op="session.resume", session=sid, generation=generation)
            assert resumed["ok"] == 1, resumed
            wait_for(lambda: marks(home_of(directory, one)) == before + 1)
            assert marks(own_home) == 2, "the resume did not move to the person's own home"
            assert [m for m in lines_of(received) if m.get("method") == "session/resume"], "the same conversation is asked for"
        finally:
            host.stop()


def test_the_two_roles_of_the_orchestrator_are_read_from_and_written_to_the_settings_of_the_home_the_session_runs_in():
    """M31-P07: the program has no option of its protocol for the planner and the executor; they are two keys of the settings file of its home. The other keys stay."""
    with private_dir() as directory:
        folder = folder_in(directory)
        host, log, received = host_with(directory)
        try:
            conn = Conn(host.socket)
            who = account(conn, "One", provider="agy")
            sid, generation = new_agy(conn, folder)
            wait_for(lambda: conn.call(op="session.choices", session=sid).get("ready"))
            settings = home_of(directory, who) / ".gemini" / "antigravity-cli" / "settings.json"
            kept = {"model": "Orchestrator (Neon)", "theme": {"name": "dark"}}
            settings.write_text(json.dumps({**kept, "orchestrator": {"planner": "Gemini Neon (High)"}}), encoding="utf-8")
            first = conn.call(op="session.choices", session=sid)
            assert v1.validate_response("session.choices", first) == [], first
            assert (first["roles"]["planner"], first["roles"]["executor"]) == ("Gemini Neon (High)", None), "what the program itself wrote is shown, and a role it does not name is its default"
            assert first["roles"]["values"] == ["gemini-4-neon-low", "gemini-4-neon-medium", "gemini-4-neon-high", "gemini-4-neon-xhigh", "gemini-4-carbon-low", "gemini-4-carbon-medium", "gemini-4-carbon-high", "gpt-sim-fixed"]

            chosen = conn.call(op="session.choose", session=sid, generation=generation, executor="gemini-4-carbon-low")
            assert chosen["ok"] == 1 and chosen["roles"]["executor"] == "gemini-4-carbon-low", chosen
            assert json.loads(settings.read_text(encoding="utf-8")) == {**kept, "orchestrator": {"planner": "Gemini Neon (High)", "executor": "gemini-4-carbon-low"}}
            assert settings.stat().st_mode & 0o777 == 0o600 and [p.name for p in settings.parent.iterdir() if "lico" in p.name] == [], "the owner's file only, and no part left beside it"
            assert records(log, sid).count("[executor: gemini-4-carbon-low]") == 1

            # what is not offered, and a role asked for with a model, change nothing
            for bad, code in (({"planner": "gemini-4-carbon-xhigh"}, "option_unavailable"), ({"planner": "gemini-4-neon-low", "model": "gemini-4-carbon"}, "bad_request")):
                assert conn.call(op="session.choose", session=sid, generation=generation, **bad).get("error") == code, bad
            assert json.loads(settings.read_text(encoding="utf-8"))["orchestrator"] == {"planner": "Gemini Neon (High)", "executor": "gemini-4-carbon-low"}
            # the command line; `default` gives a role back to the program, and the entry goes with its last role
            done = cli(host, "session", "choose", sid, "--planner", "default", "--executor", "default")
            assert done.returncode == 0 and json.loads(done.stdout)["roles"]["planner"] is None, done.stderr
            assert json.loads(settings.read_text(encoding="utf-8")) == kept
            # a file that is not the settings of the program is not written over
            settings.write_text("[not settings", encoding="utf-8")
            assert conn.call(op="session.choose", session=sid, generation=generation, planner="gemini-4-neon-low").get("error") == "option_unavailable"
            assert settings.read_text(encoding="utf-8") == "[not settings"
            assert not (Path(directory) / "home" / ".gemini" / "antigravity-cli" / "settings.json").exists(), "the person's own home is not the home of this session"
            assert not [m for m in lines_of(received) if m.get("method") == "session/set_config_option"], "nothing is said to the program: it has no option for a role"
        finally:
            host.stop()


def test_the_limits_of_agy_are_asked_of_its_own_command_and_the_last_word_of_a_program_outlives_the_host():
    """M31-P16: `agy usage` is asked beside the session, for the account and for the person's own sign-in; the last line of the window shows it at once after a restart."""
    with private_dir() as directory:
        folder = folder_in(directory)
        host, _, _ = host_with(directory)
        try:
            conn = Conn(host.socket)
            who = account(conn, "One", provider="agy")
            new_agy(conn, folder)

            def told(conn=conn):
                reply = conn.call(op="status")
                assert v1.validate_response("status", reply) == []
                return next((x for x in reply.get("limits", []) if x.get("account") == who and x["usage"]), None)

            said = wait_for(told)
            assert (said["provider"], said["usage"]["weekly_remaining_pct"], said["usage"]["short_remaining_pct"]) == ("agy", 86, 98), said
            assert said["usage"]["weekly_resets_at"] > said["usage"]["short_resets_at"] > 0
            kept = wait_for(lambda: next(Path(directory).rglob("limits.json"), None))
            assert kept.stat().st_mode & 0o777 == 0o600
            host.stop()
            host, _, _ = host_with(directory)
            again = Conn(host.socket)
            assert wait_for(lambda: told(again))["usage"]["weekly_remaining_pct"] == 86
        finally:
            host.stop()


def test_gh_login_and_git_identity_are_opt_in_isolated_and_revocable():
    """M33-P33: allowing `gh:github.com` in an account's Keyring gives its `agy` session `keys.sock` and a read-only, token-free `GH_CONFIG_DIR`
    without exposing the owner's `~/.config/gh` or leaking other keyring entries/host git credentials; revoking cuts access at once."""
    with usual_umask(), PrivateKeyring() as ring, private_dir() as directory:
        folder = folder_in(directory)
        own_home = Path(directory) / "home"
        own_gh = own_home / ".config" / "gh"
        own_gh.mkdir(parents=True, mode=0o700)
        owner_hosts_text = (
            "github.com:\n"
            "    git_protocol: https\n"
            "    oauth_token: made-up-plaintext-never-copy\n"
            "    users:\n"
            "        someone:\n"
            "    user: someone\n"
            "other.invalid:\n"
            "    git_protocol: ssh\n"
            "    users:\n"
            "        corp:\n"
            "    user: corp\n"
        )
        (own_gh / "hosts.yml").write_text(owner_hosts_text, encoding="utf-8")
        (own_home / ".gitconfig").write_text(
            "[user]\n\tname = Owner Person\n\temail = owner@example.invalid\n\tsigningkey = NEVERCOPY\n"
            "[credential]\n\thelper = store --file=/secret\n",
            encoding="utf-8",
        )
        made_up_token = "made-up-gh-token-for-test"
        for user in ("", "someone"):
            assert subprocess.run(
                ["secret-tool", "store", "--label=gh:github.com", "service", "gh:github.com", "username", user],
                env=ring.env, input=made_up_token, capture_output=True, text=True, timeout=10,
            ).returncode == 0
        assert subprocess.run(
            ["secret-tool", "store", "--label=bank", "service", "bank", "username", "me"],
            env=ring.env, input="made-up-bank-secret", capture_output=True, text=True, timeout=10,
        ).returncode == 0

        received = Path(directory) / "agy_received.txt"
        extra = [*simulator_args(received), "--cred-bin", str(HOSTD_DIR / "lico-cred"), "--cred-dir", str(Path(directory) / "credentials")]
        env_overrides = {
            "DBUS_SESSION_BUS_ADDRESS": ring.env["DBUS_SESSION_BUS_ADDRESS"],
            "XDG_RUNTIME_DIR": ring.env["XDG_RUNTIME_DIR"],
            "XDG_CONFIG_HOME": str(own_home / ".config"),
        }
        host, _log = start(directory, extra=extra, sessions=0, producing=0, history=0, retain=100000, env_overrides=env_overrides)
        try:
            conn = Conn(host.socket)
            allowed_acct = account(conn, "Allowed", provider="agy")
            plain_acct = account(conn, "Plain", provider="agy")
            assert conn.call(op="account.keys.set", account=allowed_acct, name="gh:github.com", on=True)["ok"] == 1

            # Plain account (not opted in): gets NO bus and NO GH_CONFIG_DIR, but safe git identity in its own HOME/.gitconfig
            sid_plain, _ = new_agy(conn, folder, account=plain_acct)
            env_plain = environ_of(host, conn, sid_plain)
            assert "DBUS_SESSION_BUS_ADDRESS" not in env_plain and "GH_CONFIG_DIR" not in env_plain, env_plain
            plain_gitconfig = (home_of(directory, plain_acct) / ".gitconfig").read_text(encoding="utf-8")
            assert "Owner Person" in plain_gitconfig and "owner@example.invalid" in plain_gitconfig
            assert "NEVERCOPY" not in plain_gitconfig and "store" not in plain_gitconfig and "credential" not in plain_gitconfig

            # Allowed account: gets keys.sock bus and isolated read-only GH_CONFIG_DIR
            sid_ok, _ = new_agy(conn, folder, account=allowed_acct)
            env_ok = environ_of(host, conn, sid_ok)
            bus = env_ok["DBUS_SESSION_BUS_ADDRESS"]
            gh_dir = Path(env_ok["GH_CONFIG_DIR"])
            assert bus.startswith("unix:path=") and bus.endswith("/keys.sock") and allowed_acct in bus, bus
            assert bus != ring.env["DBUS_SESSION_BUS_ADDRESS"]
            assert gh_dir == Path(directory) / "accounts" / allowed_acct / "gh" and gh_dir != own_gh
            syn_hosts = (gh_dir / "hosts.yml").read_text(encoding="utf-8")
            assert (gh_dir / "hosts.yml").stat().st_mode & 0o777 == 0o400
            assert "made-up-plaintext-never-copy" not in syn_hosts and "oauth_token" not in syn_hosts and "other.invalid" not in syn_hosts

            # Git identity: global falls back to owner name/email; repo-local overrides it
            repo = Path(directory) / "repo"
            repo.mkdir()
            git_env = {"PATH": os.environ["PATH"], "HOME": env_ok["HOME"], "GIT_CONFIG_NOSYSTEM": "1"}
            assert subprocess.run(["git", "init", str(repo)], env=git_env, capture_output=True, timeout=10).returncode == 0
            assert subprocess.run(["git", "-C", str(repo), "config", "user.name"], env=git_env, capture_output=True, text=True, timeout=10).stdout.strip() == "Owner Person"
            assert subprocess.run(["git", "-C", str(repo), "config", "user.email"], env=git_env, capture_output=True, text=True, timeout=10).stdout.strip() == "owner@example.invalid"
            assert subprocess.run(["git", "-C", str(repo), "config", "user.name", "Local Name"], env=git_env, capture_output=True, timeout=10).returncode == 0
            assert subprocess.run(["git", "-C", str(repo), "config", "user.name"], env=git_env, capture_output=True, text=True, timeout=10).stdout.strip() == "Local Name"

            # Real gh verification through the session's actual keys.sock & GH_CONFIG_DIR (if gh is installed)
            if shutil.which("gh"):
                session_env = {
                    "PATH": os.environ["PATH"],
                    "HOME": env_ok["HOME"],
                    "DBUS_SESSION_BUS_ADDRESS": bus,
                    "GH_CONFIG_DIR": str(gh_dir),
                    "GH_NO_UPDATE_NOTIFIER": "1",
                }
                tok = subprocess.run(["gh", "auth", "token"], env=session_env, capture_output=True, text=True, timeout=15)
                assert tok.returncode == 0 and tok.stdout.strip() == made_up_token
                cred = subprocess.run(
                    ["gh", "auth", "git-credential", "get"], input="protocol=https\nhost=github.com\n\n",
                    env=session_env, capture_output=True, text=True, timeout=15,
                )
                assert cred.returncode == 0 and f"password={made_up_token}" in cred.stdout
                # Other keyring entries are invisible through keys.sock
                bank = subprocess.run(["secret-tool", "lookup", "service", "bank", "username", "me"], env=session_env, capture_output=True, text=True, timeout=10)
                assert bank.returncode != 0 and bank.stdout == ""
                # gh auth logout cannot mutate owner's hosts.yml, synthesized hosts.yml, or keyring
                for logout_args in (["gh", "auth", "logout", "-h", "github.com", "-u", "someone"],
                                    ["gh", "auth", "logout", "-h", "github.com", "-u", "someone", "--no-revoke"]):
                    out = subprocess.run(logout_args, env=session_env, capture_output=True, text=True, timeout=15)
                    assert out.returncode != 0
                assert (own_gh / "hosts.yml").read_text(encoding="utf-8") == owner_hosts_text
                assert (gh_dir / "hosts.yml").read_text(encoding="utf-8") == syn_hosts
                still = subprocess.run(["secret-tool", "lookup", "service", "gh:github.com", "username", "someone"], env=ring.env, capture_output=True, text=True, timeout=10)
                assert still.returncode == 0 and still.stdout == made_up_token
                # Revoking gh:github.com immediately cuts access for the running session
                assert conn.call(op="account.keys.set", account=allowed_acct, name="gh:github.com", on=False)["ok"] == 1
                assert not (gh_dir / "hosts.yml").exists()
                after = subprocess.run(["gh", "auth", "token"], env=session_env, capture_output=True, text=True, timeout=15)
                assert after.returncode != 0 and made_up_token not in after.stdout
        finally:
            host.stop()


def test_account_global_skills_are_mirrored_read_only_refreshed_on_session_start_and_cleaned_on_remove():
    """M34-P10: isolated accounts mirror global skills read-only on creation and refresh on session start without touching user-authored skills."""
    with usual_umask(), private_dir() as directory:
        folder = folder_in(directory)
        own_home = Path(directory) / "home"
        ag_skill = own_home / ".agents" / "skills" / "demo-skill"
        (ag_skill / "scripts").mkdir(parents=True, mode=0o700)
        (ag_skill / "SKILL.md").write_text("---\nname: demo-skill\ndescription: v1\n---\n# v1\n", encoding="utf-8")
        (ag_skill / ".env").write_text("SECRET=never-copy\n", encoding="utf-8")
        script = ag_skill / "scripts" / "hello.sh"
        script.write_text("#!/bin/sh\nprintf 'HOME=%s' \"$HOME\"\n", encoding="utf-8")
        script.chmod(0o700)

        gconf_skill = own_home / ".gemini" / "config" / "skills" / "gconf-skill"
        gconf_skill.mkdir(parents=True, mode=0o700)
        (gconf_skill / "SKILL.md").write_text("---\nname: gconf-skill\ndescription: gconf\n---\n", encoding="utf-8")

        host, _log, _received = host_with(directory)
        try:
            conn = Conn(host.socket)
            who = account(conn, "Skills", provider="agy")
            acct_home = home_of(directory, who)

            mirrored = acct_home / ".agents" / "skills" / "demo-skill"
            assert (mirrored / "SKILL.md").read_text(encoding="utf-8").endswith("# v1\n")
            assert (mirrored / ".lico-managed").is_file()
            assert not (mirrored / ".env").exists(), "secret-shaped files must not be mirrored"
            assert (mirrored.stat().st_mode & 0o777) == 0o500
            assert ((mirrored / "SKILL.md").stat().st_mode & 0o777) == 0o400
            assert ((mirrored / "scripts" / "hello.sh").stat().st_mode & 0o777) == 0o500
            assert (acct_home / ".gemini" / "config" / "skills" / "gconf-skill" / "SKILL.md").is_file()

            # Read-only enforced; executable script runs with isolated HOME
            try:
                (mirrored / "SKILL.md").write_text("tampered", encoding="utf-8")
                raise AssertionError("mirrored SKILL.md should be read-only")
            except PermissionError:
                pass
            run = subprocess.run([str(mirrored / "scripts" / "hello.sh")], env={"HOME": str(acct_home)}, capture_output=True, text=True, timeout=10)
            assert run.returncode == 0 and run.stdout == f"HOME={acct_home}", (run.returncode, run.stdout, run.stderr)

            # User-authored skill without .lico-managed is never overwritten
            local_skill = acct_home / ".agents" / "skills" / "local-user"
            local_skill.mkdir(parents=True, mode=0o700)
            (local_skill / "SKILL.md").write_text("account-local\n", encoding="utf-8")

            # Mutate owner skills: update demo-skill, delete gconf-skill, add extra-skill
            (ag_skill / "SKILL.md").write_text("---\nname: demo-skill\ndescription: v2\n---\n# v2\n", encoding="utf-8")
            shutil.rmtree(gconf_skill)
            extra_skill = own_home / ".agents" / "skills" / "extra-skill"
            extra_skill.mkdir(parents=True, mode=0o700)
            (extra_skill / "SKILL.md").write_text("---\nname: extra-skill\ndescription: added\n---\n", encoding="utf-8")

            # Starting a session refreshes the read-only mirror
            sid, _ = new_agy(conn, folder, account=who)
            wait_for(lambda: marks(acct_home) == 1)
            assert (mirrored / "SKILL.md").read_text(encoding="utf-8").endswith("# v2\n")
            assert (acct_home / ".agents" / "skills" / "extra-skill" / "SKILL.md").is_file()
            assert not (acct_home / ".gemini" / "config" / "skills" / "gconf-skill").exists()
            assert (local_skill / "SKILL.md").read_text(encoding="utf-8") == "account-local\n"
            assert not (local_skill / ".lico-managed").exists()

            # Removing the account cleanly deletes 0o500 mirrored skill trees
            assert conn.call(op="account.remove", account=who, sessions="end")["ok"] == 1
            assert not acct_home.exists()
        finally:
            host.stop()
            for root, dirs, files in os.walk(directory):
                for name in dirs:
                    try:
                        os.chmod(os.path.join(root, name), 0o700)
                    except OSError:
                        pass
                for name in files:
                    try:
                        os.chmod(os.path.join(root, name), 0o600)
                    except OSError:
                        pass
