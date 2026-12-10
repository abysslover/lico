# M26 - Split The `lico` Crate Into Components (Pilot `fmindex`, Then `gui`)

- Status: in_progress (2026-12-10; Approved: the owner's answer A of the card OD-220 and the chat word "진행" of the same day)
- Version: 1.0.0
- Project: Lico
- Updated: 2026-12-10
- Implementation: `phase/M26-P01-fmindex-crate` (P01 built locally, not pushed); P02 and P03 are named, not planned
- Next gate: G3/G4 of P01 are the owner's (reading of the report, push, merge); P02/P03 need their own plans

## Goal

The gate of a commit is heavy because the whole `lico` crate is rebuilt and retested for any change (the largest build process of the test profile is about 1,610 MiB against a bound of 1,536 MiB that stays). The way out is structure, by the component rules of M15 and the skill `refactor`: a module becomes a versioned component with its own specification, its own tests and its own receipt, and the host keeps only the tests of its own logic.

## Done when

1. P01: `fmindex` is the component `lico-fmindex 0.0.1`, its contract and tests travel with it, the host keeps a `Uses` list and only the tests of its own logic, the identity of the program sees the components, the commit hook and the test map know a component that is not `png`, and the measure before and after is written down.
2. P02: the 800-line check sees `components/` and the two files that stand over it (the proxy `tests/contract.rs`, 911 lines; the browser-view `lib.rs`, 854 lines) are split. No exception is made.
3. P03: the `gui` crate is cut out, so that a change of the host no longer rebuilds the window, and the largest build process of the test profile falls under 1,536 MiB measured, or the report says by how much it did not.

## Out of scope

- Any change of behaviour. A move and a behaviour change never share a commit.
- Raising the limits (180 s, 1,536 MiB, hook 300 s). They are never raised or bypassed.
- Push, pull request, merge or publication: the owner's word.

## Phases

| Phase | What | Status |
|---|---|---|
| P01 | the pilot: `fmindex` as `lico-fmindex` (plan 1.0.3, report 1.0.0, program 0.9.41) | built locally; the owner's reading is open |
| P02 | the 800-line check over `components/` and two splits | built locally (0.9.42), report 1.0.0; not pushed |
| P03 | the `gui` crate (plan 1.0.2, report 1.0.0, program 0.9.43) | built locally; the owner's reading is open; not pushed |

## Gate record

- 2026-12-10: card OD-220 answered A (`fmindex` first as a pilot, then `gui`); the prefix `phase/M26-P01-` granted the same day.
