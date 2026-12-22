"""A test presses a session tab at the place the rig reads from the settled window (`ProductWindow.tab`, `tab_body`), never at a place it worked out itself.

The place of a tab changes when a tab is opened, closed or pinned (until M29-P17 also whenever a session spoke), and the window learns of that by
a list that comes when it comes: a place read before that list is the place of another tab after it. One test of the commit gate pressed the tab of another session that way 8 times in 60 runs
(2026-12-12, M28-P09). The two hand-written forms that were in 36 test files are refused here by their text. What a text rule cannot see (a place
kept in a variable and pressed later) is not refused: the rig's two functions are the way."""
import re

from lico_measure import testmap

BODY_BY_HAND = re.compile(r'\["rect"\]\[0\] \+ \w+\["close_rect"\]\[0\]')        # the point between the left edge of a tab and its close button
PRESS_FROM_A_LIST = re.compile(r'\.(click|move)\(.*\["tabs"\]\["items"\]')      # a press at a place taken from a list of tabs on the same line


def problems(files: dict[str, str]) -> list[str]:
    found = []
    for path, text in sorted(files.items()):
        for n, line in enumerate(text.splitlines(), 1):
            if BODY_BY_HAND.search(line):
                found.append(f"{path}:{n} works out the body of a tab by hand: use w.tab_body(session)")
            if PRESS_FROM_A_LIST.search(line):
                found.append(f"{path}:{n} presses at a place it took from a list of tabs: use w.tab(session) or w.tab_body(session)")
    return found


def test_no_test_works_out_the_place_of_a_session_tab_by_hand():
    tests = {str(p.relative_to(testmap.REPO)): p.read_text(errors="replace") for p in sorted((testmap.REPO / "tests").glob("*.py")) if p.name != "test_tab_press_rule.py"}
    assert len(tests) > 100, "the tests are read from the repository"
    assert problems(tests) == []


def test_the_rule_names_the_two_forms_and_lets_the_rigs_functions_pass():
    by_hand = 'w.click((tab["rect"][0] + tab["close_rect"][0]) / 2.0, (tab["rect"][1] + tab["rect"][3]) / 2.0)\n'
    from_a_list = 'u = w.ui()\nw.click(*centre(next(t for t in u["tabs"]["items"] if t["session"] == sid)["rect"]))\n'
    assert problems({"a.py": by_hand}) == ["a.py:1 works out the body of a tab by hand: use w.tab_body(session)"]
    assert problems({"b.py": from_a_list}) == ["b.py:2 presses at a place it took from a list of tabs: use w.tab(session) or w.tab_body(session)"]
    assert problems({"c.py": 'w.click(*w.tab_body(sid))\nw.click(*centre(w.tab(sid)["close_rect"]))\nassert len(w.ui()["tabs"]["items"]) == 2\n'}) == []
