//! The contract of the operations an adapter serves, through the public names only: which adapter an operation name reaches, what both doors get back, who is told when the host stops. The registry is the
//! process's, so every test takes names of its own; `stop_all` is called by one test only and counts only its own adapters.

use lico_driver::{ops_call, ops_valid, register_ops, stop_all, Opaque, Ops};
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

/// An adapter that serves `names`, calls an operation valid when its request has no `bad` field, answers with its own `tag` and counts its stops.
struct Tagged {
    names: &'static [&'static str],
    tag: &'static str,
    stops: Arc<AtomicUsize>,
}

fn tagged(names: &'static [&'static str], tag: &'static str) -> (Arc<Tagged>, Arc<AtomicUsize>) {
    let stops = Arc::new(AtomicUsize::new(0));
    (Arc::new(Tagged { names, tag, stops: stops.clone() }), stops)
}

impl Ops for Tagged {
    fn names(&self) -> &'static [&'static str] {
        self.names
    }
    fn valid(&self, _op: &str, request: &Map<String, Value>) -> bool {
        !request.contains_key("bad")
    }
    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        if request.contains_key("fail") {
            return Err("refused");
        }
        let mut reply = Map::new();
        reply.insert("tag".to_string(), json!(self.tag));
        reply.insert("op".to_string(), json!(op));
        reply.insert("shared".to_string(), json!(*shared.downcast_ref::<u32>().expect("the handle the caller gave")));
        reply.insert("echo".to_string(), json!(request.len()));
        Ok(reply)
    }
    fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
    }
}

fn fields(pairs: &[(&str, Value)]) -> Map<String, Value> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}

fn handle(n: u32) -> Opaque {
    Arc::new(n)
}

#[test]
fn an_operation_nobody_serves_is_none_for_both_questions() {
    assert_eq!(ops_valid("contract.nobody", &Map::new()), None);
    assert!(ops_call(&handle(1), "contract.nobody", &Map::new()).is_none());
}

#[test]
fn an_adapter_is_asked_if_a_request_is_well_formed_and_then_called_with_the_hosts_own_handle() {
    let (adapter, _) = tagged(&["contract.one"], "A");
    register_ops(adapter);
    assert_eq!(ops_valid("contract.one", &Map::new()), Some(true));
    assert_eq!(ops_valid("contract.one", &fields(&[("bad", json!(1))])), Some(false), "the adapter's own rule decides");

    let reply = ops_call(&handle(41), "contract.one", &fields(&[("a", json!(1)), ("b", json!(2))])).expect("served").expect("ok");
    assert_eq!(reply.get("tag"), Some(&json!("A")));
    assert_eq!(reply.get("op"), Some(&json!("contract.one")));
    assert_eq!(reply.get("shared"), Some(&json!(41)), "the handle is the caller's, not a copy of another");
    assert_eq!(reply.get("echo"), Some(&json!(2)), "the request arrives whole");

    let refused = ops_call(&handle(1), "contract.one", &fields(&[("fail", json!(true))])).expect("served");
    assert_eq!(refused, Err("refused"), "an error is the adapter's code of the protocol, unchanged");
}

#[test]
fn a_registration_that_lists_a_served_name_replaces_the_whole_earlier_adapter() {
    let (a, _) = tagged(&["contract.r1", "contract.r2"], "A");
    let (c, _) = tagged(&["contract.r9"], "C");
    register_ops(a);
    register_ops(c);
    let (b, _) = tagged(&["contract.r2", "contract.r3"], "B");
    register_ops(b);
    let tag = |op: &str| ops_call(&handle(0), op, &Map::new()).map(|r| r.unwrap()["tag"].clone());
    assert_eq!(tag("contract.r2"), Some(json!("B")));
    assert_eq!(tag("contract.r3"), Some(json!("B")));
    assert_eq!(tag("contract.r1"), None, "the earlier adapter is gone with every name it listed, not only the one that was taken");
    assert_eq!(tag("contract.r9"), Some(json!("C")), "an adapter that shares no name is not touched");
}

#[test]
fn stop_all_tells_every_adapter_once_and_an_adapter_may_register_another_while_it_is_told() {
    let (first, first_stops) = tagged(&["contract.s1"], "S1");
    let (second, second_stops) = tagged(&["contract.s2"], "S2");
    let (late, late_stops) = tagged(&["contract.late"], "LATE");

    /// An adapter whose stop registers another adapter: the registry must not be locked while it is told.
    struct Registers {
        late: std::sync::Mutex<Option<Arc<Tagged>>>,
    }
    impl Ops for Registers {
        fn names(&self) -> &'static [&'static str] {
            &["contract.registers"]
        }
        fn valid(&self, _op: &str, _request: &Map<String, Value>) -> bool {
            true
        }
        fn call(&self, _shared: &Opaque, _op: &str, _request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
            Ok(Map::new())
        }
        fn stop(&self) {
            if let Some(late) = self.late.lock().unwrap().take() {
                register_ops(late);
            }
        }
    }

    register_ops(first);
    register_ops(second);
    register_ops(Arc::new(Registers { late: std::sync::Mutex::new(Some(late)) }));

    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        stop_all();
        done.send(()).ok();
    });
    finished.recv_timeout(Duration::from_secs(5)).expect("stop_all returned: the registry was not held while an adapter was told");
    assert_eq!((first_stops.load(Ordering::SeqCst), second_stops.load(Ordering::SeqCst)), (1, 1), "each adapter is told once");
    assert_eq!(late_stops.load(Ordering::SeqCst), 0, "the list is copied first: an adapter registered meanwhile is not told in this round");
    assert!(ops_valid("contract.late", &Map::new()).is_some(), "but it is registered");
}
