//! The terminal's place in the host (M23-P02; the terminals themselves are the component `lico-terminal` since M28-P06d). The host plugs the component into the driver port with the one
//! thing the component does not know: the host's `Shared`, whose check of a folder (`folder_check::check_folder`, what `session.create` uses) a terminal opens in. The handle comes first, as it
//! always did: a handle of another type fails every operation with `spawn_failed`, not only an open.

use lico_driver::{Opaque, Ops};
use lico_terminal::{Host, Terminals, NAMES};
use serde_json::{Map, Value};
use std::sync::Arc;
use std::time::Instant;

pub(crate) struct Port(Arc<Terminals>);

impl Port {
    pub(crate) fn new() -> Port {
        Port(Terminals::new())
    }
}

impl Ops for Port {
    fn names(&self) -> &'static [&'static str] {
        &NAMES
    }
    fn valid(&self, op: &str, request: &Map<String, Value>) -> bool {
        lico_terminal::valid(op, request)
    }
    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        let shared = shared.clone().downcast::<crate::core::Shared>().map_err(|_| "spawn_failed")?;
        let ssh_open = |host: &str, remote_cwd: Option<&str>| {
            let cmd = crate::ssh::ssh_terminal_command(&shared, host, remote_cwd)?;
            let cwd_label = remote_cwd.filter(|d| !d.is_empty()).unwrap_or("~").to_string();
            let shell_label = shared.cfg.ssh_bin.to_string_lossy().into_owned();
            Ok((cmd, cwd_label, shell_label))
        };
        let check = |path: &str| crate::folder_check::check_folder(&shared, path);
        let mut host = Host::of_process(&check).with_ssh(&ssh_open);
        if let Some(dir) = crate::session_tmp::current_override() {
            let value = dir.to_string_lossy().into_owned();
            #[cfg(windows)]
            {
                host.vars.retain(|(k, _)| !k.eq_ignore_ascii_case("TMPDIR") && !k.eq_ignore_ascii_case("TEMP") && !k.eq_ignore_ascii_case("TMP"));
                host.vars.push(("TEMP".into(), value.clone()));
                host.vars.push(("TMP".into(), value.clone()));
            }
            #[cfg(not(windows))]
            host.vars.retain(|(k, _)| k != "TMPDIR");
            host.vars.push(("TMPDIR".into(), value));
        }
        self.0.run(op, request, &host)
    }
    fn stop(&self) {
        self.0.close_all()
    }
    fn hand_over(&self, until: Instant) -> Option<(Value, Vec<i32>)> {
        Some(self.0.hand_over(until))
    }
    fn take_over(&self, said: &Value) {
        self.0.take_over(said)
    }
}

/// Registers the terminal's operations with the host (called once, from the root).
pub fn register() {
    lico_driver::register_ops(crate::workspace::Tagged::around(Arc::new(Port::new()))); // each terminal with its workspace (M29-P19)
}
