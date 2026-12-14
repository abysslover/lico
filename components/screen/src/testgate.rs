//! Test-only gate bounding concurrent private X servers (`Xvfb`).

use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

pub(crate) struct Gate {
    slots: usize,
    inside: Mutex<usize>,
    turn: Condvar,
    most: AtomicUsize,
}

pub(crate) struct Pass {
    gate: Option<&'static Gate>,
}

thread_local! {
    static HELD: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

pub(crate) static X_SERVERS: Gate = Gate::new(1);

impl Gate {
    pub const fn new(slots: usize) -> Gate {
        Gate { slots, inside: Mutex::new(0), turn: Condvar::new(), most: AtomicUsize::new(0) }
    }

    pub fn enter(&'static self) -> Pass {
        let me = self as *const Gate as usize;
        if HELD.with(|h| h.borrow().contains(&me)) {
            return Pass { gate: None };
        }
        let mut inside = self.inside.lock().unwrap_or_else(|e| e.into_inner());
        while *inside >= self.slots {
            inside = self.turn.wait(inside).unwrap_or_else(|e| e.into_inner());
        }
        *inside += 1;
        self.most.fetch_max(*inside, Ordering::SeqCst);
        drop(inside);
        HELD.with(|h| h.borrow_mut().push(me));
        Pass { gate: Some(self) }
    }

    #[cfg(test)]
    pub fn most_at_once(&self) -> usize {
        self.most.load(Ordering::SeqCst)
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        if let Some(gate) = self.gate {
            let me = gate as *const Gate as usize;
            HELD.with(|h| h.borrow_mut().retain(|g| *g != me));
            let mut inside = gate.inside.lock().unwrap_or_else(|e| e.into_inner());
            *inside -= 1;
            gate.turn.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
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
}
