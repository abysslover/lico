use super::write_failed;
use std::io::{Error, ErrorKind};

#[test]
fn a_disk_without_room_and_a_used_up_quota_have_the_word_that_says_so() {
    assert_eq!([28, 122, 27, 5].map(|n| write_failed(&Error::from_raw_os_error(n))), ["remote_full", "remote_full", "remote_failed", "remote_failed"]);
    assert_eq!(write_failed(&ErrorKind::InvalidInput.into()), "remote_failed");
}
