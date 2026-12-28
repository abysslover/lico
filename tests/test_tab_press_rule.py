"""The records of the solid files are of the tree as it is. (The forms of source that this file is named after: tests/stage/tests/all/tree/forms.rs.)"""
import re

from lico_measure import solid, testmap

# ---- a record of a solid file is of the tree as it is (M30-P13) -----------------------------------------
#
# `tests/solid.toml` says which source files of the components are held by the tests of their own component, and the selection leaves the tests of the
# users of a component out of a change inside such a file. A record is the hash of the file and of the test code of its component when every small
# change of the file was noticed. A commit that changes the file, or the tests of its component, and leaves the record as it was would keep a line
# in the tree that says something nobody measured: the next change of the file would then have to find that out. So no commit holds such a record.
# The rule's own test, on small trees, is in tests/test_selection_solid.py.
#

def test_every_record_of_a_solid_file_is_of_the_file_and_of_the_tests_as_they_are():
    old = solid.stale(testmap.REPO)
    assert old == [], "measure them again (`python -m lico_measure.solid again`), which takes away those that no longer hold: " + "; ".join(f"{path}: {why}" for path, why in old)


# The records of the tree are looked over here too (moved from tests/test_selection_solid.py in M30-P19): a change of the records runs this file, which takes
# seconds, and not the tests of the tool, which build and run a made crate in the cage (20 s) and are due when the tool changes.

def test_the_records_of_the_tree_name_tracked_sources_of_components_once_and_in_order():
    found = list(solid.records().values())
    tracked = set(testmap.tracked())
    names = [r["file"] for r in found]
    assert names == sorted(set(names)), "one record a file, in order (the measure writes them so)"
    assert len(names) == 79, ("the number of solid files is written here so that a record cannot come or go unseen: a file that was made solid raises "
                              f"it, a file whose record was dropped lowers it, and either is said in the commit that changes this line (now {len(names)})")
    for r in found:
        assert r["file"] in tracked and solid.component_of(r["file"]) and not solid.TEST_FILE.search(r["file"]), r["file"]
        assert re.fullmatch(r"[0-9a-f]{64}", r["source"]) and re.fullmatch(r"[0-9a-f]{64}", r["tests"]) and r["changes"] >= 1, r
