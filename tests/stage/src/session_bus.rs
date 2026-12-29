//! A session bus of a test's own, and the two services tests need on one: the Hangul input method and a Secret Service. Nothing here touches the desktop of the person: the bus has no service
//! folders and an address of its own, and each daemon runs with homes of its own.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use crate::{proc, short_base, Display, Proc};

type Env = Vec<(String, OsString)>;

/// Names the bus to all that this file starts, and to no client of it: a host under test must not end with the bus.
const MARK: &str = "LICO_STAGE_BUS";

struct Bus {
    /// Its folder is short: the sockets of the daemons lie under it.
    root: PathBuf,
    /// No other bus has it, so whoever is told it belongs to this one.
    address: String,
    env: Env,
    procs: Vec<Proc>,
}

impl Bus {
    #[track_caller]
    fn new(base: &str, more: &[(&str, OsString)]) -> Bus {
        let base = short_base(base);
        let root = loop {
            let root = base.join(lico_util::random::random_hex(2));
            match std::fs::create_dir(&root) {
                Ok(()) => break root,
                Err(cause) => assert_eq!(cause.kind(), std::io::ErrorKind::AlreadyExists, "{}: {cause}", root.display()),
            }
        };
        let folder = |name: &str| {
            let made = root.join(name);
            std::fs::create_dir(&made).unwrap();
            std::fs::set_permissions(&made, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
            made.into_os_string()
        };
        let address = format!("unix:abstract=lico-stage-{}-{}", std::process::id(), lico_util::random::random_hex(4));
        let mut env: Env = vec![
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("LANG".into(), "C.UTF-8".into()),
            ("HOME".into(), folder("home")),
            ("XDG_CONFIG_HOME".into(), folder("conf")),
            ("XDG_CACHE_HOME".into(), folder("c")),
            ("XDG_DATA_HOME".into(), folder("data")),
            ("XDG_RUNTIME_DIR".into(), folder("run")),
            ("DBUS_SESSION_BUS_ADDRESS".into(), address.clone().into()),
        ];
        env.extend(more.iter().map(|(name, value)| (name.to_string(), value.clone())));
        // no service folder: nothing is started on it but what we start
        let config = root.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth><policy context='default'><allow send_destination='*' eavesdrop='true'/>\
                 <allow eavesdrop='true'/><allow own='*'/></policy></busconfig>"
            ),
        )
        .unwrap();
        let mut bus = Bus { root, address, env, procs: Vec::new() };
        let mut daemon = bus.command("dbus-daemon");
        daemon.arg(format!("--config-file={}", config.display())).args(["--nofork", "--print-address"]).stdout(Stdio::piped());
        let mut daemon = Proc::start(daemon);
        BufReader::new(daemon.0.stdout.take().unwrap()).read_line(&mut String::new()).unwrap();
        bus.procs.push(daemon);
        bus
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command.env_clear().envs(self.env.clone()).env(MARK, &self.address).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    }

    fn said(&self, program: &str, args: &[&str]) -> Output {
        self.command(program).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap_or_else(|cause| panic!("{program}: {cause}"))
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        // a daemon that still starts can start one more while it is ended, and one that is ended is there for a moment yet: all that were started for this bus are ended until there is none
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let left = proc::with_env(MARK, &self.address);
            if left.is_empty() || Instant::now() > end {
                break;
            }
            left.into_iter().for_each(|pid| proc::signal(pid, libc::SIGKILL));
            std::thread::sleep(Duration::from_millis(5));
        }
        self.procs.clear();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The input method `ibus` with its Hangul engine for one display. It begins in Latin; `shift+space` changes it.
pub struct InputMethod(Bus);

impl InputMethod {
    #[track_caller]
    pub fn on(display: &Display) -> InputMethod {
        let mut bus = Bus::new("k", &[("DISPLAY", display.name.clone().into())]);
        let mut daemon = bus.command("ibus-daemon");
        daemon.args(["--xim", "--panel", "disable"]);
        bus.procs.push(Proc::start(daemon));
        let end = Instant::now() + Duration::from_secs(20);
        let served = |display: &Display| {
            let atom = display.atom("XIM_SERVERS");
            use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
            let list = display.conn.get_property(false, display.root, atom, AtomEnum::ATOM, 0, 64).unwrap().reply().unwrap();
            let names: Vec<u32> = list.value32().into_iter().flatten().collect();
            names.into_iter().any(|name| display.conn.get_atom_name(name).unwrap().reply().is_ok_and(|n| String::from_utf8_lossy(&n.name).contains("ibus")))
        };
        while !(served(display) && bus.said("ibus", &["engine", "hangul"]).status.success()) {
            assert!(Instant::now() < end, "the Hangul engine or its XIM server did not start");
            std::thread::sleep(Duration::from_millis(100));
        }
        InputMethod(bus)
    }

    /// What a window needs to be told to use it.
    pub fn client_env(&self) -> Env {
        let address = self.0.env.iter().find(|(name, _)| name == "DBUS_SESSION_BUS_ADDRESS").unwrap().clone();
        vec![address, ("GTK_IM_MODULE".into(), "ibus".into()), ("QT_IM_MODULE".into(), "ibus".into()), ("XMODIFIERS".into(), "@im=ibus".into())]
    }

    /// The engine keeps its mode for all windows: away and back, and it begins in Latin again.
    #[track_caller]
    pub fn again(&self) {
        for name in ["xkb:us::eng", "hangul"] {
            assert!(self.0.said("ibus", &["engine", name]).status.success(), "ibus engine {name}");
        }
    }
}

/// How a Secret Service is found.
#[derive(Clone, Copy, PartialEq)]
pub enum Keys {
    /// A bus without one.
    None,
    /// One that has no keyring yet.
    Empty,
    /// One with an open login keyring.
    Open,
}

/// A Secret Service (`gnome-keyring-daemon`) on a bus of its own. The environment for its clients names this bus only, so no client reaches the keyring of the person.
pub struct Keyring(Bus);

impl Keyring {
    #[track_caller]
    pub fn new(keys: Keys) -> Keyring {
        let mut bus = Bus::new("kr", &[]);
        if keys != Keys::None {
            let mut daemon = bus.command("gnome-keyring-daemon");
            daemon.args(["--foreground", "--components=secrets"]);
            if keys == Keys::Open {
                daemon.arg("--unlock").stdin(Stdio::piped());
            }
            let mut daemon = Proc::start(daemon);
            if let Some(mut stdin) = daemon.0.stdin.take() {
                stdin.write_all(b"canary-login-password-6d41\n").unwrap();
            }
            bus.procs.push(daemon);
            let end = Instant::now() + Duration::from_secs(15);
            loop {
                let said = bus.said("busctl", &["--user", "call", "org.freedesktop.secrets", "/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "ReadAlias", "s", "default"]);
                if said.status.success() && (keys == Keys::Empty || !String::from_utf8_lossy(&said.stdout).contains("\"/\"")) {
                    break;
                }
                assert!(Instant::now() < end, "the Secret Service did not start");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        Keyring(bus)
    }

    /// Locks it, as a locked screen or a timeout does.
    #[track_caller]
    pub fn lock(&self) {
        let path = "/org/freedesktop/secrets/collection/login";
        let said = self.0.said("busctl", &["--user", "call", "org.freedesktop.secrets", "/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "Lock", "ao", "1", path]);
        assert!(said.status.success(), "{}", String::from_utf8_lossy(&said.stderr));
    }

    /// How many secrets its open keyring has.
    #[track_caller]
    pub fn items(&self) -> usize {
        let args = ["--user", "get-property", "org.freedesktop.secrets", "/org/freedesktop/secrets/collection/login", "org.freedesktop.Secret.Collection", "Items"];
        let said = self.0.said("busctl", &args); // `ao 2 "/org/..." "/org/..."`
        let text = String::from_utf8_lossy(&said.stdout).into_owned();
        text.split_whitespace().nth(1).and_then(|count| count.parse().ok()).unwrap_or_else(|| panic!("{text} {}", String::from_utf8_lossy(&said.stderr)))
    }

    /// Keeps a secret as any program of the desktop does.
    #[track_caller]
    pub fn keep(&self, service: &str, user: &str, secret: &str) {
        let mut command = self.0.command("secret-tool");
        command.args(["store", &format!("--label={service}"), "service", service, "username", user]).stdin(Stdio::piped());
        let mut child = command.spawn().unwrap();
        child.stdin.take().unwrap().write_all(secret.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success(), "{service} was not kept");
    }

    /// The secret that is kept there now.
    pub fn kept(&self, service: &str, user: &str) -> Option<String> {
        let said = self.0.said("secret-tool", &["lookup", "service", service, "username", user]);
        said.status.success().then(|| String::from_utf8_lossy(&said.stdout).into_owned())
    }

    /// The environment of its clients.
    pub fn env(&self) -> Env {
        self.0.env.clone()
    }

    /// The folder with everything it keeps.
    pub fn root(&self) -> &Path {
        &self.0.root
    }

    pub fn pids(&self) -> Vec<i32> {
        self.0.procs.iter().map(Proc::pid).collect()
    }
}
