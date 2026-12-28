//! The third-party notices that are compiled into the program are what the crates it is built from say, and each license is one the project accepts.

use lico_stage::repo;
use lico_xtask::notices;

#[test]
fn every_crate_of_the_program_has_its_license_notice() {
    let count = notices::run(&repo(), false).unwrap_or_else(|problems| panic!("{problems}"));
    assert!(count > 50, "{count} crates");
}
