//! The contract tests of `lico-proxy` (SPEC.md), one test program in three files: the fakes and builders in `common.rs`, the constants, the address table, the host rules, the listener, CONNECT
//! and the policy in `table.rs`, plain http through the proxy, the token, the limits, the events and stop in `traffic.rs`. No real name lookup and no real network: the resolver and the connector are
//! fakes, and every origin is a socket of the test's own on loopback (the "public" addresses of the tests are never connected to: the fake connector sends them to the origin).

mod common;
mod table;
mod traffic;
