//! The door of an account to the entries of the keyring it is allowed (`M33-P28`): the socket a session of the account is given as the address of its bus. Behind each connection stands a
//! process of the credential command (`lico-cred ... gate`), which has the bus of the person and passes on what the allowed names cover; the host itself reads no entry.
//!
//! - The socket is a file in the private folder of the account, so its address stays the same as long as the account does.
//! - Which names are allowed is asked for each connection. After a change `cut` ends the connections that began with the old ones; a library then connects again by itself.
//! - Nothing runs while no client is connected: the one thread waits in `accept`.

use lico_os::unix::fs::{FileTypeExt, PermissionsExt};
use lico_os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// How many clients one account may have at a time: one more is let go at once.
const MOST: usize = 24;

/// The credential command: the program, its first words, and the folder of its records.
#[derive(Clone)]
pub struct Credential {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub dir: PathBuf,
}

const GATE_ENV: &[&str] = &[
    "HOME",
    "GH_CONFIG_DIR",
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "all_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
];

impl Credential {
    /// The command with the words `words`: it has the bus of the person and nothing else of the host's surroundings.
    pub fn command(&self, words: &[&str]) -> Command {
        use lico_os::Bare;
        let mut command = Command::new(&self.program);
        command.args(&self.args).arg("--data-dir").arg(&self.dir).args(words).env_bare().stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        for key in ["PATH", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        command
    }

    /// The `gate` command: like `command`, plus owner config/profile and proxy/TLS vars used for host-side `gh` token refresh.
    pub fn gate_command(&self, words: &[&str]) -> Command {
        let mut command = self.command(words);
        for key in GATE_ENV {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        command
    }
}

type Clients = Arc<Mutex<Vec<(u64, UnixStream)>>>;

/// An open door. It closes, with the connections through it, when it is dropped.
pub struct Door {
    path: PathBuf,
    clients: Clients,
    closed: Arc<AtomicBool>,
}

fn end(clients: &Clients) {
    for (_, client) in clients.lock().unwrap_or_else(|p| p.into_inner()).drain(..) {
        let _ = client.shutdown(std::net::Shutdown::Both); // its gate reads the end of the stream and goes
    }
}

impl Door {
    /// Opens the door at `path`; `names` says which services are allowed at the time of a connection.
    pub fn open(path: &Path, credential: Credential, names: impl Fn() -> Vec<String> + Send + Sync + 'static) -> std::io::Result<Door> {
        if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket()) {
            std::fs::remove_file(path)?; // of a host that is gone: one host at a time has this folder
        }
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        let (clients, closed): (Clients, _) = (Arc::default(), Arc::new(AtomicBool::new(false)));
        let (held, over, names, count) = (clients.clone(), closed.clone(), Arc::new(names), AtomicU64::new(0));
        std::thread::spawn(move || {
            for client in listener.incoming() {
                if over.load(Ordering::Acquire) {
                    return;
                }
                let Ok(client) = client else {
                    std::thread::sleep(std::time::Duration::from_millis(200)); // no descriptor is left for one: not asked again in a circle
                    continue;
                };
                let (number, Ok(kept)) = (count.fetch_add(1, Ordering::Relaxed), client.try_clone()) else { continue };
                {
                    let mut held = held.lock().unwrap_or_else(|p| p.into_inner());
                    if held.len() >= MOST || !lico_core::wire::peer_is_owner(&client) {
                        continue;
                    }
                    held.push((number, kept)); // before the names are asked: a change after that ends it
                }
                let (held, names, credential) = (held.clone(), names.clone(), credential.clone());
                std::thread::spawn(move || {
                    let mut command = credential.gate_command(&["gate"]);
                    for name in names() {
                        command.arg("--service").arg(name);
                    }
                    let _ = command.stdin(Stdio::from(lico_os::fd::OwnedFd::from(client))).status();
                    drop(command); // it holds the socket too
                    held.lock().unwrap_or_else(|p| p.into_inner()).retain(|(n, _)| *n != number);
                });
            }
        });
        Ok(Door { path: path.to_path_buf(), clients, closed })
    }

    /// Ends the connections there are: the next ones begin with the names of now.
    pub fn cut(&self) {
        end(&self.clients);
    }

    /// The address of the door, as a program is given the one of its bus.
    pub fn address(&self) -> String {
        use lico_os::unix::ffi::OsStrExt;
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_/.\\*".contains(&b);
        let path: String = self.path.as_os_str().as_bytes().iter().map(|&b| if plain(b) { (b as char).to_string() } else { format!("%{b:02x}") }).collect();
        format!("unix:path={path}")
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        let _ = UnixStream::connect(&self.path); // the thread wakes and sees it
        let _ = std::fs::remove_file(&self.path);
        end(&self.clients);
    }
}

#[cfg(test)]
#[path = "../../../tests/components/host-guard/unit/key_door__tests.rs"]
mod tests;
