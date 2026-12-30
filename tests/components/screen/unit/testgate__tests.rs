use super::*;
use std::time::Duration;

static THREE: Gate = Gate::new(3);

#[test]
fn a_gate_lets_only_its_slots_run_at_once() {
    let done = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..12 {
            s.spawn(|| {
                let _pass = THREE.enter();
                let _again = THREE.enter();
                std::thread::sleep(Duration::from_millis(20));
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
    });
    assert_eq!(done.load(Ordering::SeqCst), 12);
    assert!(THREE.most_at_once() <= 3);
    assert!(THREE.most_at_once() >= 2);
}
