//! `cargo drift`: see `lico_stage::drift`.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (end, lines) = lico_stage::drift::Drift::here().run(&args.iter().map(String::as_str).collect::<Vec<_>>());
    lines.iter().for_each(|line| println!("{line}"));
    std::process::exit(end);
}
