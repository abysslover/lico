//! `lico-stand-in KIND ...`: the stand-ins of the programs Lico runs. Each speaks the lines the real program was measured to speak and writes what it was given into the file `--received` names.

mod agy;
mod claude;
mod codex;
mod parts;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (kind, rest) = args.split_first().map(|(kind, rest)| (kind.as_str(), rest.to_vec())).unwrap_or(("", Vec::new()));
    match kind {
        "agy" => agy::run(rest),
        "claude" => claude::run(rest),
        "codex" => codex::run(rest),
        "hold" => parts::hold(&rest),
        "linger" => parts::linger(&rest),
        _ => {
            eprintln!("lico-stand-in: no stand-in named {kind:?}");
            std::process::exit(2);
        }
    }
}
