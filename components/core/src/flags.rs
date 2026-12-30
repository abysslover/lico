//! Three small flags that the kernel of the host reads and the modules above it set (M28-P07e): the registry is stale (`mark_dirty`: something a session keeps changed, the
//! host writes the registry at its next tick), the same at once (`mark_soon`) and the text being sent is the founding prompt of `create` (`with_create_prompt`: it opens no call and arms no reply). A leaf: it
//! names nothing of the host, so that `session` and `core` can keep reading them when they become a component.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};

static DIRTY: AtomicBool = AtomicBool::new(false);

/// What a session keeps changed: the host writes the registry at its next tick.
pub fn mark_dirty() {
    DIRTY.store(true, Ordering::Relaxed);
}

static SOON: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

/// As `mark_dirty`, for what is not to stand in the registry until the next tick: the host writes it at once (`wait_soon`).
pub fn mark_soon() {
    mark_dirty();
    *SOON.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
    SOON.1.notify_one();
}

/// Waits for the next `mark_soon`.
pub fn wait_soon() {
    let asked = SOON.0.lock().unwrap_or_else(|e| e.into_inner());
    *SOON.1.wait_while(asked, |asked| !*asked).unwrap_or_else(|e| e.into_inner()) = false;
}

/// True once after each `mark_dirty` (the host's tick takes it).
pub fn take_dirty() -> bool {
    DIRTY.swap(false, Ordering::Relaxed)
}

thread_local! {
    static CREATE_PROMPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// True while `with_create_prompt` runs on this thread.
pub fn is_create_prompt() -> bool {
    CREATE_PROMPT.with(|c| c.get())
}

/// Runs `f` with the founding prompt of `create` marked, and puts the mark back as it was, also when `f` panics.
pub fn with_create_prompt<R>(f: impl FnOnce() -> R) -> R {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            CREATE_PROMPT.with(|c| c.set(self.0));
        }
    }
    let prev = CREATE_PROMPT.with(|c| c.replace(true));
    let _guard = Reset(prev);
    f()
}

#[cfg(test)]
#[path = "../../../tests/components/core/unit/flags_tests.rs"]
pub(crate) mod tests;
