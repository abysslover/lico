"""M25-P30: the window of a conversation that another process holds says so in its status line, draws no box and takes no key (the host is the one with the simulator of `agy acp`, never the real program).

What the unit tests of the window cannot see is here: the mark that comes through the real status of a real host, the keys of a real X server going nowhere, and the box coming back by itself
when the other process lets the conversation go.
"""

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import Xvfb, private_dir

from tests.gui_helpers import menu_client
from tests.test_agy_session import agy_host, folder_in, new_agy, say
from tests.test_codex_adapter import wait_for
from tests.test_first_view import ui, xdo
from tests.test_read_only_held import hold, release
from tests.test_recovery import registered


def test_the_window_of_a_held_conversation_is_read_only_and_the_box_comes_back_when_the_holder_is_gone():
    with private_dir() as directory:
        xvfb = Xvfb()
        display = xvfb.display
        host = client = process = None
        try:
            folder = folder_in(directory)
            host, _log, _received = agy_host(directory)
            conn = Conn(host.socket)
            sid, generation = new_agy(conn, folder)
            say(conn, sid, generation, "a", "hello")
            conversation = wait_for(lambda: registered(directory).get(sid, {}).get("provider_session"))
            client = menu_client(host, display)
            client.send(f"show {sid}")
            client.expect("state", "subscribed")

            ui(client, lambda u: u["selected"] == sid and u["editor"]["rect"] is not None)
            xdo(display, "type", "--delay", "15", "free")
            ui(client, lambda u: u["editor"]["text"] == "free")
            assert "읽기 전용" not in ui(client)["header"], "nobody else holds it"

            process = hold(directory, conversation)
            held = ui(client, lambda u: "읽기 전용" in u["header"], timeout=20)
            assert "(sleep)" in held["header"], held["header"]
            xdo(display, "type", "--delay", "15", "more")
            xdo(display, "key", "BackSpace", "Delete", "Left", "ctrl+z", "Return")      # the editing keys too: none of them touches the draft or sends it
            state = ui(client)
            assert state["editor"]["text"] == "free", "the keys went nowhere and the draft is as it was"
            assert not [r for r in conn.call(op="status")["sessions"] if r["session"] == sid][0].get("approvals"), "nothing was sent that the program would have asked about"

            release(process)
            process = None
            ui(client, lambda u: "읽기 전용" not in u["header"], timeout=20)
            xdo(display, "type", "--delay", "15", " again")
            ui(client, lambda u: u["editor"]["text"] == "free again")
        finally:
            if process is not None:
                release(process)
            if client and client.proc.poll() is None:
                client.kill()
            if host:
                host.stop()
            xvfb.stop()
