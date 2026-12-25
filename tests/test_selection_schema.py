"""A change of the entry of one operation in the schema of the protocol selects the test files that name that operation, not every test that
speaks to a host (src/lico_measure/schema_ops.py, asked by src/lico_measure/testmap.py; M31-P02c) - on a small schema written for the purpose,
and once on the schema of the real tree."""
import subprocess
from pathlib import Path

from lico_measure import schema_ops, testmap

OLD = '''"""A small schema."""
_ID = {"type": "string"}
_ROLE = {"type": "string", "enum": ["a", "b"]}
_CHOICE = {"model": _ID, "role": _ROLE}
INVENTORY = {"ping": "no fields", "choose": "a model", **MORE_INVENTORY}
REQUESTS = {"ping": {}, "choose": _CHOICE, "list": {"id": _ID}, **MORE_REQUESTS}
REPLIES = {"ping": {}, "choose": {"now": _ROLE}, "list": {}}
KNOWN = tuple(INVENTORY)


def request(op):
    return REQUESTS[op]
'''


def reached(old, new):
    found = schema_ops.changed_ops(OLD, OLD.replace(old, new))
    assert OLD.count(old) == 1
    return found and (sorted(found[0]), sorted(found[1]))


def test_a_change_of_an_entry_or_of_a_part_of_entries_reaches_the_operations_built_from_it_and_anything_else_reaches_everything():
    assert schema_ops.changed_ops(OLD, OLD) == (set(), set())
    # one entry: its operation, and the table by its own name
    assert reached('"list": {"id": _ID}', '"list": {"id": _ID, "more": _ID}') == (["list"], ["REQUESTS"])
    # a part of entries, through the constant built from it: every operation built from it, in every table
    assert reached('"enum": ["a", "b"]', '"enum": ["a", "b", "c"]') == (["choose"], ["REPLIES", "REQUESTS", "_CHOICE", "_ROLE"])
    # the words of the inventory: the operation, and the constant made from that table
    assert reached('"ping": "no fields"', '"ping": "nothing"') == (["ping"], ["INVENTORY", "KNOWN"])
    # an operation more or fewer, a function, a spread, a table that is no longer a literal: not a change of entries
    assert reached('"list": {}}', '"list": {}, "new": {}}') is None
    assert reached("return REQUESTS[op]", "return REQUESTS.get(op)") is None
    assert reached("**MORE_REQUESTS", "**OTHER_REQUESTS") is None
    assert reached('REPLIES = {"ping": {}, "choose": {"now": _ROLE}, "list": {}}', "REPLIES = dict(ping={})") is None
    # a function that reads a changed constant, or walks a table, answers for every operation
    walks = OLD + "\n\ndef every():\n    return [op for op in REQUESTS]\n"
    assert schema_ops.changed_ops(walks, walks.replace('"list": {"id": _ID}', '"list": {}')) is None
    reads = OLD + "\n\ndef role(value):\n    return value in _ROLE['enum']\n"
    assert schema_ops.changed_ops(reads, reads.replace('"enum": ["a", "b"]', '"enum": ["a"]')) is None


def test_the_files_that_name_an_operation_in_quotes_or_use_a_changed_table_in_their_code_are_found_and_a_mention_in_words_is_not(tmp_path):
    files = {
        "tests/test_choose.py": 'def test_it(conn):\n    conn.call(op="choose", model="m")\n',
        "tests/test_list.py": "def test_it(conn):\n    conn.call(op='list')\n",
        "tests/test_walks.py": "from lico_protocol import v1\n\ndef test_it():\n    assert v1.REQUESTS\n",
        "src/lico_protocol/more.py": '"""Merged into `REQUESTS` by the schema."""\nMORE_REQUESTS = {}\n',
        "src/lico_host/helper.py": "def choose(conn):\n    return conn.call(op='choose')\n",
        "tests/fixtures/said.jsonl": '{"op": "choose"}\n', "tests/fixtures/other.jsonl": '{"op": "list"}\n',
        schema_ops.SCHEMA: 'REQUESTS = {"choose": {}}\n',
    }
    for name, text in files.items():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(text)
    python, fixtures = schema_ops.namers({"choose"}, {"REQUESTS"}, sorted(files), tmp_path)
    assert python == {"tests/test_choose.py", "tests/test_walks.py", "src/lico_host/helper.py"}
    assert fixtures == {"said.jsonl"}
    assert schema_ops.namers(set(), set(), sorted(files), tmp_path) == (set(), set())


def test_the_schema_of_the_real_tree_is_of_the_shape_the_rule_reads_and_one_changed_entry_reaches_one_operation():
    root = Path(__file__).resolve().parents[1]
    text = (root / schema_ops.SCHEMA).read_text(encoding="utf-8")
    assert schema_ops.changed_ops(text, text) == (set(), set())
    assert schema_ops.changed_ops(text, text + "\nREQUESTS = {**REQUESTS, 'session.choose': {}}\n") is None    # a table assigned twice is another statement
    old = '    "status": _obj({}, _COMMON_REQ),\n'
    assert text.count(old) == 1
    changed = text.replace(old, '    "status": _obj({"more": {"type": STR}}, _COMMON_REQ),\n')
    assert schema_ops.changed_ops(text, changed) == ({"status"}, {"REQUESTS"})


def test_in_a_tree_a_changed_entry_selects_the_tests_that_name_its_operation_and_a_changed_function_selects_every_test_that_imports_the_schema(tmp_path):
    def git(*args):
        done = subprocess.run(["git", "-C", str(tmp_path), "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args], capture_output=True, text=True)
        assert done.returncode == 0, done.stderr
        return done.stdout

    speaks = "from lico_protocol import v1\n\ndef test_it():\n    assert v1.request({op!r}) is not None\n"
    files = {
        "src/lico_protocol/__init__.py": "", schema_ops.SCHEMA: OLD.replace(", **MORE_INVENTORY", "").replace(", **MORE_REQUESTS", ""),
        "tests/test_choose.py": speaks.format(op="choose"), "tests/test_list.py": speaks.format(op="list"), "tests/test_guard.py": "def test_it(): pass\n",
    }
    for name, text in files.items():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(text)
    git("init", "-q")
    git("add", "-A")
    git("commit", "-q", "-m", "first")
    tmap = {"areas": {"tests/test_choose.py": [], "tests/test_list.py": [], "tests/test_guard.py": []}, "always": {"tests": ["tests/test_guard.py"]}}
    schema = tmp_path / schema_ops.SCHEMA

    def asked():
        got = testmap.select([schema_ops.SCHEMA], tmap, git("ls-files", "-co", "--exclude-standard").splitlines(), tmp_path)
        return sorted(got.files), got.everything

    schema.write_text(files[schema_ops.SCHEMA].replace('"list": {"id": _ID}', '"list": {"id": _ID, "more": _ID}'))
    assert asked() == (["tests/test_guard.py", "tests/test_list.py"], False)
    schema.write_text(files[schema_ops.SCHEMA].replace("return REQUESTS[op]", "return REQUESTS.get(op)"))
    assert asked() == (["tests/test_choose.py", "tests/test_guard.py", "tests/test_list.py"], False)
