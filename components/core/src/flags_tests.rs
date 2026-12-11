use super::*;

/// The flag is process-wide: the tests that take it (here and the one of the registry title in `session_log_tests`) go one after the other.
pub(crate) static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The registry flag is taken once per mark, and a second take finds it clear. (The flag is process-wide: this is the only test that takes it, the host's tick is not running.)
#[test]
fn the_dirty_flag_is_taken_once_per_mark() {
    let _one_at_a_time = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _ = take_dirty();
    assert!(!take_dirty());
    mark_dirty();
    mark_dirty();
    assert!(take_dirty());
    assert!(!take_dirty());
}

/// The founding prompt is marked only inside the call, nested calls keep the mark until the outer one ends, and a panic inside puts the mark back.
#[test]
fn the_create_prompt_mark_is_scoped_nested_and_survives_a_panic() {
    assert!(!is_create_prompt());
    with_create_prompt(|| {
        assert!(is_create_prompt());
        with_create_prompt(|| assert!(is_create_prompt()));
        assert!(is_create_prompt(), "the inner call must not clear the outer mark");
    });
    assert!(!is_create_prompt());
    let result = std::panic::catch_unwind(|| with_create_prompt(|| panic!("inside")));
    assert!(result.is_err());
    assert!(!is_create_prompt(), "a panic must not leave the mark set");
}

/// The mark belongs to the thread that set it.
#[test]
fn the_create_prompt_mark_is_per_thread() {
    with_create_prompt(|| {
        assert!(std::thread::spawn(is_create_prompt).join().unwrap() == false);
    });
}
