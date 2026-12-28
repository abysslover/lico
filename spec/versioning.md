# Versions: one scheme for the program, the components and the documents

Version: 1.0.0

Kind: a general specification of how Lico is versioned. It is not a dated artifact (it follows no `YYYYMM/YYYYMMDD/NNNNN_title` path) and it is changed in place; the `Version` line moves with every change, by the patch only (rule 7).

Authority: the rule "Numbers and versions" (section 1.4) of the company documentation conventions, applied to this repository by the owner's words of 2026-12-10. Enforcement: `tests/stage/tests/all/tree/versions.rs` runs for every change that is not inert and reads the step from the version of the parent commit; the steps that the rule does not allow by itself are recorded in `tests/version_steps_approved.toml`. Where this document and a habit disagree, this document is right; where this document and the test disagree, the test is a defect and is fixed.

Read by: every agent before a version is raised or a component is made (`AGENTS.md` points here), and `CONTRIBUTING.md`.

## What is versioned

| Kind | Where the version stands | Example |
|---|---|---|
| The program | `src/host/hostd/Cargo.toml` (`lico-host`, the library), `src/host/gui/Cargo.toml` (`lico-gui`, the window) and `src/host/lico/Cargo.toml` (`lico`, the executable): the three carry one version, which a test pins; the version line of `README.md`, the head of `CHANGELOG.md` | `0.9.50` |
| A component (a crate of the workspace) | its `Cargo.toml` and its `SPEC.md` | `lico-fmindex 0.0.1` |
| A document (milestone, plan, report, specification) | its `Version:` line | `1.0.0` |
| A wire or file format | the `v` of the socket protocol, the header of an index file | `v: 1` |

The four are independent: a component is not raised because the program is, nor the other way round.

## The rules


One scheme, `major.minor.patch`, for the program, for each component (a crate of
the workspace) and for each document. It follows the version rule of the
company documentation conventions. `tests/stage/tests/all/tree/versions.rs` enforces it on
every commit (the step from the version of the parent commit is read with git).

1. **A new component starts at `0.0.1`**, never at `0.1.0` or `1.0.0`. A
   component that already stands higher is not lowered afterwards.
2. **`patch` is the only step an agent takes** (`0..99`): every ordinary
   increase (a step, a feature, a fix, a phase) raises it by one. After `99`, the
   next increase raises the `minor` by one and sets the `patch` to `0`
   (`0.0.99` to `0.1.0`).
3. **`minor` (`0..999`) is never raised on an agent's own judgement.** A phase
   that ends or a large refactoring is not a reason. It rises only at that carry
   from `99`, or when the owner says in words that the change is significant.
4. **`major` rises only with the owner's explicit approval**: a breaking change of
   the contract that is meant, or the freeze of a first stable contract. It sets
   `minor` and `patch` to `0`. The program `lico` does not reach `1.0.0` by the
   patch pace (owner, 2026-11-28).
5. **A step that is not allowed by rule 2 is recorded** in
   `tests/version_steps_approved.toml` with the owner's words or the card
   number; the test accepts exactly that step and no other.
6. A user of a component pins the version it was built against; a new version
   is taken on purpose by changing that line. A move of code into a component and a
   change of behaviour never share a commit. A version is never reused.
7. A document's `Version:` line moves by the patch only. A wire or file format
   (the `v` of the socket protocol, the header of an index file) has its own number
   and moves only with a written reason in its specification.
8. The program's pace: each phase raises the `patch` by one in its last step;
   a phase not yet built takes the next free patch when it is built.


## The components today

No component is lowered by this document (rule 1): `png 1.0.0`, `browser-view 0.9.0`, `proxy 0.4.1`, `cdp 0.3.0`, `cdp-fake 0.3.0`, `ws 0.3.0`, `frame 0.2.0`, `llm-http 0.2.0`, `sandbox 0.2.0`, `convo 0.1.0`, `engine 0.1.0`, `llm-fake 0.1.0`, `llm-wire 0.1.0`, `memguard 0.1.0`, `toolloop 0.1.0`, `vt 0.1.0` (read from their manifests on 2026-12-10). The first component cut by the split of the `lico` crate (M26-P01, `lico-fmindex`) starts at `0.0.1`.
