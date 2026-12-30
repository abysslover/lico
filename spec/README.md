# Specifications

Public specifications for Lico (`0.11.0`). Each document is maintained in place and versioned under [versioning.md](versioning.md).

## Core specifications

| Specification | Scope |
|---|---|
| [product.md](product.md) | Product requirements, design scope, and resource budgets |
| [host-gui.md](host-gui.md) | Split between `lico-host`, `lico-gui`, and the `lico` executable |
| [component-rules.md](component-rules.md) | Component boundaries, specs, receipts, and per-component budgets |
| [versioning.md](versioning.md) | Versioning scheme for the program, components, documents, and wire formats |
| [security-agy.md](security-agy.md) | Security boundary, environment, permissions, and known gaps of an `agy` session |
| [components.md](components.md) | Index of all 59 workspace components and links to each `components/<name>/SPEC.md` |

## Protocol

| File | Description |
|---|---|
| [protocol/protocol_v1.md](protocol/protocol_v1.md) | Host/client IPC protocol v1 specification |
| [protocol/protocol.json](protocol/protocol.json) | Machine-readable protocol metadata |
| [protocol/requests.json](protocol/requests.json) | Request operation schemas |
| [protocol/replies.json](protocol/replies.json) | Reply payload schemas |

## Proposals (draft)

| Proposal | Status |
|---|---|
| [proposals/remote_pqc_relay_and_voice.md](proposals/remote_pqc_relay_and_voice.md) | Draft: remote PQC access boundary and on-device voice architecture |

## Related documentation

- [Documentation index](../doc/README.md)
- [About Lico](../doc/about.md)
- [End-to-end guide](../doc/manual_end_to_end.md)
- [Current status and roadmap](../PLAN.md)
- [Contributing](../CONTRIBUTING.md)
