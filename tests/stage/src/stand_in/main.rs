//! `lico-stand-in KIND ...`: the stand-ins of the programs Lico runs. Each speaks the lines the real program was measured to speak and writes what it was given into the file `--received` names.

mod agy;
mod claude;
mod codex;
mod login;
mod old_host;
mod parts;
mod ssh;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (kind, rest) = args.split_first().map(|(kind, rest)| (kind.as_str(), rest.to_vec())).unwrap_or(("", Vec::new()));
    match kind {
        "agy" => agy::run(rest),
        "claude" => claude::run(rest),
        "codex" => codex::run(rest),
        "hold" => parts::hold(&rest),
        "linger" => parts::linger(&rest),
        "login" => login::provider(&rest),
        "login-agy" => login::agy(&rest),
        "login-claude" => login::claude(&rest),
        "old-host" => old_host::run(&rest),
        "old-provider" => old_host::provider(&rest),
        "remote-program" => ssh::program(&rest),
        "ssh" => ssh::run(&rest),
        _ => {
            eprintln!("lico-stand-in: no stand-in named {kind:?}");
            std::process::exit(2);
        }
    }
}
