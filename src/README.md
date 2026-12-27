# Source

The product is one executable, `lico`, written in Rust: the session host, the command line, the credential command and the window are
subcommands of it. Its crate is `host/hostd` (build and command line: [host/README.md](host/README.md)); the provider adapters
(`claude`, `codex`, `agy`) are in `host/adapters`. What is left in Python here is for the tests and is on its way to Rust (M33-P26 took out the
first part): `lico_measure`, the test runner and the rigs the tests share (see [../tests/README.md](../tests/README.md)), and `lico_protocol`, the
schema of the socket protocol. The alternatives that M01-P01 and M01-P02 measured, the reference host in Python and the scripts of those
measurements are in the history only. No private repository is a build or runtime dependency.
