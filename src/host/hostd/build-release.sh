#!/bin/sh
# Reproducible build of the single executable: `build-release.sh OUTPUT_DIR` leaves `lico` and `lico.sha256` there.
# The toolchain needs the targets of the helper program for other computers once: rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl
# Run from a checkout; the crates come from the lock file (set CARGO_NET_OFFLINE=true when they are already cached).
# Source and cache paths are rewritten, so the file does not depend on, or contain, where it was built.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)        # src/host: the three crates of the program (lico-host, lico-gui and the executable lico) stand under it
out=${1:?usage: build-release.sh OUTPUT_DIR}
mkdir -p "$out"
out=$(cd "$out" && pwd)
cargo_home=${CARGO_HOME:-$HOME/.cargo}
sysroot=$(rustc --print sysroot)
host=$(rustc -vV | awk '/^host: / { print $2 }')
export CARGO_INCREMENTAL=0
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$out/target}
RUSTFLAGS="--remap-path-prefix=$here=/lico --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$sysroot=/rust -C link-arg=-Wl,--build-id=none"
gcc_ld="$sysroot/lib/rustlib/$host/bin/gcc-ld"
if [ -n "$host" ] && [ -x "$gcc_ld/ld.lld" ]; then
    RUSTFLAGS="$RUSTFLAGS -C link-arg=-B$gcc_ld -C link-arg=-fuse-ld=lld"
fi
export RUSTFLAGS
cargo build --release --locked --manifest-path "$here/lico/Cargo.toml" --bin lico
cp "$CARGO_TARGET_DIR/release/lico" "$out/lico"
(cd "$out" && sha256sum lico > lico.sha256)
cat "$out/lico.sha256"
