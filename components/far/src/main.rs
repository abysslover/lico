//! The program that Lico sends to another computer; see the library.

#[cfg(target_os = "linux")]
fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    std::process::exit(lico_far::run(&args));
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("lico-far runs on Linux only");
    std::process::exit(2);
}
