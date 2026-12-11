//! A place in the shared state of the host for a value of a type the core does not name (M28-P07c): the module that owns the type puts it in with `get_or_init` and takes it out
//! with the same call, so the shared state holds the accounts, the sign-ins, the clipboard relay, the call rooms and the pane touches without naming their types. Safe code only:
//! the value lives as long as the slot, and a slot that was filled with one type and asked for another is a fault of the program, said at once.

use std::any::Any;
use std::sync::OnceLock;

#[derive(Default)]
pub struct Slot(OnceLock<Box<dyn Any + Send + Sync>>);

impl Slot {
    /// A slot that holds `value` from the start (the host does this for what it loads before it serves).
    pub fn with<T: Any + Send + Sync>(value: T) -> Slot {
        let slot = Slot::default();
        let _ = slot.0.set(Box::new(value));
        slot
    }

    /// The value, made by `init` the first time it is asked for.
    pub fn get_or_init<T: Any + Send + Sync>(&self, init: impl FnOnce() -> T) -> &T {
        let held: &(dyn Any + Send + Sync) = &**self.0.get_or_init(|| Box::new(init()));
        held.downcast_ref::<T>().expect("a slot of the shared state holds one type, the one of the module that owns it")
    }
}

#[cfg(test)]
#[path = "slot_tests.rs"]
mod tests;
