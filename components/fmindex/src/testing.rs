//! Test support: what the system says of a map. Only with the feature `testing` (or in this crate's own tests); a consumer turns the feature on in its `[dev-dependencies]` only.

/// What `/proc/self/smaps` says of the mapping that holds the address `at`: the kilobytes of it that this process has now, and the flags of it (`rr` is the advice for reads in no order).
pub fn mapping_of(at: usize) -> (usize, String) {
    let smaps = std::fs::read_to_string("/proc/self/smaps").unwrap();
    let (mut inside, mut resident, mut flags) = (false, None, String::new());
    for line in smaps.lines() {
        let range = line.split_whitespace().next().and_then(|word| word.split_once('-'));
        if let Some((lo, hi)) = range.and_then(|(lo, hi)| Some((usize::from_str_radix(lo, 16).ok()?, usize::from_str_radix(hi, 16).ok()?))) {
            inside = lo <= at && at < hi;
        } else if inside {
            if let Some(kib) = line.strip_prefix("Rss:") {
                resident = kib.trim().trim_end_matches("kB").trim().parse().ok();
            }
            if let Some(list) = line.strip_prefix("VmFlags:") {
                flags = list.trim().to_string();
            }
        }
    }
    (resident.expect("the address is in a mapping of this process"), flags)
}
