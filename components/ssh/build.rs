//! Builds the program that Lico sends to another computer (`components/far`), once for each kind of computer, so that its bytes can be put into this one. It is a build of
//! its own in the folder of this build: static, small, and the same whatever the outer build is. Std only.

use std::path::{Path, PathBuf};
use std::process::Command;

const KINDS: [(&str, &str); 2] = [("LICO_FAR_X86_64", "x86_64-unknown-linux-musl"), ("LICO_FAR_AARCH64", "aarch64-unknown-linux-musl")];

fn var(name: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).unwrap_or_default()
}

fn said(program: &Path, args: &[&str]) -> String {
    Command::new(program).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn main() {
    let top = var("CARGO_MANIFEST_DIR").join("../..").canonicalize().expect("the workspace is two folders above");
    for path in ["Cargo.toml", "Cargo.lock", "components/far/Cargo.toml", "components/far/src", "components/os/Cargo.toml", "components/os/src", "components/util/Cargo.toml", "components/util/src", "components/ssh/build.rs"] {
        println!("cargo:rerun-if-changed={}", top.join(path).display());
    }
    let sysroot = PathBuf::from(said(&var("RUSTC"), &["--print", "sysroot"]));
    let missing: Vec<&str> = KINDS.iter().map(|k| k.1).filter(|t| !sysroot.join("lib/rustlib").join(t).join("lib").is_dir()).collect();
    if !missing.is_empty() {
        println!("cargo:warning=Lico carries a small program for other computers, and the Rust toolchain has no standard library for: {}", missing.join(", "));
        println!("cargo:warning=Run once: rustup target add {}", missing.join(" "));
        std::process::exit(1);
    }
    let cargo_home = std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| var("HOME").join(".cargo"));
    let mut flags: Vec<String> = ["-Clinker=rust-lld", "-Clinker-flavor=ld.lld", "-Clink-self-contained=yes"].map(String::from).into();
    // no path of this computer is in the program: the same sources give the same bytes wherever they are built
    flags.extend([(&top, "/lico"), (&cargo_home, "/cargo"), (&sysroot, "/rust")].map(|(from, to)| format!("--remap-path-prefix={}={to}", from.display())));
    let target = var("OUT_DIR").join("far");
    let mut cargo = Command::new(var("CARGO"));
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy();
        if name.starts_with("CARGO_PROFILE_") || name.starts_with("CARGO_BUILD_") || ["RUSTFLAGS", "CARGO_TARGET_DIR", "RUSTC_WORKSPACE_WRAPPER"].contains(&&*name) {
            cargo.env_remove(&*name);
        }
    }
    cargo.args(["build", "--package", "lico-far", "--bin", "lico-far", "--profile", "far", "--locked", "--offline"]);
    cargo.args(KINDS.iter().flat_map(|k| ["--target", k.1])).arg("--target-dir").arg(&target).current_dir(&top);
    cargo.env("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}")).env("CARGO_INCREMENTAL", "0");
    assert!(cargo.status().is_ok_and(|s| s.success()), "the program for other computers was not built");
    for (name, kind) in KINDS {
        println!("cargo:rustc-env={name}={}", target.join(kind).join("far/lico-far").display());
    }
}
