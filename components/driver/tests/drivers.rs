//! The contract of the session kinds of `lico-driver`: what a host can rely on when it registers a driver and asks for it by kind, through the public names only. The registry is the process's, so every
//! test takes kinds of its own.

use lico_driver::{get, register, Api, Driver, Link, Opaque, Target};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

/// A driver that records what it is asked and answers the way its `kind` word says (`"refuses"` takes no session without a target).
struct Probe {
    kind: &'static str,
    seen: Arc<Mutex<Vec<(usize, usize)>>>,
}

struct Echo {
    inputs: Arc<Mutex<Vec<String>>>,
}

impl Link for Echo {
    fn send_input(&mut self, request_id: &str, text: &str) -> Result<(), &'static str> {
        self.inputs.lock().unwrap().push(format!("{request_id}:{text}"));
        Ok(())
    }
    fn stop(&mut self) {}
    fn purge(&mut self) {}
}

impl Driver for Probe {
    fn kind(&self) -> &'static str {
        self.kind
    }
    fn accepts(&self, target: Option<&Target>) -> Result<(), &'static str> {
        target.map(|_| ()).ok_or("no_model")
    }
    fn start(&self, shared: &Opaque, session: &Opaque) -> Result<Box<dyn Link>, &'static str> {
        self.seen.lock().unwrap().push((Arc::as_ptr(shared) as *const () as usize, Arc::as_ptr(session) as *const () as usize));
        Ok(Box::new(Echo { inputs: Arc::new(Mutex::new(Vec::new())) }))
    }
}

fn probe(kind: &'static str) -> Arc<Probe> {
    Arc::new(Probe { kind, seen: Arc::new(Mutex::new(Vec::new())) })
}

#[test]
fn a_kind_is_found_once_registered_a_second_registration_replaces_it_and_another_kind_is_not_found() {
    assert!(get("contract-a").is_none());
    register(probe("contract-a"));
    assert_eq!(get("contract-a").map(|d| d.kind()), Some("contract-a"));
    assert!(get("contract-b").is_none() && get("").is_none() && get("claude").is_none(), "a kind nobody registered is not found, the provider kinds included");

    let first = get("contract-a").unwrap();
    register(probe("contract-a"));
    let second = get("contract-a").unwrap();
    assert!(!Arc::ptr_eq(&first, &second), "the second registration replaced the first");

    register(probe("contract-c"));
    assert!(get("contract-a").is_some() && get("contract-c").is_some(), "another kind does not replace this one");
}

#[test]
fn a_registered_kind_is_the_processs_not_the_threads() {
    register(probe("contract-thread"));
    let found = std::thread::spawn(|| get("contract-thread").map(|d| d.kind())).join().unwrap();
    assert_eq!(found, Some("contract-thread"));
}

#[test]
fn the_defaults_of_a_driver_and_a_link_are_the_ones_the_older_kinds_rely_on() {
    let driver = probe("contract-defaults");
    assert!(!driver.takes_folder(), "a driver that says nothing of a folder takes none");
    let mut link = Echo { inputs: Arc::new(Mutex::new(Vec::new())) };
    assert!(link.alive(), "a link that says nothing of its process is alive");
    assert_eq!(link.answer(7, true), Err("unknown_approval"), "a kind that puts nothing to the person has no approval to answer");
    assert_eq!(link.choose("t", "model", "x"), Err("option_unavailable"), "a program with no such choice refuses");
}

#[test]
fn what_a_driver_accepts_is_what_it_says_and_a_target_is_a_plain_value() {
    let addr: SocketAddr = "127.0.0.1:11434".parse().unwrap();
    let target = Target { addr, api: Api::Ollama, model: "m".to_string(), context_tokens: 0, ssh_host: None };
    let remote = Target { addr, api: Api::OpenAi, model: "m".to_string(), context_tokens: 0, ssh_host: Some("gpu-box".into()) };
    let driver = probe("contract-accepts");
    assert_eq!(driver.accepts(Some(&target)), Ok(()));
    assert_eq!(driver.accepts(Some(&remote)), Ok(()));
    assert_eq!(driver.accepts(None), Err("no_model"));
    assert_eq!(target.clone(), target, "a target is a plain value");
    assert_ne!(target, remote);
}

#[test]
fn start_hands_the_driver_the_two_handles_unchanged() {
    let driver = probe("contract-start");
    let (shared, session): (Opaque, Opaque) = (Arc::new(1u32), Arc::new(String::from("session")));
    register(driver.clone());
    let found = get("contract-start").unwrap();
    let mut link = found.start(&shared, &session).map_err(|e| e.to_string()).unwrap();
    assert_eq!(*driver.seen.lock().unwrap(), vec![(Arc::as_ptr(&shared) as *const () as usize, Arc::as_ptr(&session) as *const () as usize)], "the same two allocations, not copies");
    assert_eq!(link.send_input("r1", "hello"), Ok(()));
    link.stop();
    link.purge();
}
