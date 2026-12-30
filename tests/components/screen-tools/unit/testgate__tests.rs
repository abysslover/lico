use super::*;
use std::time::Duration;

static THREE: Gate = Gate::new(3);

#[test]
fn a_gate_lets_only_its_slots_run_at_once_every_thread_gets_its_turn_and_a_holder_passes_through_again() {
    let done = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..12 {
            s.spawn(|| {
                let _pass = THREE.enter();
                let _again = THREE.enter(); // the same thread: no second slot, no wait
                std::thread::sleep(Duration::from_millis(20));
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
    });
    assert_eq!(done.load(Ordering::SeqCst), 12, "every thread ran");
    assert!(THREE.most_at_once() <= 3, "{} held a pass at once on a gate of 3", THREE.most_at_once());
    assert!(THREE.most_at_once() >= 2, "the gate must not serialise what it may let through");
}
