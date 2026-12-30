//! Files the person dropped onto a chat, where the program of that chat can open them (M29-P15, the socket-only operation `files.place`). A session that works here is
//! given the paths back as they are; for one that works over SSH the files are copied there first (`lico_ssh::ssh_put`), and the paths are those of the copies.
//!
//! Where a session works is one rule for this and for the panes of an agent (`works_on`). Only the person's own socket reaches this: it reads the files of the person.

use std::path::Path;

use lico_ssh::ssh_put::{put_files, Outgoing, PUT_MAX_FILES};
use serde_json::{json, Value};

use crate::core::{find, Reply, Shared};
use crate::folder_check::is_own_state;
use crate::safe_open::{open_chosen, Fault};
use crate::session::obj;

/// The SSH host the tools of a session work on, or nothing for this computer: a local model says so itself, for the others it is the host of their account.
pub(crate) fn works_on(shared: &Shared, session: &str) -> Option<String> {
    let found = find(shared, session)?;
    let (target, account) = {
        let s = found.lock().unwrap();
        (s.settings.target.as_ref().map(|t| (t.pane_host, t.ssh_host.clone())), s.account.clone())
    };
    match target {
        Some((lico_driver::PaneHost::Local, _)) => None,
        Some((_, Some(host))) => Some(host),
        _ => account.and_then(|id| crate::accounts::of(shared).lock().unwrap().ssh_host(&id)),
    }
}

/// `paths` of a request: 1 to 32 absolute paths.
pub(crate) fn valid_paths(value: &Value) -> bool {
    let absolute = |p: &Value| p.as_str().is_some_and(|s| lico_os::rooted(s) && lico_util::shape::valid_path_shape(s));
    value.as_array().is_some_and(|list| (1..=PUT_MAX_FILES).contains(&list.len()) && list.iter().all(absolute))
}

pub(crate) fn place(shared: &Shared, session: &str, paths: &Value) -> Reply {
    if find(shared, session).is_none() {
        return Err("unknown_session");
    }
    let Some(host) = works_on(shared, session) else { return Ok(obj(json!({"paths": paths}))) };
    let files = paths.as_array().into_iter().flatten().filter_map(Value::as_str).map(|p| outgoing(shared, Path::new(p))).collect::<Result<Vec<_>, _>>()?;
    let there = put_files(shared, &host, files)?;
    Ok(obj(json!({"paths": there, "ssh_host": host})))
}

fn outgoing(shared: &Shared, path: &Path) -> Result<Outgoing, &'static str> {
    let name = path.file_name().and_then(|n| n.to_str()).ok_or("file_not_regular")?.to_string();
    if !lico_reach::answers(path, lico_reach::PATIENCE) {
        return Err(lico_reach::SILENT);
    }
    let real = lico_os::real_path(path).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "file_missing" } else { "file_unreadable" })?;
    if is_own_state(shared, &real) {
        return Err("folder_protected");
    }
    let opened = open_chosen(&real).map_err(|fault| if fault == Fault::NotRegular { "file_not_regular" } else { "file_unreadable" })?;
    Ok(Outgoing { name, file: opened.file, size: opened.size })
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/file_place_tests.rs"]
mod tests;
