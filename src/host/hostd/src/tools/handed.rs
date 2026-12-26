//! The tool connection when the host becomes another build of itself (M31-P12): its listener, its port and the keys of the programs that go on. A program has read its config once and keeps the
//! address and the key, so both must stay what they are.

use std::net::TcpListener;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{listen, state, Key, CONFIG_SUFFIX};
use crate::core::Shared;

/// The connection in words, and the listener that is to stay open; nothing when no program ever asked for it.
pub fn hand_over() -> (Value, Option<RawFd>) {
    let state = state();
    let Some((port, listener)) = state.port.zip(state.listener.as_ref()) else { return (Value::Null, None) };
    let keys: Vec<Value> = state.table.keys.iter().map(|(id, k)| json!([id, k.session, k.generation, k.secret, k.begun, k.limited])).collect();
    (json!({"port": port, "fd": listener.as_raw_fd(), "keys": keys}), Some(listener.as_raw_fd()))
}

/// The other side of it. A key of a session that is not in `goes_on` has no program any more: it is not taken, and its config file goes with it.
pub fn take_over(shared: &Arc<Shared>, dir: PathBuf, said: &Value, goes_on: &[String]) -> std::io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.strip_suffix(CONFIG_SUFFIX).is_some_and(|session| !goes_on.iter().any(|id| id == session)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let mut state = state();
    state.dir = Some(dir);
    let Some(listener) = said["fd"].as_i64().and_then(|fd| lico_procs::adopt(i32::try_from(fd).ok()?)).map(TcpListener::from) else { return Ok(()) };
    let keys: Vec<(String, String, u64, String, bool, bool)> = serde_json::from_value(said["keys"].clone())?;
    for (id, session, generation, secret, begun, limited) in keys {
        if goes_on.contains(&session) {
            state.table.keys.insert(id, Key { session, generation, secret, begun, limited });
        }
    }
    listen(&mut state, shared, listener).map(|_| ()).map_err(std::io::Error::other)
}
