"""Does a change of a source of a component stay inside the component? (M31-P02b)

A module of the host can use of a component only what the component shows to other crates: its plain `pub` items, the fields and variants of its public
types, the items of its public traits, its `impl` blocks. A change that leaves all of that as it was (a new private function, a `pub(super)` helper, the
body of a function, a private constant, a private type) cannot change what a user of the component can name, and the build that every gate makes fails
when a user no longer fits. A change that only adds to it (a new public function, M31-P03) is the same to every module that was a user before: none of
them names what was not there, and the module that begins to use the addition is a change of its own, selected by its own rule. Whether the change alters what the component DOES is asked of the component's own tests and of the tests of the component's
own area (`[component_areas]` of tests/testmap.toml), not of the tests of every module that names the component: that is what `lico_measure.testmap`
selects for such a change.

This is weaker than a solid file (`lico_measure.solid`): no measure says that the component's tests notice every small change. It says only that the
change is not one of the component's face. A component with no entry in `[component_areas]` is selected as before.

`public_lines` reads a source by its lines, not by the compiler. Where it cannot tell, a line counts as public, so that a doubt selects more and never
less: a line it does not know, every line of a public type or trait and of the `impl` of a trait, the head of every `impl`, a `pub` item of a private
module.
"""
import re
from pathlib import Path

from .manifests import git_show
from .solid import REPO, blanked, component_of, kinds

MODIFIERS = r'(?:(?:unsafe|async|default)\s+|const\s+(?=(?:unsafe\s+|async\s+|extern\s+"[^"]*"\s+)*fn\b)|extern\s+"[^"]*"\s+)*'
KINDS = r"(fn|struct|enum|union|trait|type|const|static|use|mod|macro_rules\s*!)(?![A-Za-z0-9_])"
IMPL = re.compile(r"(?:unsafe\s+)?impl\b")
PRIVATE = re.compile(r"(?:pub\s*\([^)]*\)\s*)?" + MODIFIERS + KINDS)       # an item that only its own crate, or less, can name
PUBLIC = re.compile(r"pub\s+" + MODIFIERS + KINDS)
BLOCKS = ("struct", "enum", "union", "trait", "macro_rules")                # what stands between their braces is of the item, shown or not as it is
TO_SEMICOLON = ("type", "const", "static", "use")                           # their value may open braces of its own
CLOSING = re.compile(r"[\])};,]+")


def _advance(item, code):
    """Reads one more line of the head of an item; `item["end"]` is `{` or `;` once the head ended on it."""
    item["text"] += " " + code
    for ch in code:
        if ch in "([" or ch == "{" and item["kind"] in TO_SEMICOLON:
            item["open"] += 1
        elif ch in ")]" or ch == "}" and item["kind"] in TO_SEMICOLON:
            item["open"] -= 1
        elif ch in "{;" and item["open"] <= 0:
            item["end"] = ch
            return


def _item(s, attrs):
    if IMPL.match(s):
        public, kind = True, "impl"
    elif (m := PUBLIC.match(s)):
        public, kind = True, m.group(1)
    elif (m := PRIVATE.match(s)):
        kind = "macro_rules" if m.group(1).startswith("macro_rules") else m.group(1)
        public = kind == "macro_rules" and any("macro_export" in a for a in attrs)
    else:
        public, kind = True, None                                           # not known: counted, so that a doubt selects more
    return {"public": public, "kind": kind, "open": 0, "end": None, "text": ""}


def public_lines(text):
    """The lines of a Rust source that another crate can see a change of: outside the bodies of functions and outside test code, and not of an item
    that only its own crate can name. Comments are left out, the spaces are evened."""
    if not text:
        return []
    bare, full = blanked(text, both=True)
    out, depth, hidden, shown, item, attrs = [], 0, None, None, None, []
    for kind, code, line in zip(kinds(text, code=bare), bare.split("\n"), full.split("\n")):
        s, was = code.strip(), depth
        depth += code.count("{") - code.count("}")
        if kind == "promise" and s:
            said, public = " ".join(line.split()), False
            if hidden is not None or shown is not None:
                public = shown is not None
            elif item is None and s.startswith("#!"):
                public = True                                               # an attribute of the whole file
            elif item is None and s.startswith("#"):
                attrs.append(said)                                          # an attribute is of the item that follows
            elif item is None and CLOSING.fullmatch(s):
                attrs = []
            else:
                if item is None:
                    item = _item(s, attrs)
                    out += attrs if item["public"] else []
                    attrs = []
                public = item["public"]
                _advance(item, code)
                if item["end"]:
                    if item["end"] == "{" and (item["kind"] in BLOCKS or item["kind"] == "impl" and re.search(r"\bfor\b", item["text"])):
                        hidden, shown = (None, was) if public else (was, None)
                    item = None
            if public:
                out.append(said)
        if hidden is not None and depth <= hidden:
            hidden = None
        if shown is not None and depth <= shown:
            shown = None
    return out


def inside_change(path, base, root=REPO):
    """(True, "") when a change of this source of a component leaves what other crates can name of it as it was in `base`; (False, why) when it does not."""
    if component_of(path) is None:
        return False, None
    try:
        now = (Path(root) / path).read_text(errors="replace")
    except OSError:
        return False, "the file is gone"
    before = git_show(root, base or "HEAD", path) or ""                     # a new file: nothing of it was shown before
    try:
        rest = iter(public_lines(now))
        if not all(line in rest for line in public_lines(before)):          # every line that was shown still is, in its order: nothing but additions
            return False, "what other crates could name of it changed (a line that was shown is gone or is another)"
    except ValueError as e:
        return False, str(e)
    return True, ""
