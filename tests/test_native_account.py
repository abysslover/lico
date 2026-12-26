"""M11-P01: the provider's own default home as a visible `Native` entry (reserved ids `native-claude` and `native-codex`): open by default since M22-P02 (the person's `off` closes
it), listed and resumed in place with the provider's own login (a Native session gets the default home and nothing of a managed account), one listing rule for all
accounts, a choice kept in settings, the label beside the target, and the tool `create` that never switches a Native caller to another account. Synthetic homes and
mocked providers only: no real home of the owner is read and no turn is billable."""

from __future__ import annotations

import json
import os
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn, cli, start
from lico_measure.rig import private_dir
from lico_protocol import v1
from tests.account_helpers import account
from tests.account_helpers import environ_of, status_of
from tests.domain_helpers import _seed_claude_jsonl, _seed_codex_jsonl
from tests.adapter_helpers import argv_of
from tests.adapter_helpers import sent as codex_sent, usual_umask, wait_for
from tests.adapter_helpers import claude_args
from tests.adapter_helpers import codex_args

CODEX_NEW = "019a3333-4444-7000-8000-0000000000c3"


def _host(directory: str, root: Path, codex_home=lambda home: str(home / ".codex")):
    home = root / "synthetic-home"
    home.mkdir(mode=0o700)
    c_args, c_rec = claude_args(root)
    x_args, x_rec = codex_args(root)
    env = {"HOME": str(home), "CLAUDE_CONFIG_DIR": str(home / ".claude"), "CODEX_HOME": codex_home(home)}
    host, log = start(directory, extra=["--text", "--state-dir", str(root / "state"), *c_args, *x_args], sessions=0, producing=0, env_overrides=env)
    return host, log, home, c_rec, x_rec


def _seed_default_homes(home: Path, proj: Path) -> None:
    _seed_claude_jsonl(home / ".claude", "p", "cl-nat-old", str(proj), "native old task", "old answer", 1_760_000_100)
    _seed_claude_jsonl(home / ".claude", "p", "cl-nat-new", str(proj), "native new task", "new answer", 1_760_000_500)
    _seed_codex_jsonl(home / ".codex", CODEX_NEW, str(proj), "codex native task", "codex native answer", 1_760_000_600)


def test_native_is_listed_open_by_default_and_off_closes_it_and_one_rule_serves_every_account():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, home, _c, _x = _host(directory, root)
        try:
            conn = Conn(host.socket)
            acc_c, _acc_x = account(conn, "ClaudeWork", "claude"), account(conn, "CodexWork", "codex")
            _seed_default_homes(home, proj)

            listed = conn.call(op="account.list")
            assert v1.validate_response("account.list", listed) == [], listed
            nat = {n["provider"]: n for n in listed["native"]}
            assert nat["claude"]["account"] == "native-claude" and nat["claude"]["label"] == "Native (~/.claude)", nat
            assert nat["codex"]["account"] == "native-codex" and nat["codex"]["label"] == "Native (~/.codex)", nat
            assert nat["claude"]["state"] == "on" and nat["claude"]["chosen"] is None and nat["claude"]["chats"] == 2 and nat["codex"]["chats"] == 1, nat
            assert [a["account"] for a in listed["accounts"]] == [acc_c, _acc_x], "the managed accounts are not touched"

            # nothing was chosen: the chats of the default homes are listed (no question first), and a session can be made on them
            everyone = conn.call(op="session.chats", cwd=str(proj))
            assert [i["provider_session"] for i in everyone["items"]] == [CODEX_NEW, "cl-nat-new", "cl-nat-old"], "no account named: every account that is open, Native included"
            only = conn.call(op="session.chats", cwd=str(proj), account="native-claude")
            assert only["ok"] == 1 and v1.validate_response("session.chats", only) == [], only
            assert [i["provider_session"] for i in only["items"]] == ["cl-nat-new", "cl-nat-old"], only
            assert {i["account"] for i in only["items"]} == {"native-claude"} and {i["account_label"] for i in only["items"]} == {"Native (~/.claude)"}
            assert conn.call(op="session.chats", cwd=str(proj), account=acc_c)["total"] == 0, "a managed account lists only its own home"
            latest = json.loads(cli(host, "chat", "latest", "--cwd", str(proj), "--account", "native-claude").stdout)
            assert [i["provider_session"] for i in latest["items"]] == ["cl-nat-new"], latest
            wrong = conn.call(op="session.create", kind="codex", account="native-claude", cwd=str(proj), mode="auto")
            assert wrong["ok"] == 0 and wrong["error"] == "bad_request", "Native of one provider is not an account of the other"
            assert conn.call(op="settings.set", native_claude="maybe")["ok"] == 0

            # `off` is the person's choice, kept in the settings and per provider: no chat of that home is listed or read, and a session cannot be made on it
            off = conn.call(op="settings.set", native_claude="off")
            assert off["ok"] == 1 and off["settings"]["native_claude"] == "off", off
            nat = {n["provider"]: n for n in conn.call(op="account.list")["native"]}
            assert (nat["claude"]["state"], nat["claude"]["chosen"], nat["claude"]["chats"], nat["codex"]["state"]) == ("off", "off", None, "on"), nat
            assert [i["provider_session"] for i in conn.call(op="session.chats", cwd=str(proj))["items"]] == [CODEX_NEW], "Codex stays open: the choice is per provider"
            closed = conn.call(op="session.chats", cwd=str(proj), account="native-claude")
            assert closed["ok"] == 0 and closed["error"] == "native_off", closed
            refused = conn.call(op="session.create", kind="claude", account="native-claude", cwd=str(proj), mode="auto")
            assert refused["ok"] == 0 and refused["error"] == "native_off", refused

            # "ask" takes the choice back, which is the default: on
            assert conn.call(op="settings.set", native_claude="ask")["settings"].get("native_claude") is None
            assert [i["provider_session"] for i in conn.call(op="session.chats", cwd=str(proj))["items"]] == [CODEX_NEW, "cl-nat-new", "cl-nat-old"]
        finally:
            host.stop()


def test_the_default_home_of_codex_is_where_CODEX_HOME_says_and_a_relative_one_is_no_home():
    """M28-P10-S6: every host of these tests had CODEX_HOME at `~/.codex`, where the host looks without it, so a host that read no CODEX_HOME passed them all."""
    other_id = "019a3333-4444-7000-8000-0000000000c4"
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, home, _c, _x = _host(directory, root, codex_home=lambda home: str(home / "other" / "codex-home"))
        try:
            conn = Conn(host.socket)
            _seed_codex_jsonl(home / "other" / "codex-home", CODEX_NEW, str(proj), "the task where CODEX_HOME says", "an answer", 1_760_000_600)
            for n, sid in enumerate((other_id, other_id[:-1] + "5")):       # two chats where Codex would look without the variable: they are not this host's
                _seed_codex_jsonl(home / ".codex", sid, str(proj), "a task in the default place", "an answer", 1_760_000_700 + n)
            codex = {n["provider"]: n for n in conn.call(op="account.list")["native"]}["codex"]
            assert (codex["label"], codex["chats"]) == ("Native (~/other/codex-home)", 1), codex
            listed = conn.call(op="session.chats", cwd=str(proj), account="native-codex")
            assert [i["provider_session"] for i in listed["items"]] == [CODEX_NEW], listed
        finally:
            host.stop()
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        host, _log, home, _c, _x = _host(directory, root, codex_home=lambda home: "relative/codex-home")
        try:
            _seed_codex_jsonl(home / ".codex", other_id, str(root), "a task in the default place", "an answer", 1_760_000_700)
            codex = {n["provider"]: n for n in Conn(host.socket).call(op="account.list")["native"]}["codex"]
            assert (codex["label"], codex["state"], codex["chats"]) == ("Native (~/.codex)", "on", None), ("a relative CODEX_HOME is no home: nothing is counted, and not the default place either", codex)
        finally:
            host.stop()


def test_a_native_session_resumes_in_place_with_the_default_home_and_nothing_of_a_managed_account():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, home, c_rec, x_rec = _host(directory, root)
        try:
            conn = Conn(host.socket)
            acc_c, acc_x = account(conn, "ClaudeWork", "claude"), account(conn, "CodexWork", "codex")
            _seed_default_homes(home, proj)
            assert conn.call(op="settings.set", native_claude="on", native_codex="on")["ok"] == 1

            made = conn.call(op="session.create", kind="claude", account="native-claude", cwd=str(proj), mode="auto", resume_latest=True)
            assert made["ok"] == 1 and made["resumed"] is True and made["resumed_chat"]["provider_session"] == "cl-nat-new", made
            wait_for(lambda: any("--resume" in av and "cl-nat-new" in av for av in argv_of(c_rec)))
            env = environ_of(host, conn, made["session"])
            assert env["HOME"] == str(home) and env["CLAUDE_CONFIG_DIR"] == str(home / ".claude"), env
            assert not any(acc_c in v or acc_x in v for v in env.values()), "no path of a managed account reaches a Native session"
            entry = status_of(conn, made["session"])
            assert entry["native"] == "Native (~/.claude)" and entry.get("account") is None, entry

            made_x = conn.call(op="session.create", kind="codex", account="native-codex", cwd=str(proj), mode="auto", resume_latest=True)
            assert made_x["ok"] == 1 and made_x["resumed_chat"]["provider_session"] == CODEX_NEW, made_x
            wait_for(lambda: any(m.get("method") == "thread/resume" and m.get("params", {}).get("threadId") == CODEX_NEW for m in codex_sent(x_rec)))
            env_x = environ_of(host, conn, made_x["session"])
            assert env_x["HOME"] == str(home) and env_x["CODEX_HOME"] == str(home / ".codex"), env_x
            assert status_of(conn, made_x["session"])["native"] == "Native (~/.codex)"

            # the chat is now open in a tab of ours: the list says so, and a second Resume shows that tab again
            again = conn.call(op="session.create", kind="claude", account="native-claude", cwd=str(proj), mode="auto", resume_latest=True)
            assert again["ok"] == 1 and again["already_open"] is True and again["session"] == made["session"], again

            # a session keeps the account it was started with: turning Native off hides the entry for new sessions only
            assert conn.call(op="settings.set", native_claude="off")["ok"] == 1
            assert status_of(conn, made["session"])["native"] == "Native (~/.claude)"
            gone = conn.call(op="session.create", kind="claude", account="native-claude", cwd=str(proj), mode="auto")
            assert gone["ok"] == 0 and gone["error"] == "native_off", gone
        finally:
            host.stop()


def test_the_default_home_stays_open_when_a_managed_account_is_added_and_it_is_labelled_native():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, home, c_rec, _x = _host(directory, root)
        try:
            conn = Conn(host.socket)
            _seed_default_homes(home, proj)
            nat = {n["provider"]: n for n in conn.call(op="account.list")["native"]}
            assert (nat["claude"]["state"], nat["claude"]["chosen"]) == ("on", None), "on by default, whatever else exists"
            listed = conn.call(op="session.chats", cwd=str(proj))
            assert [i["provider_session"] for i in listed["items"]] == [CODEX_NEW, "cl-nat-new", "cl-nat-old"] and {i["account"] for i in listed["items"]} == {"native-claude", "native-codex"}, listed
            made = conn.call(op="session.create", kind="claude", cwd=str(proj), mode="auto")
            assert made["ok"] == 1 and status_of(conn, made["session"])["native"] == "Native (~/.claude)"
            # a managed account does not close the default home any more (M22-P02): only the person's `off` does
            account(conn, "ClaudeWork", "claude")
            assert {n["provider"]: n["state"] for n in conn.call(op="account.list")["native"]}["claude"] == "on"
            after = conn.call(op="session.chats", cwd=str(proj))["items"]
            assert [i["provider_session"] for i in after if i["provider"] == "claude" and i["open_session"] is None] == ["cl-nat-new", "cl-nat-old"], "Claude: still listed beside the managed account"
            assert [i["provider_session"] for i in after if i["provider"] == "codex"] == [CODEX_NEW]
        finally:
            host.stop()


def test_the_choice_is_set_over_the_command_line_and_the_default_home_files_are_only_listed_never_opened():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, _log, home, _c, _x = _host(directory, root)
        try:
            conn = Conn(host.socket)
            account(conn, "ClaudeWork", "claude")
            _seed_default_homes(home, proj)
            secret = home / ".claude" / ".credentials.json"
            secret.write_text('{"canary": "never-read"}\n')
            secret.chmod(0)  # a credential file nobody may open: counting and listing must not need it
            done = json.loads(cli(host, "settings", "--native-claude", "on").stdout)
            assert done["ok"] == 1 and done["settings"]["native_claude"] == "on", done
            assert json.loads(cli(host, "settings", "--native-claude", "ask").stdout)["settings"].get("native_claude") is None
            nat = {n["provider"]: n for n in conn.call(op="account.list")["native"]}
            assert nat["claude"]["chats"] == 2, "the count came from the transcripts, not from the credential file"
            assert conn.call(op="settings.set", native_claude="on")["ok"] == 1
            assert conn.call(op="session.chats", cwd=str(proj), account="native-claude")["total"] == 2
            secret.chmod(0o600)
        finally:
            host.stop()


def test_the_tool_create_keeps_a_native_caller_native_and_an_agent_may_ask_for_native_only_when_it_is_on():
    from tests.adapter_helpers import status_of as claude_status
    from tests.domain_helpers import World
    from tests.test_tool_create import call, rows, wants
    from tests.test_tool_send import decide, host_of

    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        project = (root / "work").resolve()
        project.mkdir(mode=0o700)
        host, log, received = host_of(directory)
        try:
            w = World(directory, host, log, received)
            assert w.conn.call(op="settings.set", agent_talk=False)["ok"] == 1  # (the question is what this test looks at)
            managed = account(w.conn, "ClaudeWork", "claude")
            assert w.conn.call(op="settings.set", native_claude="on")["ok"] == 1
            nat = w.conn.call(op="session.create", kind="claude", account="native-claude", cwd=str(project), name="Nat")
            man = w.conn.call(op="session.create", kind="claude", account=managed, cwd=str(project), name="Man")
            assert nat["ok"] == 1 and man["ok"] == 1
            native_caller, native_gen = nat["session"], nat["generation"]

            # a Native caller's new session of the same kind stays Native: it is not moved to the managed default
            before = {r["session"] for r in rows(w)}
            number = wants(w, native_caller)
            assert decide(w, native_caller, native_gen, number, "allow")["outcome"] == "done"
            [new] = [r for r in rows(w) if r["session"] not in before]
            assert new.get("account") is None and new["native"] == "Native (~/.claude)", new

            # an agent on a managed account may ask for Native by name: the card says so, and one yes makes one Native session
            before = {r["session"] for r in rows(w)}
            number = wants(w, man["session"], account="native")
            card = claude_status(w.conn, man["session"])["approvals"][0]
            assert "account: Native (~/.claude)" in card["prompt"], card
            assert decide(w, man["session"], man["generation"], number, "allow")["outcome"] == "done"
            [asked] = [r for r in rows(w) if r["session"] not in before]
            assert asked.get("account") is None and asked["native"] == "Native (~/.claude)", asked

            # any other account is not an agent's choice (it is ignored), and Native that is off is refused at the call
            before = {r["session"] for r in rows(w)}
            number = wants(w, man["session"], account=managed)
            card = claude_status(w.conn, man["session"])["approvals"][0]
            assert "account:" not in card["prompt"], "an agent cannot name a managed account: the card says nothing of one"
            w.conn.call(op="approval.answer", session=man["session"], generation=man["generation"], approval_id=number, answer="deny")
            assert w.conn.call(op="settings.set", native_claude="off")["ok"] == 1
            failed, text = call(w.config(man["session"]), "create", account="native")
            assert failed and "native_off" in text, text
        finally:
            host.stop()
