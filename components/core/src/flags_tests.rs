use super::*;

/// The registry flag is one for the whole process, and most tests of a session set it (a state that changes, a title, a tab opened again), each on a thread
/// of its own. A test that reads the flag therefore runs itself again in a process of its own, where no other test runs: `alone` is true in that process
/// (the test goes on), and in the first process it judges the other and is false (the test returns). `name` is the whole name of the test.
pub(crate) fn alone(name: &str) -> bool {
    const CHILD: &str = "LICO_CORE_FLAG_TEST_ALONE";
    if std::env::var(CHILD).is_ok() {
        return true;
    }
    let done = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", name, "--test-threads=1"]).env(CHILD, "1").output().unwrap();
    let said = String::from_utf8_lossy(&done.stdout);
    assert!(done.status.success() && said.contains("test result: ok. 1 passed"), "{name}, in a process of its own:\n{said}");
    false
}

/// The registry flag is taken once per mark, and a second take finds it clear.
#[test]
fn the_dirty_flag_is_taken_once_per_mark() {
    if !alone("flags::tests::the_dirty_flag_is_taken_once_per_mark") {
        return;
    }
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

/// What is not to wait for the next tick wakes the one who waits for it, also when it came before, and is stale as anything else that changed.
#[test]
fn what_is_to_be_written_at_once_wakes_the_writer_once() {
    if !alone("flags::tests::what_is_to_be_written_at_once_wakes_the_writer_once") {
        return;
    }
    let _ = take_dirty();
    mark_soon();
    wait_soon(); // (it was there before)
    assert!(take_dirty());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || { wait_soon(); let _ = tx.send(()); });
    assert!(rx.recv_timeout(std::time::Duration::from_millis(100)).is_err(), "the first mark was taken");
    mark_dirty();
    assert!(rx.recv_timeout(std::time::Duration::from_millis(100)).is_err(), "the tick is soon enough for this one");
    mark_soon();
    assert!(rx.recv_timeout(std::time::Duration::from_secs(5)).is_ok());
}
