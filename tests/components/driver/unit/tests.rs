//! The unit tests of the port (moved whole from the host's `driver` module, M28-P06c; the last one was rewritten for a crate, see its comment).

use super::*;

struct Dummy(&'static str);

struct Idle;

impl Link for Idle {
    fn send_input(&mut self, _request_id: &str, _text: &str) -> Result<(), &'static str> {
        Ok(())
    }
    fn stop(&mut self) {}
    fn purge(&mut self) {}
}

impl Driver for Dummy {
    fn kind(&self) -> &'static str {
        self.0
    }
    fn accepts(&self, _target: Option<&Target>) -> Result<(), &'static str> {
        Ok(())
    }
    fn start(&self, _shared: &Opaque, _session: &Opaque) -> Result<Box<dyn Link>, &'static str> {
        Ok(Box::new(Idle))
    }
}

#[test]
fn a_registered_kind_is_found_a_second_registration_replaces_it_and_another_kind_is_not_found() {
    register(Arc::new(Dummy("port-test-a")));
    assert_eq!(get("port-test-a").map(|d| d.kind()), Some("port-test-a"));
    assert!(get("port-test-b").is_none() && get("").is_none() && get("claude").is_none() && get("codex").is_none());
    let first = get("port-test-a").unwrap();
    register(Arc::new(Dummy("port-test-a")));
    let second = get("port-test-a").unwrap();
    assert!(!Arc::ptr_eq(&first, &second), "the second registration replaced the first");
    assert_eq!(DRIVERS.lock().unwrap().iter().filter(|d| d.kind() == "port-test-a").count(), 1);
    let started = second.start(&(Arc::new(0u8) as Opaque), &(Arc::new(0u8) as Opaque));
    assert!(started.is_ok());
}

/// A driver that says nothing of a folder takes none, and a link that says nothing of its process is alive: the older kinds are unchanged.
#[test]
fn a_driver_takes_no_folder_and_a_link_is_alive_unless_it_says_otherwise() {
    assert!(!Dummy("port-test-c").takes_folder());
    assert!(!Dummy("port-test-c").accepts_cwd());
    assert!(Idle.alive());
    assert_eq!(Idle.answer(1, true), Err("unknown_approval"));
}

#[test]
fn an_endpoint_is_a_loopback_address_with_a_port_and_nothing_else() {
    for ok in ["127.0.0.1:11434", "127.0.0.1:1", "127.8.9.10:65535", "[::1]:8080"] {
        assert!(parse_endpoint(ok).is_some(), "{ok}");
    }
    for bad in ["", "localhost:11434", "0.0.0.0:80", "192.168.1.5:80", "10.0.0.1:80", "8.8.8.8:443", "[::]:80", "[fe80::1]:80", "127.0.0.1", "127.0.0.1:0", "127.0.0.1:70000", "127.0.0.1:80 ", " 127.0.0.1:80", "http://127.0.0.1:80", "127.0.0.1:80/x", "\u{ff11}27.0.0.1:80", &"1".repeat(80)] {
        assert!(parse_endpoint(bad).is_none(), "{bad:?}");
    }
    assert_eq!((parse_api("openai"), parse_api("ollama"), parse_api("OpenAI"), parse_api("")), (Some(Api::OpenAi), Some(Api::Ollama), None, None));
    assert_eq!((Api::OpenAi.word(), Api::Ollama.word()), ("openai", "ollama"));
}

/// The hubs ask the port which kinds are the model server driver's (M30-P08): they named the adapter for it, and a cycle of nine modules came of that.
#[test]
fn the_kinds_of_the_model_server_driver_are_local_and_the_names_a_test_registers_its_own_under() {
    assert!(local_kind("local") && local_kind("local-two-1a2b") && local_kind("local-"));
    for other in ["", "locale", "Local", " local", "nonlocal", "agy", "claude", "codex", "terminal", "browser"] {
        assert!(!local_kind(other), "{other:?} is no kind of the model server driver");
    }
}

/// The port names nothing of the program, so it can sit below the hubs and the adapters can sit above them. In the host this was a scan of the module's own source for paths into
/// other modules; in a crate the manifest is the fence (a use of another crate of the program needs a dependency line), so the test reads the manifest: the only crate the port takes is `serde_json`.
#[test]
fn the_port_depends_on_no_crate_of_the_program() {
    let manifest = include_str!("../../../../components/driver/Cargo.toml");
    let table = manifest.split("[dependencies]").nth(1).expect("a dependencies table").split("\n[").next().unwrap();
    let names: Vec<&str> = table.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).map(|l| l.split('=').next().unwrap().trim()).collect();
    assert_eq!(names, ["serde_json"], "the driver port must depend on nothing of the program");
}
