"""M25-P28e in the real window: the sixth button of the bar (a magnifier) opens the word search of the whole machine; the words are typed on the input line, Enter asks the host (`find.words`, the index of this
machine), and the conversations that hold every word are listed: the title, the folder, and the saying when only a saying holds the words. The arrows and Enter, or a click, open a hit as a click on a card of
Chats does; Esc closes. The conversations are synthetic Claude records in a private HOME and the programs are the doubles of `src/host/adapters/*/simulator.py` (never the real ones). Whether the screen is
pleasant is the owner's gate G3. With `LICO_M25_SCREENS` set the test also saves the screens as pictures there, for the owner's look."""

from __future__ import annotations

import json
import os
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn, cli
from lico_measure.rig import private_dir
from lico_protocol import v1
from tests.gui_helpers import centre
from tests.test_bot_librarian import IN_ID, OUT_ID
from tests.adapter_helpers import claude_args, usual_umask, wait_for
from tests.domain_helpers import program_args
from tests.ssh_rig_helpers import chat_of_a_first_lico, dual_chat_server, dual_ssh_rig
from tests.test_find_words import a_world

THERE_ID = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"  # a conversation Claude wrote on the other computer
THERE_SAID = (("user", "where is the boat"), ("assistant", "the keeper of the lighthouse left at dawn"))
SCREENS = Path(os.environ["LICO_M25_SCREENS"]) if os.environ.get("LICO_M25_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        time.sleep(0.6)  # the picture is of the screen, which repaints a moment after the model changes
        w.png(SCREENS / name)


def old_world(w: ProductWindow) -> tuple[Path, Path]:
    """The records of `a_world` in the window's own HOME, made two hours old: a record that was written a moment ago is a conversation that runs in another terminal, and the host will not resume it."""
    folders = a_world(w.directory)
    then = time.time() - 7200
    for record in (Path(w.directory) / "home").rglob("*.jsonl"):
        os.utime(record, (then, then))
    return folders


def shown(w: ProductWindow) -> dict:
    return w.ui()["panel"]["words"]


def search(w: ProductWindow, text: str) -> dict:
    """The words are typed on the input line and Enter asks; the screen after the host has answered."""
    w.type_text(text)
    wait_for(lambda: w.ui()["panel"]["input"] == text)
    w.key("Return")
    return wait_for(lambda: (s := shown(w)) and s["asked"] == text and not s["pending"] and s)


def open_screen(w: ProductWindow) -> dict:
    buttons = w.ui()["toolbar"]["buttons"]
    words = next(b for b in buttons if b["id"] == "words")  # M27-P04: the magnifier is the fourth icon (the theme is the last one now)
    assert (words["icon"], words["label"]) == ("search", "Search words"), buttons
    w.click(*centre(words["rect"]))
    return wait_for(lambda: (u := w.ui())["panel"] and u["panel"]["title"] == "Search words" and u["panel"]["text_entry"] and u["panel"])


def test_the_sixth_button_opens_the_screen_and_the_words_find_the_title_the_saying_and_the_folder():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory)) as w:
            a, other = old_world(w)  # the records are where the window's host (its own private HOME) keeps them
            opened = open_screen(w)
            assert any("Type the words you look for" in line for line in opened["body"]), opened["body"]
            shot(w, "words_1_open.png")
            found = search(w, "ferry")
            assert {h["handle"] for h in found["hits"]} == {f"claude:{IN_ID}", f"claude:{OUT_ID}"} and found["matched"] == 2, found
            body = w.ui()["panel"]["body"]
            assert any("Claude" in line and "ferry" in line.lower() for line in body) and any(str(a.resolve()) in line for line in body), body
            shot(w, "words_2_title.png")
            said = search(w, "binder")
            assert [h["handle"] for h in said["hits"]] == [f"claude:{IN_ID}"] and "binder" in said["hits"][0]["said"], said
            assert any('"' in line and "binder" in line for line in w.ui()["panel"]["body"]), "the saying is quoted under the folder"
            path = search(w, "alphabet")
            assert [h["handle"] for h in path["hits"]] == [f"claude:{OUT_ID}"] and path["hits"][0]["said"] is None and path["hits"][0]["folder"] == str(other.resolve()), path
            shot(w, "words_3_path.png")
            nothing = search(w, "ferry lighthouse")
            assert nothing["hits"] == [] and any("Nothing has all of" in line for line in w.ui()["panel"]["body"])
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            assert len(w.ui()["rows"]) == 0, "closing the screen opened nothing"


def test_a_hit_opens_as_a_card_of_chats_does_by_the_arrows_and_enter_or_by_a_click():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory)) as w:
            old_world(w)
            open_screen(w)
            search(w, "ferry")
            assert shown(w)["focus"] is None, "the keys start on the input line"
            w.key("Down")
            assert wait_for(lambda: (s := shown(w)) and s["focus"] == 0 and s), "Down moves onto the first hit"
            w.key("Up")
            assert wait_for(lambda: shown(w)["focus"] is None), "and Up back to the input line"
            w.key("Down", "Return")
            wait_for(lambda: w.ui()["panel"] is None)
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            assert w.ui()["rows"][0]["provider"] == "claude", w.ui()["rows"]
        with ProductWindow(host_binary=LICO, host_args=program_args(directory)) as w:
            old_world(w)
            open_screen(w)
            found = search(w, "binder")
            assert [h["handle"] for h in found["hits"]] == [f"claude:{IN_ID}"], found
            u = w.ui()
            first = next(i for i, text in enumerate(u["panel"]["body"]) if "Claude" in text)
            y0, y1 = next(line[:2] for line in u["layout"]["lines"] if line[2] == first)
            w.click(u["layout"]["list_w"] + 200, (y0 + y1) / 2)  # a click on the line of the hit opens it
            wait_for(lambda: w.ui()["panel"] is None and len(w.ui()["rows"]) == 1)
            assert w.ui()["rows"][0]["provider"] == "claude", w.ui()["rows"]


def test_the_magnifier_looks_in_the_chats_kept_on_the_computer_of_the_left_side_and_a_hit_opens_from_its_record():
    """M30-P03: when the left side is on another computer, the magnifier looks in the chats kept in the home of that computer (the host asks it over ssh, `find.words` with
    `ssh_host`), says so on the screen, and a hit opens from its record there as a card of Chats does. The chat is made by a first Lico with a state folder of its own (as on another
    computer of the person), so the Lico of the window holds no line of it. `ssh` is the stand-in that runs what it is asked in a folder of this machine and the model is a double."""
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        server = dual_chat_server(("remote-llama",), "Remote SSH reply OK")
        try:
            cfg, mock = dual_ssh_rig(root)
            far_home = (root / "remote_hosts" / "gpu-box" / "user_home").resolve()
            c_args, _ = claude_args(root)
            host_args = [*c_args, "--ssh", str(mock), "--ssh-config", str(cfg)]
            made: dict[str, str] = {}

            def setup(win):
                made.update(sid=chat_of_a_first_lico(root, win, server.port, host_args, far_home))

            with ProductWindow(host_binary=LICO, host_args=host_args, before_window=setup, env_extra={"LANG": "C.UTF-8"}) as w:
                conn, name = Conn(w.socket), made["sid"]
                # the left side is on this computer: the screen names no other computer, and the words of the chat kept there are not found here
                here = open_screen(w)
                assert shown(w)["there"] is None and not any("kept on" in line for line in here["body"]), here["body"]
                assert search(w, "reply ssh")["hits"] == [], "a search of this computer does not reach the other"
                w.key("Escape")
                wait_for(lambda: w.ui()["panel"] is None)
                # the person picks the other computer on the left, and the magnifier says where it looks now
                w.click(*centre(wait_for(lambda: w.ui()["sidebar"]["host_rect"])))
                popup = wait_for(lambda: (s := w.ui()["sidebar"]) and s["host_popup_open"] and s["host_items"] and s)
                w.click(*centre(next(i for i in popup["host_items"] if i["host"] == "gpu-box")["rect"]))
                wait_for(lambda: (s := w.ui()["sidebar"]) and s["ssh_host"] == "gpu-box" and s["loading"] is None and s)
                opened = open_screen(w)
                assert shown(w)["there"] == "gpu-box" and "the chats kept on gpu-box (Local LLM, Claude, Codex)" in " ".join(opened["body"]), opened["body"]
                shot(w, "words_there_1_the_screen_says_where_it_looks.png")
                # two words of what the model said: the chat, its folder there and the saying, and no session of this Lico holds it yet
                found = search(w, "reply ssh")
                hit = found["hits"][0]
                assert (len(found["hits"]), found["matched"], hit["handle"], hit["program"], hit["ssh_host"], hit["open"]) == (1, 1, f"local:{name}", "local", "gpu-box", None), found
                assert "Remote SSH reply OK" in hit["said"] and hit["folder"] == str(far_home) and "remember the number 42" in hit["title"], hit
                body = w.ui()["panel"]["body"]
                assert any("Local LLM" in line and "remember the number 42" in line for line in body) and any(str(far_home) in line for line in body), body
                assert any("Remote SSH reply OK" in line for line in body) and any("in the chats kept on gpu-box" in line for line in body), body
                shot(w, "words_there_2_a_chat_found_by_what_was_said.png")
                # the question and the answer of the host are of the published protocol, and the command line asks the same
                request = {"op": "find.words", "query": "reply ssh", "ssh_host": "gpu-box"}
                answer = conn.call(**request)
                assert v1.validate_request("find.words", request) == [] and v1.validate_response("find.words", answer) == [], (v1.validate_request("find.words", request), v1.validate_response("find.words", answer))
                assert (answer["ssh_host"], [h["handle"] for h in answer["hits"]], answer["next"]) == ("gpu-box", [f"local:{name}"], None), answer
                printed = cli(w, "find", "reply", "ssh", "--ssh-host", "gpu-box")
                assert printed.returncode == 0 and f"local:{name}" in printed.stdout and "in the chats kept on gpu-box" in printed.stdout, (printed.stdout, printed.stderr)
                refused = cli(w, "find", "reply", "--ssh-host", "no-such-box")
                assert refused.returncode == 2 and json.loads(refused.stdout)["ok"] == 0, (refused.stdout, refused.stderr)
                # by the title (the first words of the person), and words no chat there holds
                titled = search(w, "number remember")
                assert [h["handle"] for h in titled["hits"]] == [f"local:{name}"] and titled["hits"][0]["said"] is None, titled
                nothing = search(w, "reply lighthouse")
                assert nothing["hits"] == [] and any("Nothing has all of" in line and "in the chats kept on gpu-box" in line for line in w.ui()["panel"]["body"]), w.ui()["panel"]["body"]
                shot(w, "words_there_3_nothing_found_there.png")
                # M30-P09: a conversation Claude wrote there under an account of that computer is found the same way, with its program and its account; one of an account Lico does not know is not read
                account = json.loads(cli(w, "account", "create", "--provider", "claude", "--label", "Cluster", "--ssh-host", "gpu-box").stdout)["account"]
                for owner in (account, "a-stranger"):
                    record = far_home / ".local/state/lico/accounts" / owner / "claude/projects/-srv-work" / f"{THERE_ID}.jsonl"
                    record.parent.mkdir(parents=True)
                    record.write_text("".join(json.dumps({"type": kind, "cwd": "/srv/work", "message": {"role": kind, "content": text}}) + "\n" for kind, text in THERE_SAID))
                theirs = search(w, "lighthouse keeper")
                hit = theirs["hits"][0]
                assert (len(theirs["hits"]), theirs["matched"], hit["handle"], hit["program"], hit["ssh_host"], hit["folder"]) == (1, 1, f"claude:{THERE_ID}@{account}", "claude", "gpu-box", "/srv/work"), theirs
                answer = conn.call(op="find.words", query="lighthouse keeper", ssh_host="gpu-box")
                assert v1.validate_response("find.words", answer) == [] and [(h["handle"], h["account"]) for h in answer["hits"]] == [(hit["handle"], account)], (v1.validate_response("find.words", answer), answer)
                body = w.ui()["panel"]["body"]
                assert "the keeper of the lighthouse left at dawn" in hit["said"] and any("Claude" in line and "where is the boat" in line for line in body) and any("/srv/work" in line for line in body), (hit, body)
                shot(w, "words_there_5_a_conversation_of_claude_found_there.png")
                # Down and Enter on the hit: the screen closes and the chat opens from its record there, with what was said, and no turn is asked of the model
                search(w, "reply ssh")
                w.key("Down", "Return")
                wait_for(lambda: w.ui()["panel"] is None)
                sid = wait_for(lambda: (items := w.ui()["tabs"]["items"]) and items[0]["session"])
                wait_for(lambda: (u := w.ui())["selected"] == sid and any("remember the number 42" in line for line in u["shown_lines"]) and any("Remote SSH reply OK" in line for line in u["shown_lines"]))
                wait_for(lambda: next(s for s in conn.call(op="status")["sessions"] if s["session"] == sid)["state"] == "running")
                registry = Path(w.directory) / "state" / "lico" / "registry" / "sessions.json"
                assert wait_for(lambda: [e["provider_session"] for e in json.loads(registry.read_text())["sessions"]] == [name]), "a session of this Lico that holds the record of the other"
                assert len(server.bodies) == 1, "opening a hit asks the model nothing"
                shot(w, "words_there_4_the_hit_opened_from_its_record.png")
                # a later search names the open session, and Enter comes back to its tab instead of opening the conversation twice
                open_screen(w)
                again = search(w, "reply ssh")
                assert [(h["handle"], h["open"]) for h in again["hits"]] == [(f"local:{name}", sid)], again
                w.key("Down", "Return")
                wait_for(lambda: w.ui()["panel"] is None and w.ui()["selected"] == sid)
                assert [t["session"] for t in w.settled()["tabs"]["items"]] == [sid]
        finally:
            server.close()
