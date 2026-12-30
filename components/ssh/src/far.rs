//! The program that works for Lico on another computer (`lico-far`, whose bytes are in this one): it is sent there once, over the connection every other question takes, and
//! run for one question at a time. It lies in `<state>/lico/far` under the home there, a folder of that user alone, and is the only thing that is put there; it is not
//! started by itself and holds no login.
//!
//! A question costs one connection when the program is there. When it is not, the shell there says so and names the kind of computer (`LICO_NEED Linux x86_64`); the program
//! is sent, tried and put in its place, and the question is asked again. Its name holds the hash of its bytes, so another version of Lico finds its own beside it; what was
//! put there more than `KEPT_DAYS` ago by another version is taken away when a program is sent.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use lico_core::core::Shared;
use lico_util::sha256::Sha256;

use crate::ssh::{base_command, valid_ssh_host};
use crate::ssh_remote::{piped, run_made, shell_quote, Feed};

/// The kinds of computer it runs on, as `uname -m` names them.
const PROGRAMS: [(&str, &[u8]); 2] = [("x86_64", include_bytes!(env!("LICO_FAR_X86_64"))), ("aarch64", include_bytes!(env!("LICO_FAR_AARCH64")))];
/// The time to send it: a slow line takes about a megabyte in it.
const SEND_SECS: u64 = 60;
const KEPT_DAYS: u32 = 30;
/// A computer that did not run it is not sent it again for this long.
const REFUSED_FOR: Duration = Duration::from_secs(60);
/// The word for a computer that cannot run it.
pub const UNSUPPORTED: &str = "remote_unsupported";
const NEED: &str = "LICO_NEED ";

/// The name of the program there, but for the kind of computer: the first half of the hash of its bytes for every kind.
fn name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        let mut sum = Sha256::new();
        PROGRAMS.iter().for_each(|(_, bytes)| sum.update(bytes));
        sum.finish_hex()[..32].to_string()
    })
}

/// The first words of every line for the shell there: `d` is the folder of the program, `p` its path.
fn place() -> String {
    format!("umask 077; m=$(uname -m); d=\"${{XDG_STATE_HOME:-$HOME/.local/state}}/lico/far\"; p=\"$d/{}-$m\"", name())
}

/// What is known of the program on a computer.
#[derive(Default)]
struct Known {
    /// How many times it was sent.
    sent: u32,
    /// It answered.
    there: bool,
    refused: Option<Instant>,
}

/// How a computer is reached: what is needed of the host, so that a question can also be asked where the host is not at hand.
#[derive(Clone)]
pub(crate) struct Way {
    ssh: PathBuf,
    config: Option<PathBuf>,
    host: String,
    known: Arc<Mutex<Known>>,
}

/// What another computer said it needs: the names of its system and of its processor, or `home` when it has no home folder to put anything in.
pub(crate) struct Need(String);

impl Need {
    pub(crate) fn in_line(line: &str) -> Option<Need> {
        line.strip_prefix(NEED).map(|rest| Need(rest.trim().to_string()))
    }
}

impl Way {
    pub(crate) fn to(shared: &Shared, host: &str) -> Result<Way, &'static str> {
        if !valid_ssh_host(host) {
            return Err("bad_request");
        }
        type All = HashMap<(PathBuf, Option<PathBuf>, String), Arc<Mutex<Known>>>;
        static ALL: OnceLock<Mutex<All>> = OnceLock::new();
        let (ssh, config) = (PathBuf::from(&shared.cfg.ssh_bin), shared.cfg.ssh_config.clone().map(PathBuf::from));
        let known = ALL.get_or_init(Mutex::default).lock().unwrap().entry((ssh.clone(), config.clone(), host.to_string())).or_default().clone();
        Ok(Way { ssh, config, host: host.to_string(), known })
    }

    /// The command that runs one line in the shell there.
    fn line(&self, inner: &str, fed: bool, secs: u64) -> Result<Command, &'static str> {
        Ok(piped(base_command(&self.ssh, self.config.as_deref(), &self.host, secs.clamp(1, 3))?, inner, fed))
    }

    /// The line that asks the program one question.
    pub(crate) fn question(args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| shell_quote(a)).collect();
        let run = args.join(" ");
        format!("{}; [ -x \"$p\" ] && exec \"$p\" {run}; [ -n \"$XDG_STATE_HOME\" ] || [ -d \"$HOME\" ] || {{ echo \"{NEED}home\"; exit 0; }}; echo \"{NEED}$(uname -s) $m\"", place())
    }

    /// The command of one question, for a caller that runs it by itself.
    pub(crate) fn asking(&self, args: &[&str], fed: bool, secs: u64) -> Result<Command, &'static str> {
        self.line(&Way::question(args), fed, secs)
    }

    /// Asks one question, with `fed` on its standard input, and gives what it said and whether it ended well; the program is sent first when it is not there. The time is for
    /// the question alone; one that was stopped at its end is `remote_timeout`.
    pub(crate) fn ask(&self, args: &[&str], fed: Option<Vec<u8>>, most: usize, secs: u64) -> Result<(bool, String), &'static str> {
        self.sending_it(|| {
            let feed = fed.clone().map(|bytes| -> Feed {
                Box::new(move |mut pipe| {
                    let _ = pipe.write_all(&bytes); // a shell that has no program ends without reading it
                })
            });
            let (ok, said) = run_made(self.asking(args, fed.is_some(), secs)?, feed, most, secs)?;
            Ok(match said.lines().last().and_then(Need::in_line) {
                Some(need) => Err(need),
                None => Ok((ok, said)),
            })
        })
    }

    /// Does `once`, and when that computer needs the program sends it and does it a second time.
    pub(crate) fn sending_it<T>(&self, mut once: impl FnMut() -> Result<Result<T, Need>, &'static str>) -> Result<T, &'static str> {
        let sent = self.known.lock().unwrap().sent; // waits for whoever sends it now
        let need = match once()? {
            Ok(done) => {
                self.known.lock().unwrap().there = true;
                return Ok(done);
            }
            Err(need) => need,
        };
        self.send(&need, sent)?;
        once()?.map_err(|_| UNSUPPORTED)
    }

    /// Sees to it that the program is there, for a question whose input can be read only once.
    pub(crate) fn ready(&self) -> Result<(), &'static str> {
        if self.known.lock().unwrap().there {
            return Ok(());
        }
        self.ask(&["hello"], None, 4096, crate::ssh_remote::REMOTE_OP_TIMEOUT_SECS).map(|_| ())
    }

    /// A question was asked in the belief that it is there, and it was not.
    pub(crate) fn forget(&self) {
        self.known.lock().unwrap().there = false;
    }

    fn send(&self, need: &Need, sent_before: u32) -> Result<(), &'static str> {
        let mut known = self.known.lock().unwrap();
        if known.sent != sent_before {
            return Ok(()); // another question sent it meanwhile
        }
        if need.0 == "home" {
            return Err("folder_missing"); // its disk is not mounted, or it is gone: a folder made in its place would look like a home without anything in it
        }
        let kind = need.0.strip_prefix("Linux ").unwrap_or("");
        let (_, bytes) = PROGRAMS.iter().find(|(name, _)| *name == kind).ok_or(UNSUPPORTED)?;
        if known.refused.is_some_and(|at| at.elapsed() < REFUSED_FOR) {
            return Err(UNSUPPORTED);
        }
        let feed: Feed = Box::new(|mut pipe| {
            let _ = pipe.write_all(bytes);
        });
        let (_, said) = run_made(self.line(&taking(bytes.len()), true, SEND_SECS)?, Some(feed), 4096, SEND_SECS).map_err(|code| if code == "remote_timeout" { "ssh_unreachable" } else { code })?;
        let answer = said.lines().find_map(|l| l.strip_prefix("LICO_SENT ")).map(str::trim);
        match answer {
            Some("ok") => {
                known.sent += 1;
                Ok(())
            }
            Some("refused") => {
                known.refused = Some(Instant::now());
                Err(UNSUPPORTED)
            }
            Some("full") => Err("remote_full"),
            _ => Err("remote_failed"),
        }
    }
}

/// The line that takes the program there from standard input: written under a name of its own, checked for its size, tried, and only then put in its place, so that nobody ever
/// runs half of it, also when the power went just after.
fn taking(bytes: usize) -> String {
    format!(
        "{}; t=\"$d/.new.$$\"; s=failed; \
         mkdir -p \"$d\" && chmod 700 \"$d\" && : > \"$t\" && s=full && cat > \"$t\" && s=failed && [ \"$(wc -c < \"$t\")\" -eq {bytes} ] && \
         s=refused && chmod 700 \"$t\" && \"$t\" hello > /dev/null 2>&1 && s=failed && {{ sync \"$t\" 2> /dev/null || :; }} && mv -f \"$t\" \"$p\" && s=ok; \
         rm -f \"$t\"; [ $s = ok ] && find \"$d\" -type f -mtime +{KEPT_DAYS} ! -name '{}-*' -exec rm -f {{}} +; echo \"LICO_SENT $s\"",
        place(),
        name()
    )
}

/// Asks the program on `host` one question (`Way::ask`), for the components that read its answer themselves.
pub fn ask(shared: &Shared, host: &str, args: &[&str], fed: Option<Vec<u8>>, most: usize, secs: u64) -> Result<(bool, String), &'static str> {
    Way::to(shared, host)?.ask(args, fed, most, secs).map_err(|code| if code == "remote_timeout" { "ssh_unreachable" } else { code })
}

#[cfg(test)]
#[path = "../../../tests/components/ssh/unit/far_tests.rs"]
mod tests;
