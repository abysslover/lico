# Lico version rules: one scheme for the program, the components and the documents

- Status: accepted (2026-12-10; the owner's chat words of the same day: a new component starts at `0.0.1`, and the version rules of the company docs are to be followed here, with a document of their own)
- Version: 1.0.0 (the first version of this note; it is a document, so its own version moves by the patch only)
- Source: the rule "Numbers and versions" (section 1.4) of the Diago documentation conventions, which this note applies to the Lico repository; where the two differ, this note says so

## 1. What is versioned

| Kind | Where the version stands | Example |
|---|---|---|
| The program | `src/host/hostd/Cargo.toml` (`lico`), the `Version:` line of `README.md`, the CHANGELOG head | `0.9.40` |
| A component (a crate of the workspace) | its `Cargo.toml` and its `SPEC.md` | `lico-fmindex 0.0.1` |
| A document (milestone, plan, report, specification, this note) | its `Version:` line | `1.0.0` |
| The wire format of the host (the `v` field of the socket protocol) | the protocol specification | `v: 1` |

The four are independent: a component is not bumped because the program is, and the other way round, except as rule 5 says.

## 2. The scheme: `major.minor.patch`

1. **A new component starts at `0.0.1`.** Never at `0.1.0` and never at `1.0.0`. A component that already stands at `0.x.y` or `1.x.y` is **not** lowered afterwards (`png` stays `1.0.0`, `proxy` stays `0.4.1`).
2. **`patch` is the only step an agent takes (`0..99`).** Every ordinary increase (a step, a feature, a fix, a phase) raises the `patch` by one and nothing else. When the `patch` has reached `99`, the next increase raises the `minor` by one and sets the `patch` to `0` (`0.0.99` to `0.1.0`, `X.Y.99` to `X.(Y+1).0`).
3. **`minor` (`0..999`) is never raised by an agent's own judgement.** A phase that ends, a feature that is added, a refactoring that is large: none of these is a reason. A `minor` rises only (a) at that carry from `99`, or (b) when the owner says in words that the change is significant or that the `minor` is to be raised.
4. **`major` rises only with the owner's explicit approval**, for a breaking change of the contract that is meant, or for the freeze of a first stable contract (`0.x.y` to `1.0.0`). It sets the `minor` and the `patch` to `0`. For the program `lico` the owner has said that `1.0.0` is not reached by the patch pace (2026-11-28).
5. **What counts as a change of a component's contract** decides the kind of bump when the owner calls for one: a break of the public API, of an error word or of a file format is a `major` change by meaning; a growth of the contract is a `minor` change by meaning; nothing in the contract changing is a `patch` change. **The meaning does not raise the number on its own:** the number rises by rule 2 and 3, and a change whose meaning is `major` or `minor` is brought to the owner as a decision before it is made.
6. **A user of a component pins the version it was built against** (a path dependency with a `version`); a new version is taken on purpose by changing that line, never by accident. A move of code into a component and a change of behaviour never share a commit.
7. **A version is never reused.** A withdrawn version leaves its number empty and the next one is used.
8. **A document's version** (the `Version:` line of a plan, a milestone, a note) moves by the patch only, and says in parentheses what the last step changed.
9. **A wire or file format carries its own version number** (the `v` of the socket protocol, the header of an index file) and moves only with a written reason in the specification; it is not the version of a crate.

## 3. Where the pace of the program stands

Every phase of the program raises the `patch` by one in its last step (the owner, 2026-11-28; `0.9.40` at the time of this note); the `minor` rises at `99` or on the owner's word; `1.0.0` is not reached by the pace. The phases not yet built take the next free patch when they are built, so a phase added in between shifts none.

## 4. The components of this repository today

All stand as they are (rule 1: no lowering): `png 1.0.0`, `browser-view 0.9.0`, `proxy 0.4.1`, `cdp 0.3.0`, `cdp-fake 0.3.0`, `ws 0.3.0`, `frame 0.2.0`, `llm-http 0.2.0`, `sandbox 0.2.0`, `convo 0.1.0`, `engine 0.1.0`, `llm-fake 0.1.0`, `llm-wire 0.1.0`, `memguard 0.1.0`, `toolloop 0.1.0`, `vt 0.1.0` (MEASURED by reading their manifests, 2026-12-10). The first component cut by the split of the crate (M26-P01, `lico-fmindex`) starts at `0.0.1` by rule 1.

## 5. How this is checked

- The commit that adds a component names its first version; a new `components/<name>/Cargo.toml` with any version other than `0.0.1` is refused by the manifest check of `cargo xtask check` once the check is taught this rule (a step of M26-P01, with a test that a manifest at `0.1.0` is refused and one at `0.0.1` is accepted).
- A bump by more than the patch (a `minor` or a `major` step) in a commit needs the owner's word, which the commit message cites (a card number or the date of the chat words).
