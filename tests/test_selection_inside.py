"""A change of a source of a component that leaves what other crates can name of it as it was selects the component's own tests and the tests of the
component's own area, and no test of the other modules that use it (src/lico_measure/inside.py, asked by src/lico_measure/testmap.py; M31-P02b) -
on a small git tree written for the purpose, and once on the map of the real tree."""
import subprocess

from lico_measure import inside, testmap

HOSTD = "src/host/hostd/src/"
GUARD, HOST, OWN = "tests/test_guard.py", "tests/test_host.py", "tests/test_own.py"
TMAP = {"areas": {GUARD: [], HOST: ["host"], OWN: ["own"]}, "rust": {"modules": {"x": ["host"]}}, "always": {"tests": [GUARD]},
        "component_areas": {"lico-a": ["own"]}, "inert": [{"glob": "**/*.md", "reason": "documents"}]}
KEEP = "components/a/src/keep.rs"
KEEP_TEXT = """//! Keeps a count.
pub const CAP: usize = 4;
const STEP: usize = 1;

pub struct Keep { solid: usize }

pub(crate) struct Seen {
    pub at: u64,
}

impl Keep {
    pub fn add(&mut self, more: usize) -> bool {
        if self.solid + more > CAP {
            return false;
        }
        self.solid += step(more);
        true
    }
}

fn step(more: usize) -> usize {
    more * STEP
}
"""
TREE = {
    "components/a/Cargo.toml": '[package]\nname = "lico-a"\nversion = "0.0.1"\n',
    "components/a/src/lib.rs": "pub mod keep;\n", KEEP: KEEP_TEXT,
    "components/b/Cargo.toml": '[package]\nname = "lico-b"\nversion = "0.0.1"\n\n[dependencies]\nlico-a = { path = "../a" }\n',
    "components/b/src/lib.rs": "pub fn g() { lico_a::keep::CAP; }\n",
    HOSTD + "lib.rs": "pub mod x;\n", HOSTD + "x.rs": "use lico_a::keep::Keep;\n",
    GUARD: "def test_it(): pass\n", HOST: "def test_it(): pass\n", OWN: "def test_it(): pass\n",
}


def git(root, *args):
    done = subprocess.run(["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args], capture_output=True, text=True)
    assert done.returncode == 0, done.stderr
    return done.stdout


def write(root, files):
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)


def asked(root, path=KEEP, tmap=TMAP):
    got = testmap.select([path], tmap, git(root, "ls-files", "-co", "--exclude-standard").splitlines(), root)
    return got, next(why for p, why in got.reasons if p == path)


def test_the_lines_another_crate_can_see_are_the_plain_pub_items_the_public_types_whole_and_the_impl_of_a_trait():
    text = '''#![forbid(unsafe_code)]
use std::fmt; // not shown
pub use std::path::PathBuf;
pub(super) const LIMIT: usize = 4;
const TABLE: [Row; 2] = [
    Row { at: 1 },
    Row { at: 2 },
];
#[derive(Debug)]
pub struct Shown {
    pub name: String,
    kept: u32,
}
#[derive(Clone)]
pub(crate) struct Hidden {
    pub at: u64,
}
struct Row { at: u64 }
pub enum Kind { One, Two }
pub trait Told {
    fn told(&self) -> String;
}
trait Quiet {
    fn quiet(&self);
}
impl Shown {
    pub fn long(
        &self,
        more: usize,
    ) -> usize {
        self.kept as usize + more
    }
    pub(super) fn near(&self) -> u32 { self.kept }
    fn far(
        &self,
    ) -> u32 {
        self.kept
    }
}
impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}
impl Iterator for Hidden {
    type Item = u64;
    fn next(&mut self) -> Option<u64> { None }
}
macro_rules! own {
    ($x:expr) => { $x };
}
#[macro_export]
macro_rules! told {
    ($x:expr) => { $x };
}
thread_local! {
    static SEEN: u8 = 0;
}
#[cfg(test)]
mod tests {
    pub fn helper() {}
}
'''
    assert inside.public_lines(text) == [
        "#![forbid(unsafe_code)]", "pub use std::path::PathBuf;",
        "#[derive(Debug)]", "pub struct Shown {", "pub name: String,", "kept: u32,", "}",
        "pub enum Kind { One, Two }", "pub trait Told {", "fn told(&self) -> String;", "}",
        "impl Shown {", "pub fn long(", "&self,", "more: usize,", ") -> usize {",
        "impl fmt::Display for Shown {", "fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {", "}",
        "impl Iterator for Hidden {", "type Item = u64;", "fn next(&mut self) -> Option<u64> { None }", "}",
        "#[macro_export]", "macro_rules! told {", "($x:expr) => { $x };", "}",
        "thread_local! {",
    ]
    assert inside.public_lines("") == [] and inside.public_lines("fn a() {}\nstruct B;\n") == []


def test_a_change_that_leaves_the_face_of_a_component_as_it_was_selects_its_own_tests_and_the_tests_of_its_area(tmp_path):
    root = tmp_path / "tree"
    root.mkdir()
    git(root, "init", "-q")
    write(root, TREE)
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "the tree")
    inside_edits = {
        "a body": KEEP_TEXT.replace("self.solid += step(more);", "self.solid += step(more) + far(0);\n        note(\"a new text\");"),
        "a new private function and a private constant": KEEP_TEXT + "\nconst FAR: usize = 9;\n\npub(super) fn far(n: usize) -> usize {\n    n + FAR\n}\n",
        "a field of a type of the crate only": KEEP_TEXT.replace("    pub at: u64,\n", "    pub at: u64,\n    pub ticks: u64,\n"),
    }
    for what, text in inside_edits.items():
        write(root, {KEEP: text})
        got, why = asked(root)
        assert got.files == {GUARD, OWN} and got.components == {"lico-a", "lico-b"} and not got.cargo and not got.everything, (what, why)
        assert "what other crates could name of it" in why and "the tests of its area (own)" in why, what
    write(root, {KEEP: KEEP_TEXT, "components/a/src/near.rs": "pub(crate) fn near() -> u8 {\n    1\n}\n"})
    assert asked(root, "components/a/src/near.rs")[0].files == {GUARD, OWN}, "a new file that shows nothing"
    write(root, {KEEP: KEEP_TEXT + "\npub fn far(n: usize) -> usize {\n    n\n}\n"})
    assert asked(root)[0].files == {GUARD, OWN}, "a new public function: no module that was a user names it, and the one that begins to is a change of its own"
    face_edits = {
        "a public constant taken away": KEEP_TEXT.replace("pub const CAP: usize = 4;\n", ""),
        "a public signature": KEEP_TEXT.replace("pub fn add(&mut self, more: usize) -> bool {", "pub fn add(&mut self, more: usize, twice: bool) -> bool {"),
        "a public constant": KEEP_TEXT.replace("pub const CAP: usize = 4;", "pub const CAP: usize = 5;"),
        "a field of a public type": KEEP_TEXT.replace("pub struct Keep { solid: usize }", "pub struct Keep { solid: usize, more: u8 }"),
    }
    for what, text in face_edits.items():
        write(root, {KEEP: text})
        got, why = asked(root)
        assert HOST in got.files and OWN not in got.files and got.cargo == {"x::"}, (what, why)
    write(root, {KEEP: inside_edits["a body"]})
    got, why = asked(root, tmap={k: v for k, v in TMAP.items() if k != "component_areas"})
    assert HOST in got.files and got.cargo == {"x::"}, f"a component with no area of its own is asked as before: {why}"


def test_in_the_real_map_a_change_inside_the_chats_component_runs_the_chats_tests_and_few_others(monkeypatch):
    tmap, files = testmap.load_map(), testmap.tracked()
    tests = sorted(f for f in files if f.startswith("tests/test_") and f.count("/") == 1 and f.endswith(".py"))
    assert all(set(areas) <= {a for of in tmap["areas"].values() for a in of} for areas in tmap["component_areas"].values()), "an area no test carries"
    monkeypatch.setattr(testmap, "inside_change", lambda *a, **k: (True, ""))
    monkeypatch.setattr(testmap, "solid_change", lambda *a, **k: (False, None))
    got = testmap.select(["components/chats/src/chats/live.rs"], tmap=tmap, files=files)
    chosen = got.tests(tests)
    assert {"tests/test_running_elsewhere.py", "tests/test_running_elsewhere_window.py", "tests/test_chat_list_polish.py"} <= set(chosen)
    assert "lico-chats" in got.components and not got.cargo and not got.everything
    assert len(chosen) <= len(tests) // 4, f"{len(chosen)} of {len(tests)} test files"
    print(f"a change inside lico-chats: {len(chosen)} of {len(tests)} test files")
