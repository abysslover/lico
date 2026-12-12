//! The terminal's place in the host (M23-P02; the terminals themselves are the component `lico-terminal` since M28-P06d). The host plugs the component into the driver port with the one
//! thing the component does not know: the host's `Shared`, whose check of a folder (`folder_check::check_folder`, what `session.create` uses) a terminal opens in. The handle comes first, as it
//! always did: a handle of another type fails every operation with `spawn_failed`, not only an open.

use lico_driver::{Opaque, Ops};
use lico_terminal::{Host, Terminals, NAMES};
use serde_json::{Map, Value};
use std::sync::Arc;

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
        self.0.run(op, request, &Host::of_process(&|path| crate::folder_check::check_folder(&shared, path)))
    }
    fn stop(&self) {
        self.0.close_all()
    }
}

/// Registers the terminal's operations with the host (called once, from the root).
pub fn register() {
    lico_driver::register_ops(Arc::new(Port::new()));
}
