//! The terminal through the hubs (M23-P02; M28-P06d, when the terminals became the component `lico-terminal`): the two things of the terminal that only the host can show, that its
//! operations are in the host's list and socket-only, and that the socket opens a terminal with the host's own check of a folder where the HTTP door never does. The rest of the terminal's
//! tests are the component's.

use lico_driver::Ops;
use serde_json::{json, Map, Value};
use std::os::unix::fs::PermissionsExt;

fn req(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

#[test]
fn the_operations_are_listed_and_all_of_them_are_socket_only() {
    for op in lico_terminal::NAMES {
        assert!(crate::core::OPS.contains(&op), "{op} is in the host's list of operations");
        assert!(crate::admin::SOCKET_ONLY_OPS.contains(&op), "{op} is refused over POST /v1");
    }
    assert_eq!(lico_terminal::NAMES.len(), 7);
}

#[test]
fn the_socket_opens_a_terminal_and_the_http_door_never_does() {
    lico_procs::init_spawner();
    crate::terminal::register();
    let tag = lico_util::random::random_hex(6);
    let dir = std::env::temp_dir().join(format!("lico_term_hubs_{tag}"));
    let shared = crate::driver_hubs_tests::shared(&dir);
    let work = std::fs::canonicalize({
        let work = std::env::temp_dir().join(format!("lico_term_hubs_work_{tag}"));
        std::fs::create_dir_all(&work).unwrap();
        work
    })
    .unwrap();
    let shell = work.join("s1.sh");
    std::fs::write(&shell, "#!/bin/sh\necho from-the-host; exec sleep 30\n").unwrap();
    std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
    let shell = shell.to_string_lossy().into_owned();
    let open = json!({"op": "terminal.open", "cwd": work.to_string_lossy(), "shell": shell});
    assert!(crate::ipc::valid_request("terminal.open", &req(open.clone())));
    // POST /v1: refused as a bad request, before anything starts
    for op in lico_terminal::NAMES {
        assert_eq!(crate::ipc::dispatch_request(&shared, op, &req(json!({"op": op})), true), Some(Err("bad_request")), "{op}");
    }
    assert_eq!(crate::ipc::dispatch_request(&shared, "terminal.list", &req(json!({"op": "terminal.list"})), false).unwrap().unwrap()["terminals"], json!([]), "nothing was started by the refused doors");
    // the socket: the same operations, with the host's own folder check
    let opened = crate::ipc::dispatch_request(&shared, "terminal.open", &req(open), false).unwrap().unwrap();
    let tab = opened["tab"].as_str().unwrap().to_string();
    let watch = crate::ipc::dispatch_request(&shared, "terminal.watch", &req(json!({"op": "terminal.watch", "tab": tab, "seq": 0})), false).unwrap().unwrap();
    assert_eq!(watch["tab"], json!(tab));
    // the host's check refuses a folder of the host's own state
    let own = shared.cfg.registry_dir.to_string_lossy().into_owned();
    std::fs::create_dir_all(&own).unwrap();
    assert_eq!(crate::ipc::dispatch_request(&shared, "terminal.open", &req(json!({"op": "terminal.open", "cwd": own, "shell": shell})), false), Some(Err("folder_protected")));
    assert_eq!(crate::ipc::dispatch_request(&shared, "terminal.close", &req(json!({"op": "terminal.close", "tab": tab})), false).unwrap().unwrap()["closed"], json!(true));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&work);
}

/// A handle that is not the host's `Shared` fails every operation with `spawn_failed`, before the operation is looked at (the downcast comes first, as it did when the terminal was a
/// module of the host).
#[test]
fn a_handle_that_is_not_the_hosts_shared_fails_every_operation_before_anything_is_looked_at() {
    let port = crate::terminal::Port::new();
    let strange: lico_driver::Opaque = std::sync::Arc::new(7u32);
    for op in lico_terminal::NAMES {
        assert_eq!(port.call(&strange, op, &req(json!({"op": op}))), Err("spawn_failed"), "{op}");
    }
}

/// The port serves the seven names the component lists, asks the component's own validator, and the host's stop ends every terminal and releases every watch.
#[test]
fn the_port_serves_the_names_asks_the_validator_and_the_stop_of_the_host_ends_every_terminal() {
    lico_procs::init_spawner();
    let port = crate::terminal::Port::new();
    assert_eq!(port.names(), lico_terminal::NAMES);
    assert!(port.valid("terminal.list", &req(json!({"op": "terminal.list"}))) && !port.valid("terminal.list", &req(json!({"op": "terminal.list", "tab": "t1"}))));
    let tag = lico_util::random::random_hex(6);
    let dir = std::env::temp_dir().join(format!("lico_term_stop_{tag}"));
    let work = std::fs::canonicalize({
        let work = std::env::temp_dir().join(format!("lico_term_stop_work_{tag}"));
        std::fs::create_dir_all(&work).unwrap();
        work
    })
    .unwrap();
    let shell = work.join("s1.sh");
    std::fs::write(&shell, "#!/bin/sh\nexec sleep 30\n").unwrap();
    std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
    let shared: lico_driver::Opaque = crate::driver_hubs_tests::shared(&dir);
    let open = json!({"op": "terminal.open", "cwd": work.to_string_lossy(), "shell": shell.to_string_lossy()});
    let tab = port.call(&shared, "terminal.open", &req(open)).unwrap()["tab"].as_str().unwrap().to_string();
    assert_eq!(port.call(&shared, "terminal.list", &req(json!({"op": "terminal.list"}))).unwrap()["terminals"].as_array().unwrap().len(), 1);
    port.stop();
    assert_eq!(port.call(&shared, "terminal.list", &req(json!({"op": "terminal.list"}))).unwrap()["terminals"], json!([]), "the stop of the host ended the terminal");
    assert_eq!(port.call(&shared, "terminal.watch", &req(json!({"op": "terminal.watch", "tab": tab}))), Err("unknown_tab"));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&work);
}
